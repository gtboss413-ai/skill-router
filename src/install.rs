//! 先准备受控文件，再一次性注册。宿主的信任、模型和凭据设置不由安装器管理。
use crate::{
    files,
    host::{self, Agent},
    policy::Policy,
    registration::Registration,
};
use serde_json::{Value, json};
use std::{
    env, fs, io,
    path::{Path, PathBuf},
};

pub(crate) fn fail(reason: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, reason)
}
pub(crate) fn existing(file: &Path, limit: u64) -> io::Result<Option<Vec<u8>>> {
    if file.is_symlink() {
        return Err(fail("refusing a symbolic link"));
    }
    if !file.try_exists()? {
        return Ok(None);
    }
    files::bounded(file, limit).map(Some)
}

// 锁定同一宿主的整个安装过程。进程退出时系统释放锁，锁文件保留以避免出现两个锁对象。
fn installation_lock(base: &Path) -> io::Result<fs::File> {
    files::private_directory(base)?;
    let path = base.join("install.lock");
    if path.is_symlink() || (path.try_exists()? && !path.is_file()) {
        return Err(fail("invalid installation lock"));
    }
    let lock = fs::OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(path)?;
    lock.try_lock().map_err(|err| match err {
        fs::TryLockError::WouldBlock => io::Error::new(
            io::ErrorKind::WouldBlock,
            "installation in progress; retry later",
        ),
        fs::TryLockError::Error(err) => err,
    })?;
    Ok(lock)
}

pub fn run(agent: Agent, mode: &str) -> io::Result<Value> {
    let home = agent.home()?;
    let base = home.join("skill-router");
    let bin = base.join("bin");
    if base.is_symlink() || bin.is_symlink() {
        return Err(fail("installation directory is a symbolic link"));
    }
    let target = bin.join(format!("skill-router{}", env::consts::EXE_SUFFIX));
    let file = home.join(agent.file());
    let item = Registration::new(agent, &target)?;
    let module = bin.join("dsh.mjs");
    #[cfg(feature = "qwen")]
    let engine = bin.join("qwen");
    let remove = mode == "--uninstall";
    // 预览仅展示路径，不能因新增 override 遮挡原文件而阻止从菜单卸载。
    let policy = Policy::plan(agent, &home, remove || mode == "--preview")?;
    if mode == "--preview" {
        return Ok(
            json!({"target":target,"file":file,"agent":agent.id(),"decisionBy":host::DECISION,"registration":item.preview(),"instructions":policy.file,"policy":crate::policy::rule(agent)}),
        );
    }
    let prior = existing(&file, 4 * 1024 * 1024)?;
    let change = item.edit(prior.as_deref(), remove)?;
    let dsh = agent == Agent::Dsh;
    let bridge = include_str!("../assets/dsh.mjs");
    let old_module = if dsh {
        existing(&module, 1024 * 1024)?
    } else {
        None
    };
    if mode == "--doctor" {
        let binary = existing(&target, 128 * 1024 * 1024)?;
        let expected = files::bounded(&env::current_exe()?, 128 * 1024 * 1024)?;
        let runtime = crate::config::load(agent, None, &env::current_dir()?, None)?;
        let catalog = crate::catalog::read(runtime.index.clone())?;
        #[cfg(feature = "qwen")]
        let model_ready = crate::qwen::ready(&engine);
        #[cfg(not(feature = "qwen"))]
        let model_ready = cfg!(feature = "bundled") && binary.is_some();
        let automatic = catalog
            .skills
            .iter()
            .filter(|skill| {
                crate::rank::automatic(skill, &runtime)
                    && !crate::rank::listed(skill, &runtime.options.disabled)
            })
            .count();
        return Ok(
            json!({"agent":agent.id(),"decisionBy":host::DECISION,"instructions":policy.file,
            "policyInstalled":!policy.changed(),"registered":change.is_none(),
            "binaryMatches":binary.as_ref()==Some(&expected),
            "adapterMatches":!dsh || old_module.as_deref()==Some(bridge.as_bytes()),
            "trust":"unknown","automaticSkills":automatic,"skills":catalog.skills.len(),
            "bundledFilesReady":model_ready,"embeddingModel":runtime.options.embedding.as_ref().map(|p| &p.model),"embeddingConfigured":runtime.options.embedding.is_some(),"projectWarning":runtime.project_warning}),
        );
    }
    if old_module
        .as_deref()
        .is_some_and(|old| old != bridge.as_bytes())
    {
        return Err(fail("DSH adapter differs; preserving it"));
    }
    let source = env::current_exe()?;
    let executable = files::bounded(&source, 128 * 1024 * 1024)?;
    let installed = existing(&target, 128 * 1024 * 1024)?;
    if !remove && installed.as_ref().is_some_and(|old| old != &executable) {
        return Err(fail(
            "another executable exists at the target; preserving it",
        ));
    }
    let copying = !remove && installed.is_none();
    let add_module = dsh && !remove && old_module.is_none();
    let _lock = if change.is_some() || copying || add_module || policy.changed() {
        let lock = installation_lock(&base)?;
        // 另一个安装进程可能已在预检查期间提交。旧快照无权覆盖或回滚它的文件。
        if Policy::plan(agent, &home, remove)? != policy
            || existing(&file, 4 * 1024 * 1024)? != prior
            || existing(&target, 128 * 1024 * 1024)? != installed
            || (dsh && existing(&module, 1024 * 1024)? != old_module)
        {
            return Err(fail("installation changed; retry with the new state"));
        }
        Some(lock)
    } else {
        None
    };
    let backup = |path: &Path, bytes: Option<&[u8]>| -> io::Result<Option<PathBuf>> {
        let Some(bytes) = bytes else {
            return Ok(None);
        };
        let dir = base.join("backups");
        if dir.is_symlink() {
            return Err(fail("backup directory is a symbolic link"));
        }
        let name = path
            .file_name()
            .and_then(|name| name.to_str())
            .ok_or_else(|| fail("invalid backup name"))?;
        let path = dir.join(format!("{name}-{}.bak", files::key(bytes)));
        match existing(&path, 4 * 1024 * 1024)? {
            None => files::save(&path, bytes)?,
            Some(old) if old != bytes => return Err(fail("backup conflict")),
            _ => {}
        }
        Ok(Some(path))
    };
    let instructions_backup = backup(
        &policy.file,
        policy.before.as_deref().filter(|_| policy.changed()),
    )?;
    let backup = backup(&file, prior.as_deref().filter(|_| change.is_some()))?;
    if copying {
        files::executable(&target, &executable)?;
    }
    // 在真正替换前复核快照。注册失败时只回滚本次复制且未被改动的文件。
    #[cfg(feature = "bundled")]
    let mut starter_created = false;
    #[cfg(feature = "qwen")]
    let mut engine_created = false;
    let mut applied = false;
    let mut write = || -> io::Result<()> {
        #[cfg(feature = "qwen")]
        if copying {
            crate::qwen::install(&engine)?;
            engine_created = true;
        }
        if add_module {
            files::save(&module, bridge.as_bytes())?;
        }
        #[cfg(feature = "bundled")]
        if copying {
            starter_created = crate::starter::install(agent, &home)?;
        }
        #[cfg(feature = "qwen")]
        if !remove {
            if !copying && !crate::qwen::ready(&engine) {
                return Err(fail(
                    "incomplete Qwen runtime; preserving existing installation",
                ));
            }
            warm_install(agent)?;
        }
        #[cfg(feature = "qwen")]
        if remove
            && change.is_some()
            && installed.as_ref() == Some(&executable)
            && source.canonicalize()? != target.canonicalize()?
        {
            crate::qwen::stop(&engine)?;
        }
        policy.apply(false)?;
        applied = true;
        if let Some(bytes) = &change {
            if existing(&file, 4 * 1024 * 1024)? != prior {
                return Err(fail("settings changed during installation"));
            }
            if remove && dsh && bytes.is_empty() {
                fs::remove_file(&file)?;
            } else {
                files::save(&file, bytes)?;
            }
        }
        Ok(())
    };
    if let Err(err) = write() {
        #[cfg(feature = "bundled")]
        if starter_created {
            let _ = crate::starter::remove(&home);
        }
        #[cfg(feature = "qwen")]
        if engine_created {
            let _ = crate::qwen::remove(&engine);
        }
        if add_module && existing(&module, 1024 * 1024)?.as_deref() == Some(bridge.as_bytes()) {
            let _ = fs::remove_file(&module);
        }
        if copying && existing(&target, 128 * 1024 * 1024)?.as_ref() == Some(&executable) {
            let _ = fs::remove_file(&target);
        }
        if applied {
            policy.apply(true)?;
        }
        return Err(err);
    }
    if remove
        && dsh
        && change.is_some()
        && existing(&module, 1024 * 1024)?.as_deref() == Some(bridge.as_bytes())
    {
        fs::remove_file(&module)?;
    }
    #[cfg(feature = "bundled")]
    if remove && change.is_some() {
        crate::starter::remove(&home)?;
    }
    let mut removed = false;
    if remove
        && change.is_some()
        && installed.as_ref() == Some(&executable)
        && source.canonicalize()? != target.canonicalize()?
        && existing(&target, 128 * 1024 * 1024)? == installed
    {
        #[cfg(feature = "qwen")]
        crate::qwen::remove(&engine)?;
        fs::remove_file(&target)?;
        removed = true;
    }
    Ok(
        json!({"agent":agent.id(),"file":file,"decisionBy":host::DECISION,"registered":!remove,"hooksChanged":change.is_some(),"copied":copying,"moduleCopied":add_module,"removed":removed,
        "instructions":policy.file,"instructionsChanged":policy.changed(),"instructionsBackup":instructions_backup,"backup":backup,"trustChanged":false,"target":target}),
    )
}

// 仅预热完整包默认模型，不把技能内容发给用户已有服务。
#[cfg(feature = "qwen")]
fn warm_install(agent: Agent) -> io::Result<()> {
    let runtime = crate::config::load(agent, None, &env::current_dir()?, None)?;
    if runtime
        .options
        .embedding
        .as_ref()
        .is_some_and(|p| p.endpoint == crate::qwen::ENDPOINT)
    {
        let catalog = crate::catalog::read(runtime.index.clone())?;
        let result = crate::rank::retrieve(
            &runtime,
            &catalog.skills,
            &crate::text::Facts::default(),
            &[],
            true,
            false,
        );
        if result.backend != "warm" || result.total != result.ready {
            return Err(fail("Qwen warm-up failed"));
        }
    }
    Ok(())
}

// 从同一份宿主列表生成菜单，输入只映射到固定枚举与操作，不拼接命令行。
pub fn setup() -> io::Result<()> {
    use std::io::BufRead;
    let mut lines = io::stdin().lock().lines();
    eprintln!(
        "Skill Router {}  ·  当前用户安装 / Setup",
        env!("CARGO_PKG_VERSION")
    );
    for (i, a) in host::ALL.iter().enumerate() {
        eprintln!("  {}  {}", i + 1, a.title());
    }
    eprintln!("选择 Agent 编号，回车取消 / Agent number or Enter to exit");
    let choice = lines.next().transpose()?.unwrap_or_default();
    if choice.trim().is_empty() {
        return Ok(());
    }
    let agent = choice
        .trim()
        .parse::<usize>()
        .ok()
        .and_then(|n| n.checked_sub(1))
        .and_then(|i| host::ALL.get(i))
        .copied()
        .ok_or_else(|| fail("unknown agent number"))?;
    let preview = run(agent, "--preview")?;
    eprintln!(
        "{}\n{}\n{}",
        agent.title(),
        preview["file"].as_str().unwrap_or_default(),
        preview["target"].as_str().unwrap_or_default()
    );
    eprintln!(
        "自动选用技能 / Model instructions: {}",
        preview["instructions"].as_str().unwrap_or_default()
    );
    eprintln!("{}", crate::policy::rule(agent));
    #[cfg(feature = "bundled")]
    eprintln!(
        "内置离线向量，首次安装将尝试添加示例 / Offline vectors + starter Skill: router-meeting-notes"
    );
    eprintln!("沿用当前模型与权限 / Keep the agent's model and permissions");
    eprintln!("输入 I 安装，U 卸载，回车取消 / Install [I]  Uninstall [U]  Cancel [Enter]");
    let action = lines.next().transpose()?.unwrap_or_default();
    let mode = match action.trim().to_ascii_uppercase().as_str() {
        "I" => "--install",
        "U" => "--uninstall",
        "" => return Ok(()),
        _ => return Err(fail("unknown action")),
    };
    #[cfg(feature = "qwen")]
    if mode == "--install" {
        eprintln!("正在校验模型并生成索引，请等待完成 / Verifying model and preparing index…");
    }
    let result = run(agent, mode)?;
    if let Some(backup) = result["backup"].as_str() {
        eprintln!("备份 / Backup: {backup}");
    }
    if let Some(backup) = result["instructionsBackup"].as_str() {
        eprintln!("指令备份 / Instructions backup: {backup}");
    }
    if result["instructionsChanged"] == true
        || result["hooksChanged"] == true
        || result["copied"] == true
        || result["moduleCopied"] == true
    {
        eprintln!("请重启并新建会话 / Restart and start a new session.");
    } else {
        eprintln!("配置未变 / No change");
    }
    if mode == "--install" {
        if agent == Agent::Codex {
            eprintln!(
                "额外 Hook 功能需在 Codex CLI /hooks 审核 / Review optional hooks in /hooks."
            );
        }
        match run(agent, "--doctor") {
            Ok(status) => {
                eprintln!(
                    "本地自动候选 / Local automatic candidates: {}",
                    status["automaticSkills"]
                );
                if let Some(model) = status["embeddingModel"].as_str() {
                    eprintln!("向量模型 / Embeddings: {model}");
                }
                #[cfg(feature = "bundled")]
                if agent
                    .home()?
                    .join("skills/router-meeting-notes/SKILL.md")
                    .is_file()
                {
                    eprintln!(
                        "试一试 / Try: 请把以下会议记录整理成决策和待办：周五小李交报告。\nTurn these meeting notes into action items: Lee will deliver the report on Friday."
                    );
                }
                if status["automaticSkills"] == 0 {
                    eprintln!("未找到技能，请在 Agent 中检查技能列表 / Check the agent's skills.");
                }
            }
            Err(err) => eprintln!("自检失败 / Check failed: {err}"),
        }
    }
    Ok(())
}
