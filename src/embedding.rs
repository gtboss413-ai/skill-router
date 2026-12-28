//! 向量来自内置模型或用户配置的本机服务。无代理、重定向、下载或云端回退。
use crate::{config::Provider, files};
use serde::Deserialize;
use serde_json::json;
use std::{
    collections::HashMap,
    fs,
    io::{self, Read, Write},
    net::{SocketAddr, TcpStream},
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

const MAX_DIM: usize = 16384;
pub type Vector = Vec<f32>;
pub(crate) fn valid(v: &[f32], dim: Option<usize>) -> bool {
    (1..=MAX_DIM).contains(&v.len())
        && dim.is_none_or(|n| n == v.len())
        && (dot(v, v) - 1.).abs() < 0.002
}
pub fn dot(left: &[f32], right: &[f32]) -> f32 {
    left.iter().zip(right).map(|(a, b)| a * b).sum()
}

#[derive(Deserialize)]
struct Row {
    index: usize,
    embedding: Vector,
}
#[derive(Deserialize)]
struct Response {
    model: Option<String>,
    revision: Option<String>,
    dimensions: Option<usize>,
    data: Vec<Row>,
}

// 不信任返回顺序。只接受同一模型、维度一致、每个下标恰好出现一次的完整批次。
fn decode(body: &[u8], count: usize, cfg: &Provider) -> Option<Vec<Vector>> {
    let mut reply: Response = serde_json::from_slice(body).ok()?;
    let dim = reply.data.first()?.embedding.len();
    if reply
        .model
        .as_ref()
        .is_some_and(|model| model != &cfg.model)
        || cfg.revision.is_some() && (reply.model.is_none() || cfg.revision != reply.revision)
        || reply.dimensions.is_some_and(|n| n != dim)
        || cfg.dimensions.is_some_and(|n| n != dim)
        || !(1..=MAX_DIM).contains(&dim)
        || reply.data.len() != count
    {
        return None;
    }
    reply.data.sort_by_key(|r| r.index);
    let mut result = Vec::new();
    for (i, row) in reply.data.into_iter().enumerate() {
        if row.index != i || row.embedding.len() != dim {
            return None;
        }
        let norm = dot(&row.embedding, &row.embedding).sqrt();
        if !norm.is_finite() || norm <= f32::EPSILON {
            return None;
        }
        result.push(row.embedding.into_iter().map(|v| v / norm).collect());
    }
    Some(result)
}
fn remaining(deadline: Instant) -> io::Result<Duration> {
    deadline
        .checked_duration_since(Instant::now())
        .filter(|v| !v.is_zero())
        .ok_or_else(|| io::Error::from(io::ErrorKind::TimedOut))
}

// 本地桥接服务只返回有 Content-Length 的 JSON，遇到其他协议或不完整响应直接降级。
fn post(address: SocketAddr, path: &str, body: &str, deadline: Instant) -> io::Result<Vec<u8>> {
    let mut socket = TcpStream::connect_timeout(
        &address,
        remaining(deadline)?.min(Duration::from_millis(15)),
    )?;
    socket.set_write_timeout(Some(remaining(deadline)?))?;
    let message = format!(
        "POST /{path} HTTP/1.0\r\nHost: {address}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
        body.len(),
        body
    );
    socket.write_all(message.as_bytes())?;
    let mut data = Vec::with_capacity(32768);
    let mut block = [0u8; 16384];
    let mut content = None;
    loop {
        socket.set_read_timeout(Some(remaining(deadline)?))?;
        let bytes = socket.read(&mut block)?;
        if bytes == 0 || data.len() + bytes > 2_100_000 {
            return Err(io::ErrorKind::InvalidData.into());
        }
        data.extend_from_slice(&block[..bytes]);
        if content.is_none() {
            let Some(pos) = data.windows(4).position(|x| x == b"\r\n\r\n") else {
                if data.len() > 4096 {
                    return Err(io::ErrorKind::InvalidData.into());
                }
                continue;
            };
            let headers =
                std::str::from_utf8(&data[..pos]).map_err(|_| io::ErrorKind::InvalidData)?;
            if headers.split_whitespace().nth(1) != Some("200") {
                return Err(io::ErrorKind::InvalidData.into());
            }
            let size = headers
                .lines()
                .find_map(|line| {
                    let (key, value) = line.split_once(':')?;
                    if !key.eq_ignore_ascii_case("Content-Length") {
                        return None;
                    }
                    value.trim().parse::<usize>().ok()
                })
                .filter(|&n| n > 0 && n < 2_095_000)
                .ok_or(io::ErrorKind::InvalidData)?;
            content = Some((pos + 4, size));
        }
        if let Some((start, n)) = content
            && data.len() >= start + n
        {
            return Ok(data[start..start + n].to_vec());
        }
    }
}

fn embed(cfg: &Provider, texts: &[&str], deadline: Instant) -> Option<Vec<Vector>> {
    let (addr, path) = cfg.address()?;
    let mut body = json!({"model":cfg.model,"input":texts});
    if let Some(dim) = cfg.dimensions {
        body["dimensions"] = json!(dim);
    }
    if let Some(revision) = &cfg.revision {
        body["revision"] = json!(revision);
        body["normalize"] = json!(true);
        body["input_type"] = json!("document");
    }
    let data = post(addr, path, &body.to_string(), deadline).ok()?;
    decode(&data, texts.len(), cfg)
}

// 每个模型只保留一份可丢弃的快照。小目录和过大的语料沿用逐条缓存。
const MIN_ROWS: usize = 128;
const MAX_ROWS: usize = 65_536;
const MAX_PACK: usize = 32 * 1024 * 1024;
const KEY_LEN: usize = 16;
const PACK: &str = "vectors-v1.pack";

pub struct Cache<'a> {
    root: PathBuf,
    cfg: &'a Provider,
}
impl<'a> Cache<'a> {
    pub fn new(base: &Path, cfg: &'a Provider) -> Self {
        let key = files::key((&cfg.endpoint, &cfg.model, &cfg.revision, cfg.dimensions, 1));
        Self {
            root: base.join(key),
            cfg,
        }
    }
    fn path(&self, text: &str) -> PathBuf {
        self.root.join(files::key(text))
    }
    fn vector(&self, bytes: &[u8]) -> Option<Vector> {
        let (words, extra) = bytes.as_chunks::<4>();
        if !extra.is_empty() {
            return None;
        }
        let v: Vector = words.iter().copied().map(f32::from_le_bytes).collect();
        valid(&v, self.cfg.dimensions).then_some(v)
    }
    fn read(&self, key: &str) -> Option<Vector> {
        let path = self.root.join(key);
        if !fs::symlink_metadata(&path).ok()?.is_file() {
            return None;
        }
        self.vector(&files::bounded(&path, 4 * MAX_DIM as u64).ok()?)
    }

    // 校验覆盖模型目录、维度、内容键和原始 f32 字节。只用于检测缓存损坏。
    fn unpack<'b>(&self, data: &'b [u8]) -> Option<HashMap<&'b [u8], &'b [u8]>> {
        let (check, body) = data.split_at_checked(KEY_LEN)?;
        if check != files::key((&self.root, body)).as_bytes() {
            return None;
        }
        let (width, records) = body.split_at_checked(4)?;
        let dim = u32::from_le_bytes(width.try_into().ok()?) as usize;
        if !(1..=MAX_DIM).contains(&dim)
            || self.cfg.dimensions.is_some_and(|expected| expected != dim)
        {
            return None;
        }
        let rows = records.chunks_exact(KEY_LEN + 4 * dim);
        if !rows.remainder().is_empty() || rows.len() > MAX_ROWS {
            return None;
        }
        Some(rows.map(|row| row.split_at(KEY_LEN)).collect())
    }

    // 首次升级或快照损坏时，最多四路并行读旧文件。按分组顺序收集，
    // 线程不可用时在当前线程读该组，不改变缺失行和请求批次。
    fn read_individual(&self, docs: &[&str]) -> Vec<Option<Vector>> {
        let read_group = |group: &[&str]| {
            group
                .iter()
                .map(|doc| self.read(&files::key(*doc)))
                .collect::<Vec<_>>()
        };
        const READERS: usize = 4;
        if docs.len() < READERS * MIN_ROWS || !self.root.is_dir() {
            return read_group(docs);
        }
        std::thread::scope(|scope| {
            let workers: Vec<_> = docs
                .chunks(docs.len().div_ceil(READERS))
                .map(|group| {
                    let worker =
                        std::thread::Builder::new().spawn_scoped(scope, move || read_group(group));
                    (group, worker)
                })
                .collect();
            workers
                .into_iter()
                .flat_map(|(group, worker)| {
                    worker
                        .ok()
                        .and_then(|handle| handle.join().ok())
                        .unwrap_or_else(|| read_group(group))
                })
                .collect()
        })
    }

    fn load(&self, docs: &[&str]) -> (Vec<Option<Vector>>, bool) {
        let path = self.root.join(PACK);
        let data = if (MIN_ROWS..=MAX_ROWS).contains(&docs.len())
            && fs::symlink_metadata(&path).is_ok_and(|meta| meta.is_file())
        {
            files::bounded(&path, MAX_PACK as u64).ok()
        } else {
            None
        };
        let pack = data.as_deref().and_then(|bytes| self.unpack(bytes));
        let Some(pack) = pack else {
            return (self.read_individual(docs), true);
        };
        let mut refresh = false;
        // 仍按本次可见文档的顺序取行。改名、正文变化或目录重排不会错配向量。
        let rows = docs
            .iter()
            .map(|text| {
                let key = files::key(*text);
                pack.get(key.as_bytes())
                    .and_then(|bytes| self.vector(bytes))
                    .or_else(|| {
                        refresh = true;
                        self.read(&key)
                    })
            })
            .collect();
        (rows, refresh)
    }

    // 仅完整、同维的文档行可以发布。查询向量不经过这条路径。
    fn save_pack(&self, docs: &[&str], rows: &[Option<Vector>]) {
        if !(MIN_ROWS..=MAX_ROWS).contains(&docs.len()) || docs.len() != rows.len() {
            return;
        }
        let Some(first) = rows[0].as_ref() else {
            return;
        };
        let dim = first.len();
        let stride = KEY_LEN + 4 * dim;
        if docs.len() > (MAX_PACK - KEY_LEN - 4) / stride
            || rows
                .iter()
                .any(|row| row.as_ref().is_none_or(|vector| vector.len() != dim))
        {
            return;
        }
        let mut bytes = Vec::with_capacity(KEY_LEN + 4 + docs.len() * stride);
        bytes.resize(KEY_LEN, 0);
        bytes.extend_from_slice(&(dim as u32).to_le_bytes());
        for (doc, vector) in docs.iter().zip(rows.iter().flatten()) {
            bytes.extend_from_slice(files::key(*doc).as_bytes());
            bytes.extend(vector.iter().flat_map(|value| value.to_le_bytes()));
        }
        let check = files::key((&self.root, &bytes[KEY_LEN..]));
        bytes[..KEY_LEN].copy_from_slice(check.as_bytes());
        // 并发写入或只读目录下，快照失败不影响本次召回和原有逐条缓存。
        let _ = files::save(&self.root.join(PACK), &bytes);
    }

    // 随包缓存只含公开示例和意图向量，按本次可见文档键读取，永远不用于查询。
    #[cfg(feature = "qwen")]
    pub fn qwen(&self, dir: &Path, docs: &[&str], query: Option<&str>) -> Retrieval {
        const SEED: &[u8] = include_bytes!("../assets/qwen.seed");
        let (mut rows, refresh) = self.load(docs);
        let mut result = Retrieval::default();
        if refresh {
            let seed: HashMap<_, _> = SEED
                .as_chunks::<{ KEY_LEN + 4096 }>()
                .0
                .iter()
                .map(|r| r.split_at(KEY_LEN))
                .collect();
            for (row, doc) in rows.iter_mut().zip(docs) {
                if row.is_none() {
                    *row = seed
                        .get(files::key(*doc).as_bytes())
                        .and_then(|data| self.vector(data));
                }
            }
        }
        // 安装预热批量处理。正常请求只顺带补少量增量，不让冷索引占满宿主超时。
        let online = query.is_some();
        let missing: Vec<_> = rows
            .iter()
            .enumerate()
            .filter_map(|(i, row)| row.is_none().then_some(i))
            .collect();
        let mut chunks = missing.chunks(if online { 3 } else { 256 });
        loop {
            let indices = chunks.next().unwrap_or_default();
            let texts: Vec<_> = query
                .into_iter()
                .chain(indices.iter().map(|&i| docs[i]))
                .collect();
            if texts.is_empty() {
                break;
            }
            let budget = if online {
                Duration::from_millis(2350)
            } else {
                Duration::from_secs(600)
            };
            let Some(batch) = crate::qwen::encode(dir, &texts, budget, online) else {
                result.failed = true;
                break;
            };
            let mut vectors = batch.into_iter();
            if online {
                result.query = vectors.next();
            }
            for (&i, vector) in indices.iter().zip(vectors) {
                let _ = self.write(docs[i], &vector);
                rows[i] = Some(vector);
                result.updated += 1;
            }
            if online {
                break;
            }
        }
        if refresh {
            self.save_pack(docs, &rows);
        }
        result.rows = rows;
        result
    }

    fn write(&self, text: &str, v: &[f32]) -> io::Result<()> {
        let bytes: Vec<_> = v.iter().flat_map(|x| x.to_le_bytes()).collect();
        files::save(&self.path(text), &bytes)
    }
    // 查询向量仅保留在内存。常规请求至多顺带更新三个缺失的能力向量。
    pub fn retrieve(&self, docs: &[&str], query: Option<&str>, timeout: Duration) -> Retrieval {
        let deadline = Instant::now() + timeout;
        let (mut rows, refresh) = self.load(docs);
        #[cfg(all(feature = "bundled", not(feature = "qwen")))]
        if self.cfg.endpoint == crate::offline::ENDPOINT {
            let mut updated = 0;
            // 首次调用计算全部可见父子块。仅持久化文档向量，不存用户查询。
            for (row, doc) in rows.iter_mut().zip(docs) {
                if row.is_none() {
                    *row = crate::offline::encode(doc);
                    updated += usize::from(row.is_some());
                }
            }
            if refresh {
                self.save_pack(docs, &rows);
            }
            return Retrieval {
                query: query.and_then(crate::offline::encode),
                rows,
                updated,
                failed: false,
            };
        }
        let mut missing = rows
            .iter()
            .enumerate()
            .filter_map(|(i, row)| row.is_none().then_some(i))
            .collect::<Vec<_>>()
            .into_iter();
        let mut result = Retrieval::default();
        loop {
            let mut texts = Vec::new();
            if let Some(q) = query {
                texts.push(q);
            }
            let indices: Vec<_> = missing.by_ref().take(4 - texts.len()).collect();
            texts.extend(indices.iter().map(|&i| docs[i]));
            if texts.is_empty() {
                break;
            }
            let Some(mut batch) = embed(self.cfg, &texts, deadline) else {
                result.failed = true;
                break;
            };
            if query.is_some() {
                result.query = Some(batch.remove(0));
            }
            for (i, v) in indices.into_iter().zip(batch) {
                if self.write(docs[i], &v).is_ok() {
                    result.updated += 1;
                } else {
                    result.failed = true;
                }
                rows[i] = Some(v);
            }
            if query.is_some() {
                break;
            }
        }
        // 模型原地更换维度时不能拼接旧缓存，下一次按需补齐。
        let mut mismatch = false;
        if let Some(q) = &result.query {
            for (doc, row) in docs.iter().zip(&mut rows) {
                if row.as_ref().is_some_and(|v| v.len() != q.len()) {
                    mismatch = true;
                    *row = None;
                    let _ = fs::remove_file(self.path(doc));
                }
            }
        }
        if mismatch {
            let _ = fs::remove_file(self.root.join(PACK));
        } else if refresh {
            self.save_pack(docs, &rows);
        }
        result.rows = rows;
        result
    }
}
#[derive(Default)]
pub struct Retrieval {
    pub query: Option<Vector>,
    pub rows: Vec<Option<Vector>>,
    pub updated: usize,
    pub failed: bool,
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reject_unexpected_model_or_bad_shape() {
        let mut cfg = Provider {
            model: "sample".into(),
            endpoint: "http://127.0.0.1:8080/v1/embeddings".into(),
            revision: None,
            dimensions: None,
        };
        let mut body =
            json!({"data":[{"index":1,"embedding":[3,4]},{"index":0,"embedding":[0,10]}]});
        let read =
            |c: &Provider, b: &serde_json::Value| decode(&serde_json::to_vec(b).unwrap(), 2, c);
        assert_eq!(read(&cfg, &body).unwrap()[0], vec![0., 1.]);
        cfg.dimensions = Some(3);
        assert!(read(&cfg, &body).is_none());
        cfg.dimensions = None;
        cfg.revision = Some("1".into());
        assert!(read(&cfg, &body).is_none());
        body["revision"] = json!("1");
        body["model"] = json!("sample");
        assert!(read(&cfg, &body).is_some());
        body["data"][0]["index"] = json!(0);
        assert!(read(&cfg, &body).is_none());
        body["data"][0]["index"] = json!(1);
        body["data"][0]["embedding"] = json!([0, 0]);
        assert!(read(&cfg, &body).is_none());
        body["data"][0]["embedding"] = json!([1]);
        assert!(read(&cfg, &body).is_none());
        assert!(!valid(&[f32::NAN], None));
    }
    fn with_cache(name: &str, test: impl FnOnce(&Cache, &[&str])) {
        let base = std::env::temp_dir().join(format!("router-{name}-{}", std::process::id()));
        fs::create_dir(&base).unwrap();
        let cfg = Provider {
            model: "sample".into(),
            endpoint: "http://127.0.0.1:8080/v1/embeddings".into(),
            revision: None,
            dimensions: Some(2),
        };
        let cache = Cache::new(&base, &cfg);
        let texts: Vec<_> = (0..MIN_ROWS).map(|index| format!("doc-{index}")).collect();
        let docs: Vec<_> = texts.iter().map(String::as_str).collect();
        for (index, doc) in docs.iter().enumerate() {
            let vector = if index % 2 == 0 { [0., 1.] } else { [1., 0.] };
            cache.write(doc, &vector).unwrap();
        }
        test(&cache, &docs);
        fs::remove_dir_all(base).unwrap();
    }

    #[test]
    fn snapshot_matches_visible_content_and_excludes_queries() {
        with_cache("order", |cache, docs| {
            let path = cache.root.join(PACK);
            cache.retrieve(&docs[1..], None, Duration::ZERO);
            assert!(!path.exists());
            let warm = cache.retrieve(docs, None, Duration::ZERO);
            let bytes = fs::read(&path).unwrap();
            let records = cache.unpack(&bytes).unwrap();
            assert_eq!(records.len(), docs.len());
            assert!(
                docs.iter()
                    .all(|doc| records.contains_key(files::key(*doc).as_bytes()))
            );
            fs::remove_file(cache.path(docs[0])).unwrap();
            let mut reversed = docs.to_vec();
            reversed.reverse();
            let cached = cache.retrieve(&reversed, Some("private query"), Duration::ZERO);
            assert!(cached.failed && cached.query.is_none());
            assert!(cached.rows.iter().eq(warm.rows.iter().rev()));
            assert_eq!(fs::read(&path).unwrap(), bytes);
            assert!(!cache.path("private query").exists());
            reversed[0] = "edited";
            let (rows, refresh) = cache.load(&reversed);
            assert!(refresh && rows[0].is_none());
            assert!(rows[1..].iter().all(Option::is_some));
            cache.write("edited", &[0.6, 0.8]).unwrap();
            assert_eq!(cache.retrieve(&reversed, None, Duration::ZERO).updated, 0);
            assert!(!cache.load(&reversed).1);
            assert_eq!(cache.load(docs).0, warm.rows);
        });
    }

    #[test]
    fn damaged_or_foreign_snapshot_recovers_from_individual_files() {
        with_cache("recover", |cache, docs| {
            let path = cache.root.join(PACK);
            let warm = cache.retrieve(docs, None, Duration::ZERO);
            let mut bytes = fs::read(&path).unwrap();
            assert!(cache.unpack(&bytes[..KEY_LEN - 1]).is_none());
            let other = Cache::new(&cache.root, cache.cfg);
            assert!(other.unpack(&bytes).is_none());
            bytes[KEY_LEN + 4 + KEY_LEN] ^= 1;
            fs::write(&path, bytes).unwrap();
            assert!(cache.load(docs).1);
            let restored = cache.retrieve(docs, None, Duration::ZERO);
            assert!(!restored.failed && restored.rows == warm.rows);
            assert!(!cache.load(docs).1);
            fs::remove_file(&path).unwrap();
            fs::remove_file(cache.path(docs[0])).unwrap();
            assert!(cache.retrieve(docs, None, Duration::ZERO).failed);
            assert!(!path.exists());
        });
    }

    #[test]
    fn parallel_migration_keeps_missing_indices_and_order() {
        with_cache("migration", |cache, docs| {
            let mut input = docs.repeat(4);
            input.insert(129, "missing");
            input[400] = "also missing";
            let expected: Vec<_> = input
                .iter()
                .map(|doc| cache.read(&files::key(*doc)))
                .collect();
            let result = cache.retrieve(&input, None, Duration::ZERO);
            assert_eq!(result.rows, expected);
            assert!(result.failed && !cache.root.join(PACK).exists());
            cache.write("missing", &[0., 1.]).unwrap();
            cache.write("also missing", &[1., 0.]).unwrap();
            let warm = cache.retrieve(&input, None, Duration::ZERO);
            assert!(!warm.failed);
            assert_eq!(cache.load(&input), (warm.rows, false));
        });
    }

    #[test]
    fn concurrent_refresh_preserves_complete_rows() {
        with_cache("parallel", |cache, docs| {
            let warm = cache.retrieve(docs, None, Duration::ZERO);
            std::thread::scope(|scope| {
                for _ in 0..4 {
                    scope.spawn(|| {
                        cache.save_pack(docs, &warm.rows);
                        assert_eq!(cache.load(docs).0, warm.rows);
                    });
                }
            });
            assert!(!cache.load(docs).1);
        });
    }

    #[test]
    fn no_unbounded_read() {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let worker = std::thread::spawn(move || {
            let (_stream, _) = listener.accept().unwrap();
            std::thread::sleep(Duration::from_millis(180));
        });
        let now = Instant::now();
        assert!(post(addr, "v1/test", "{}", now + Duration::from_millis(25)).is_err());
        assert!(now.elapsed() < Duration::from_millis(150));
        worker.join().unwrap();
    }
}
