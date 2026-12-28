//! 只在新建的专用目录内写示例。所有权标记与原文都匹配才允许卸载。
use crate::host::Agent;
use std::{
    fs,
    io::{self, Write},
    path::Path,
};

const NAME: &str = "router-meeting-notes";
const BODY: &[u8] = include_bytes!("../assets/router-meeting-notes/SKILL.md");
const MARK: &str = ".skill-router-owned";

fn create(path: &Path, bytes: &[u8]) -> io::Result<()> {
    fs::File::create_new(path)?.write_all(bytes)
}

pub fn install(agent: Agent, home: &Path) -> io::Result<bool> {
    let root = home.join("skills");
    if root.is_symlink()
        || (agent.shared()
            && agent
                .shared_home()?
                .join("skills")
                .join(NAME)
                .try_exists()?)
    {
        return Ok(false);
    }
    fs::create_dir_all(&root)?;
    let dir = root.join(NAME);
    match fs::create_dir(&dir) {
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => return Ok(false),
        result => result?,
    }
    let marker = dir.join(MARK);
    create(&marker, NAME.as_bytes())?;
    if let Err(e) = create(&dir.join("SKILL.md"), BODY) {
        let _ = fs::remove_file(marker);
        let _ = fs::remove_dir(dir);
        return Err(e);
    }
    Ok(true)
}

fn identical(path: &Path, bytes: &[u8]) -> bool {
    fs::symlink_metadata(path).is_ok_and(|m| m.is_file() && m.len() == bytes.len() as u64)
        && crate::files::bounded(path, bytes.len() as u64).is_ok_and(|b| b == bytes)
}

pub fn remove(home: &Path) -> io::Result<()> {
    let root = home.join("skills");
    let dir = root.join(NAME);
    let marker = dir.join(MARK);
    let skill = dir.join("SKILL.md");
    if !root.is_symlink()
        && !dir.is_symlink()
        && identical(&marker, NAME.as_bytes())
        && identical(&skill, BODY)
    {
        fs::remove_file(skill)?;
        fs::remove_file(marker)?;
        // 用户可能增加了其他文件，永不递归删除。
        let _ = fs::remove_dir(dir);
    }
    Ok(())
}
