//! Qwen 版仅启动随包安装的本地推理程序。独立目录和固定摘要用于识别本版本文件。
use crate::{config::Provider, embedding::Vector, files, install::fail};
use sha2::{Digest, Sha256};
use std::{
    env, fs,
    io::{self, Read, Write},
    path::Path,
    process::{Command, Stdio},
    thread,
    time::{Duration, Instant},
};

pub const ENDPOINT: &str = "builtin:qwen3";
const MODEL: &str = "qwen.gguf";
const HASH: &str = "06507c7b42688469c4e7298b0a1e16deff06caf291cf0a5b278c308249c3e439";
const SIZE: u64 = 639_150_592;
const WIDTH: usize = 1024;
const ENGINE: &[u8] = include_bytes!(env!("QWEN_WORKER"));

pub fn provider() -> Provider {
    Provider {
        endpoint: ENDPOINT.into(),
        model: "Qwen3-Embedding-0.6B-Q8_0".into(),
        revision: Some("06507c7b-llama-0338-v1".into()),
        dimensions: Some(WIDTH),
    }
}

fn program() -> String {
    format!("qwen-embed{}", env::consts::EXE_SUFFIX)
}

fn regular(path: &Path, size: u64) -> bool {
    fs::symlink_metadata(path).is_ok_and(|meta| meta.is_file() && meta.len() == size)
}

fn check_model(path: &Path) -> io::Result<()> {
    if !regular(path, SIZE) {
        return Err(fail("missing or incomplete qwen.gguf"));
    }
    let mut hasher = Sha256::new();
    io::copy(&mut fs::File::open(path)?, &mut hasher)?;
    if format!("{:x}", hasher.finalize()) != HASH {
        return Err(fail("qwen.gguf checksum mismatch"));
    }
    Ok(())
}

pub fn ready(dir: &Path) -> bool {
    let worker = dir.join(program());
    !dir.is_symlink()
        && regular(&dir.join(MODEL), SIZE)
        && regular(&worker, ENGINE.len() as u64)
        && files::bounded(&worker, ENGINE.len() as u64).is_ok_and(|data| data == ENGINE)
}

// 持有宿主安装锁时调用。只写本次创建的目录，失败时保留所有已有文件。
pub fn install(dir: &Path) -> io::Result<()> {
    let source = env::current_exe()?.with_file_name(MODEL);
    if !regular(&source, SIZE) {
        return Err(fail("extract bin/qwen.gguf next to skill-router first"));
    }
    let mut builder = fs::DirBuilder::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        builder.mode(0o700);
    }
    builder.create(dir)?;
    let model = dir.join(MODEL);
    let worker = dir.join(program());
    let result = (|| {
        let mut dest = fs::File::create_new(&model)?;
        io::copy(&mut fs::File::open(source)?, &mut dest)?;
        drop(dest);
        check_model(&model)?;
        files::executable(&worker, ENGINE)
    })();
    if result.is_err() {
        let _ = fs::remove_file(model);
        let _ = fs::remove_dir(dir);
    }
    result
}

fn worker(dir: &Path) -> Command {
    let mut command = Command::new(dir.join(program()));
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x08000000);
    }
    command.current_dir(dir).stderr(Stdio::null());
    command
}

fn completed(child: &mut std::process::Child, start: Instant, budget: Duration) -> bool {
    loop {
        match child.try_wait() {
            Ok(Some(status)) => return status.success(),
            Ok(None) if start.elapsed() < budget => thread::sleep(Duration::from_millis(5)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return false;
            }
        }
    }
}

// 注册信息仍在时先停止已验证的本版进程，忙碌时允许原样重试卸载。
pub fn stop(dir: &Path) -> io::Result<()> {
    if ready(dir) {
        let start = Instant::now();
        let mut stop = worker(dir)
            .arg("--stop")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .spawn()?;
        if !completed(&mut stop, start, Duration::from_secs(3)) {
            return Err(fail("Qwen worker busy; retry after idle timeout"));
        }
    }
    Ok(())
}

pub fn remove(dir: &Path) -> io::Result<()> {
    if ready(dir) && check_model(&dir.join(MODEL)).is_ok() {
        let start = Instant::now();
        loop {
            match fs::remove_file(dir.join(program())) {
                Err(err)
                    if err.kind() == io::ErrorKind::PermissionDenied
                        && start.elapsed() < Duration::from_secs(4) =>
                {
                    thread::sleep(Duration::from_millis(20))
                }
                result => break result?,
            }
        }
        fs::remove_file(dir.join(MODEL))?;
        let _ = fs::remove_dir(dir);
    }
    Ok(())
}

// 只通过管道传文本，退出时回收子进程。并行读写以免大批量输出堵塞输入端。
pub fn encode(dir: &Path, texts: &[&str], budget: Duration, online: bool) -> Option<Vec<Vector>> {
    if texts.is_empty() {
        return Some(vec![]);
    }
    if !ready(dir) {
        return None;
    }
    let start = Instant::now();
    let mut command = worker(dir);
    if online && texts.len() == 1 {
        command.arg("--reuse");
    }
    let mut child = command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .ok()?;
    let mut input = child.stdin.take()?;
    let output = child.stdout.take()?;
    let size = texts.len() * WIDTH * 4;
    thread::scope(|scope| {
        let writer = scope.spawn(move || -> io::Result<()> {
            for text in texts {
                input.write_all(&(text.len() as u32).to_le_bytes())?;
                input.write_all(text.as_bytes())?;
            }
            Ok(())
        });
        let reader = scope.spawn(move || {
            let mut buf = Vec::with_capacity(size);
            output.take(size as u64 + 1).read_to_end(&mut buf).ok()?;
            (buf.len() == size).then_some(buf)
        });
        if !completed(&mut child, start, budget) {
            return None;
        }
        writer.join().ok()?.ok()?;
        let bytes = reader.join().ok()??;
        let rows: Vec<Vector> = bytes
            .as_chunks::<{ WIDTH * 4 }>()
            .0
            .iter()
            .map(|row| {
                row.as_chunks::<4>()
                    .0
                    .iter()
                    .copied()
                    .map(f32::from_le_bytes)
                    .collect()
            })
            .collect();
        rows.iter()
            .all(|row| crate::embedding::valid(row, Some(WIDTH)))
            .then_some(rows)
    })
}
