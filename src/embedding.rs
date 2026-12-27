//! 只调用本机已部署的向量服务。无代理、重定向、下载或云端回退。
use crate::{config::Provider, files};
use serde::Deserialize;
use serde_json::json;
use std::{
    fs,
    io::{self, Read, Write},
    net::{SocketAddr, TcpStream},
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

const MAX_DIM: usize = 16384;
pub type Vector = Vec<f32>;
fn valid(v: &[f32], dim: Option<usize>) -> bool {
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
    fn read(&self, text: &str) -> Option<Vector> {
        let path = self.path(text);
        if !fs::symlink_metadata(&path).ok()?.is_file() {
            return None;
        }
        let bytes = files::bounded(&path, 4 * MAX_DIM as u64).ok()?;
        let (words, extra) = bytes.as_chunks::<4>();
        if !extra.is_empty() {
            return None;
        }
        let v: Vector = words.iter().copied().map(f32::from_le_bytes).collect();
        valid(&v, self.cfg.dimensions).then_some(v)
    }
    fn write(&self, text: &str, v: &[f32]) -> io::Result<()> {
        let bytes: Vec<_> = v.iter().flat_map(|x| x.to_le_bytes()).collect();
        files::save(&self.path(text), &bytes)
    }
    // 查询向量仅保留在内存。常规请求至多顺带更新三个缺失的能力向量。
    pub fn retrieve(&self, docs: &[&str], query: Option<&str>, timeout: Duration) -> Retrieval {
        let deadline = Instant::now() + timeout;
        let mut rows: Vec<_> = docs.iter().map(|text| self.read(text)).collect();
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
        if let Some(q) = &result.query {
            for (doc, row) in docs.iter().zip(&mut rows) {
                if row.as_ref().is_some_and(|v| v.len() != q.len()) {
                    *row = None;
                    let _ = fs::remove_file(self.path(doc));
                }
            }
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
