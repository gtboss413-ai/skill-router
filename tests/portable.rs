//! 外部进程使用新的 HOME，不依赖宿主账户、模型、Node 或其他技能库。
use serde_json::{Value, json};
use std::{
    env, fs,
    io::Write,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::atomic::{AtomicUsize, Ordering},
};

struct Host(PathBuf);
impl Drop for Host {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
impl Host {
    fn new() -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let home = env::temp_dir().join(format!(
            "router '新 HOME' {}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&home).unwrap();
        fs::create_dir(home.join("work")).unwrap();
        Self(home)
    }
    fn write(&self, name: &str, data: &str) {
        let file = self.0.join(name);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, data).unwrap();
    }
    fn skill(&self, slug: &str, desc: &str, extra: &str) {
        self.write(&format!(".codex/skills/{slug}/SKILL.md"),&format!("---\nname: {slug}\ndescription: {desc}\n{extra}\n---\nPrivate skill instructions must never be injected."));
    }
    fn config(&self, settings: Value) {
        self.write(".codex/skill-router/config.json", &settings.to_string());
    }
    fn process(&self, path: &Path, mode: &str, input: Value, ok: bool) -> Value {
        self.invoke(path, &[mode], input, ok)
    }
    fn agent(&self, agent: &str, mode: &str, input: Value) -> Value {
        self.invoke(
            Path::new(env!("CARGO_BIN_EXE_skill-router")),
            &["--agent", agent, mode],
            input,
            true,
        )
    }
    fn invoke(&self, path: &Path, args: &[&str], input: Value, ok: bool) -> Value {
        let mut child = Command::new(path)
            .args(args)
            .env_remove("DSH_HOME")
            .env_remove("DSH_AGENTS_HOME")
            .env_remove("KIMI_CODE_HOME")
            .env_remove("QWEN_HOME")
            .env_remove("SKILL_ROUTER_OFFLINE")
            .env("HOME", &self.0)
            .env("USERPROFILE", &self.0)
            .env("CODEX_HOME", self.0.join(".codex"))
            .current_dir(self.0.join("work"))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let _ = child
            .stdin
            .take()
            .unwrap()
            .write_all(input.to_string().as_bytes());
        let output = child.wait_with_output().unwrap();
        assert_eq!(
            output.status.success(),
            ok,
            "{args:?} {}",
            String::from_utf8_lossy(&output.stderr)
        );
        if !ok {
            return Value::Null;
        }
        serde_json::from_slice(&output.stdout).unwrap()
    }
    fn run(&self, mode: &str, prompt: &str) -> Value {
        self.process(
            Path::new(env!("CARGO_BIN_EXE_skill-router")),
            mode,
            json!({"prompt":prompt}),
            true,
        )
    }
    fn check_fail(&self, mode: &str) {
        self.process(
            Path::new(env!("CARGO_BIN_EXE_skill-router")),
            mode,
            json!({}),
            false,
        );
    }
    fn route(&self, prompt: &str) -> String {
        self.run("--hook", prompt)["hookSpecificOutput"]["additionalContext"]
            .as_str()
            .unwrap_or("")
            .to_owned()
    }
}

#[test]
fn no_provider_means_explicit_invocation_only() {
    let h = Host::new();
    assert!(h.route("Please find labels").is_empty());
    h.skill(
        "orchard",
        "比较果园各地块的灌溉记录，找出缺水异常并汇总周报",
        "",
    );
    h.skill(
        "tide-log",
        "Analyze tidal range at a coastal station and flag unusually high readings.",
        "",
    );
    h.skill(
        "horario",
        "Comparar horarios de trenes y calcular conexiones entre estaciones.",
        "",
    );
    for (q, name) in [
        ("请根据果园的灌溉记录标出缺水地块", "orchard"),
        (
            "Analyze high tidal readings at the new coastal station",
            "tide-log",
        ),
        (
            "Comparar los horarios de trenes entre dos estaciones",
            "horario",
        ),
    ] {
        assert_eq!(h.run("--hook", q), json!({}), "{q}");
        let detail = h.run("--explain", q);
        assert_eq!(detail["recall"]["backend"], "disabled");
        assert_eq!(detail["recall"]["candidates"], json!([]));
        assert_eq!(detail["recall"]["total"], 0);
        assert_eq!(detail["recall"]["intent"], "");
        assert!(h.route(&format!("${name}")).contains("Auto-invoke"));
    }
    assert!(!h.0.join(".codex/skill-router/cache").exists());
    assert!(h.route("Thanks").is_empty());
    let p = h.0.join(".codex/skills/orchard/SKILL.md");
    fs::remove_file(p).unwrap();
    assert!(h.route("$orchard").is_empty());
    assert_eq!(h.run("--catalog", "")["sources"], 2);
}

#[test]
fn explicit_commands_are_not_mentions() {
    let h = Host::new();
    h.skill(
        "manual-test",
        "Inspect mechanical bearings.",
        "disable-model-invocation: true",
    );
    for prompt in [
        "$manual-test check",
        "/manual-test",
        "use manual-test",
        "请使用 $manual-test 检查",
    ] {
        assert!(h.route(prompt).contains("Auto-invoke"), "{prompt}");
    }
    for prompt in [
        "manual-test",
        "do not use manual-test",
        "引文 “$manual-test”",
        "`$manual-test`",
        "不要调用 $manual-test",
        "/manual-test/subdir",
        " > $manual-test",
        "```txt\n$manual-test\n```",
        "test!(VALUE, \"$manual-test\");\nwhat is this?",
        "# Files mentioned by the user:\n$manual-test\n## My request:\nhello",
        "Please install $manual-test",
        "This is $manual-test",
    ] {
        assert!(h.route(prompt).is_empty(), "{prompt}");
    }
    h.config(json!({"disabled":["manual-test"]}));
    assert!(h.route("$manual-test").is_empty());
}

#[test]
fn user_examples_preferences_and_profiles_do_not_guess_offline() {
    let h = Host::new();
    let message = "planificar jornadas con carga nocturna";
    h.skill("north", message, "");
    h.config(json!({
        "defaults": false,
        "syntax": {"verbs":["invocar"],"deny":["evita"]},
        "examples": {"forecast":[message]},
        "preferences": {"forecast":["north"]},
        "prefer": ["north"],
        "profiles": {"work":{"shipping":[message]}},
        "flow": {"forecast":{"inherit":true,"references":[message]}}
    }));
    let detail = h.run("--explain", message);
    assert_eq!(detail["profiles"], json!({}));
    assert_eq!(detail["recall"]["intent"], "");
    assert_eq!(detail["recall"]["follow"], false);
    assert_eq!(h.run("--hook", message), json!({}));
    assert!(h.route("invocar north").contains("Auto-invoke"));
    assert!(h.route("evita invocar north").is_empty());
}

#[test]
fn project_cannot_set_endpoint_or_expand_policy() {
    let h = Host::new();
    h.skill(
        "local-note",
        "Correlate medical textbook chapter references.",
        "",
    );
    h.write(
        "work/.codex/skill-router.json",
        r#"{"embedding":{"endpoint":"https://example.invalid/api","model":"anything"}}"#,
    );
    assert_eq!(h.run("--catalog", "")["projectWarning"], false);
    h.config(json!({"projectSettings":true}));
    assert_eq!(h.run("--catalog", "")["projectWarning"], true);
    assert!(
        h.route("Correlate medical textbook chapter references")
            .is_empty()
    );
    h.write("work/.codex/skill-router.json", r#"{"maxCandidates":0}"#);
    assert!(
        h.route("Correlate medical textbook chapter references")
            .is_empty()
    );
    assert!(h.route("$local-note").contains("local-note"));
    h.write(
        "work/.codex/skill-router.json",
        r#"{"disabled":["local-note"]}"#,
    );
    assert!(h.route("$local-note").is_empty());
    for endpoint in [
        "https://example.invalid/v1",
        "http://10.1.1.1:80/api",
        "http://127.0.0.1:80/test\r\nInjected",
        "http://localhost:8080/v1",
    ] {
        h.config(json!({"embedding":{"endpoint":endpoint,"model":"any"}}));
        h.check_fail("--catalog");
        assert!(h.route("$local-note").is_empty());
    }
}

#[test]
fn private_and_quoted_prompts_are_not_exposed() {
    let h = Host::new();
    h.skill("alpha-tool", "Scheduling examples and booking.", "");
    let marker = "PRIVATE_TEST_DO_NOT_STORE";
    let text = format!("password={marker}");
    let detail = h.run("--explain", &text);
    assert_eq!(detail["private"], true);
    assert_eq!(detail["recall"]["backend"], "skipped");
    assert!(!detail.to_string().contains(marker));
    let index = fs::read_to_string(h.0.join(".codex/skill-router/index.json")).unwrap();
    assert!(!index.contains(marker));
    assert!(!index.contains("Private skill instructions"));
    assert!(!h.0.join(".codex/skill-router/cache").exists());
    assert!(h.route(&text).is_empty());
}

#[test]
fn install_is_explicit_idempotent_reversible() {
    let h = Host::new();
    let old = json!({"hooks":{"UserPromptSubmit":[{"hooks":[{"type":"command","command":"other"}]}]},"sibling":42});
    h.write(".codex/hooks.json", &old.to_string());
    h.write(".codex/config.toml", "# untouched\n");
    let file = h.0.join(".codex/hooks.json");
    let preview = h.run("--preview", "");
    assert_eq!(
        serde_json::from_slice::<Value>(&fs::read(&file).unwrap()).unwrap(),
        old
    );
    let installed = h.run("--install", "");
    assert_eq!(installed["hooksChanged"], true);
    let target = Path::new(preview["target"].as_str().unwrap());
    assert!(target.is_file());
    assert_eq!(h.run("--install", "")["hooksChanged"], false);
    h.skill("new-skill", "Evaluate railway lines", "");
    assert!(
        h.process(target, "--hook", json!({"prompt":"$new-skill"}), true)
            .to_string()
            .contains("new-skill")
    );
    assert_eq!(h.run("--uninstall", "")["hooksChanged"], true);
    assert!(!target.exists());
    assert_eq!(h.run("--uninstall", "")["hooksChanged"], false);
    assert_eq!(
        serde_json::from_slice::<Value>(&fs::read(&file).unwrap()).unwrap(),
        old
    );
    assert_eq!(
        fs::read_to_string(h.0.join(".codex/config.toml")).unwrap(),
        "# untouched\n"
    );
    h.write(".codex/hooks.json", "{");
    h.check_fail("--install");
    assert_eq!(fs::read_to_string(file).unwrap(), "{");
    assert!(!target.exists());
}

#[test]
fn qualified_names_survive_collisions_and_missing_commands_abstain() {
    let h = Host::new();
    h.skill(
        "north",
        "Analyze coastal harbors and seagull nesting seasons.",
        "",
    );
    for plug in ["first", "second"] {
        h.write(
            &format!(".codex/plugins/cache/source/{plug}/1.0/skills/north/SKILL.md"),
            "---\nname: north\ndescription: Compose a shipping forecast.\n---\n",
        );
    }
    assert_eq!(
        h.run("--catalog", "")["skills"].as_array().unwrap().len(),
        3
    );
    assert!(h.route("$north").contains("\"north\""));
    assert!(h.route("$first:north").contains("\"first:north\""));
    assert!(h.route("/second:north").contains("\"second:north\""));
    assert!(
        h.route("$missing analyze coastal harbors and seagull nesting seasons")
            .is_empty()
    );
    fs::remove_file(h.0.join(".codex/skills/north/SKILL.md")).unwrap();
    assert!(h.route("$north").is_empty());
    h.config(json!({"disabled":["first:north"]}));
    assert!(h.route("$first:north").is_empty());
    assert!(h.route("$second:north").contains("\"second:north\""));
}

#[test]
fn implicit_prerequisites_must_be_resolvable() {
    let h = Host::new();
    let (config, server) = model(1, None, |text| {
        if text.starts_with("pottery ") || text.starts_with("Analyze ") {
            [1, 0, 0]
        } else {
            [0, 1, 0]
        }
    });
    h.config(config);
    let q = "Analyze ancient pottery fragments in the collection";
    h.skill("pottery", q, "requires-skills: [helper]");
    h.skill(
        "helper",
        "Workspace preparation",
        "requires-skills: [reader]",
    );
    assert!(h.route(q).is_empty());
    h.skill(
        "reader",
        "Read sample identifiers",
        "requires-skills: [helper]",
    );
    assert!(h.route(q).is_empty());
    h.skill("reader", "Read sample identifiers", "");
    assert!(h.route(q).contains("pottery"));
    assert_eq!(server.join().unwrap()[0].len(), 4);
    h.config(json!({"defaults": false, "disabled":["reader"],"embedding":{"endpoint":"http://127.0.0.1:1/v1/embeddings","model":"disabled"}}));
    assert_eq!(h.run("--explain", q)["recall"]["total"], 0);
    assert!(h.route(q).is_empty());
}

// 由测试提供向量。倒序返回结果，确保客户端按 index 校验并还原顺序。
fn model(
    requests: usize,
    invalid_at: Option<usize>,
    encode: fn(&str) -> [i32; 3],
) -> (Value, std::thread::JoinHandle<Vec<Vec<Value>>>) {
    use std::io::{BufRead, BufReader, Read};
    use std::net::TcpListener;
    use std::time::{Duration, Instant};
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    listener.set_nonblocking(true).unwrap();
    let endpoint = format!("http://{}/custom/embed", listener.local_addr().unwrap());
    let server = std::thread::spawn(move || {
        let mut calls = Vec::new();
        let start = Instant::now();
        while calls.len() < requests && start.elapsed() < Duration::from_secs(10) {
            let Ok((mut stream, _)) = listener.accept() else {
                std::thread::sleep(Duration::from_millis(1));
                continue;
            };
            // BSD 系统的已接受连接可能继承监听器的非阻塞标志。
            stream.set_nonblocking(false).unwrap();
            stream
                .set_read_timeout(Some(Duration::from_secs(1)))
                .unwrap();
            let mut reader = BufReader::new(&mut stream);
            let mut line = String::new();
            reader.read_line(&mut line).unwrap();
            assert!(line.starts_with("POST /custom/embed "));
            let mut len = 0;
            loop {
                line.clear();
                assert!(reader.read_line(&mut line).unwrap() > 0);
                if line == "\r\n" {
                    break;
                }
                if let Some(s) = line.strip_prefix("Content-Length: ") {
                    len = s.trim().parse().unwrap();
                }
            }
            let mut data = vec![0; len];
            reader.read_exact(&mut data).unwrap();
            let v: Value = serde_json::from_slice(&data).unwrap();
            let input = v["input"].as_array().unwrap();
            calls.push(input.clone());
            let rows: Vec<_> = input
                .iter()
                .enumerate()
                .rev()
                .map(|(index, text)| {
                    let signal = encode(text.as_str().unwrap());
                    json!({"index":index,"embedding":signal})
                })
                .collect();
            let model = if Some(calls.len()) == invalid_at {
                "wrong-model"
            } else {
                "tiny-fixture"
            };
            let body = json!({"model":model,"data":rows}).to_string();
            write!(
                stream,
                "HTTP/1.0 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{}",
                body.len(),
                body
            )
            .unwrap();
        }
        calls
    });
    let config = json!({"defaults":false,"embedding":{"endpoint":endpoint,"model":"tiny-fixture"},"timeoutMs":400});
    (config, server)
}

#[test]
fn loopback_errors_never_use_cached_documents_to_guess() {
    let h = Host::new();
    let marker = "unique-query-482";
    let prompt = format!("locate forgotten luggage {marker}");
    h.skill("oranges", "Fruit trees ripening in southern valleys.", "");
    h.skill("cases", "Locate forgotten luggage at railway stations.", "");
    let (config, server) = model(3, Some(3), |text| {
        if text.contains("luggage") {
            [0, 8, 0]
        } else {
            [0, 0, 2]
        }
    });
    h.config(config);
    assert!(h.route("password=never-forward").is_empty());
    assert!(h.route("$cases").contains("Auto-invoke"));
    let warm = h.run("--warm", "");
    assert_eq!(warm["complete"], true);
    assert_eq!(warm["summary"]["updated"], 2);
    let before = fs::read_dir(h.0.join(".codex/skill-router/cache"))
        .unwrap()
        .next()
        .unwrap()
        .unwrap()
        .path();
    let count = || fs::read_dir(&before).unwrap().count();
    assert_eq!(count(), 2);
    let info = h.run("--explain", &prompt);
    assert_eq!(info["recall"]["backend"], "semantic");
    assert_eq!(info["recall"]["candidates"][0], "cases");
    assert!(!info.to_string().contains(marker));
    let bad = h.run("--explain", &prompt);
    assert_eq!(bad["recall"]["backend"], "degraded");
    assert_eq!(bad["recall"]["candidates"], json!([]));
    let calls = server.join().unwrap();
    assert_eq!(calls.len(), 3);
    assert_eq!(calls[0].len(), 2);
    assert_eq!(calls[1], vec![json!(prompt)]);
    assert_eq!(count(), 2);
    let offline = h.run("--explain", &prompt);
    assert_eq!(offline["recall"]["backend"], "degraded");
    assert_eq!(offline["recall"]["candidates"], json!([]));
    assert_eq!(h.run("--hook", &prompt), json!({}));
    assert!(h.route("$cases").contains("Auto-invoke"));
}

#[test]
fn vector_wins_even_when_another_description_is_identical_to_the_query() {
    let h = Host::new();
    let query = "Compare station arrival and departure times";
    h.skill("first", query, "");
    h.skill("second", "核对列车的到发时刻", "");
    let (config, server) = model(2, None, |text| {
        if text.starts_with("first ") {
            [0, 1, 0]
        } else if text == "unrelated" {
            [0, 0, 1]
        } else {
            [1, 0, 0]
        }
    });
    h.config(config);
    let message = h.route(query);
    assert!(message.contains("second") && !message.contains("first"));
    assert!(!message.contains("Auto-invoke") && !message.contains("Private"));
    assert_eq!(h.run("--hook", "unrelated"), json!({}));
    assert_eq!(server.join().unwrap().len(), 2);
}

#[test]
fn user_labels_use_one_shared_query_and_respect_side_effect_guards() {
    let h = Host::new();
    h.skill("north", "Assess a journey.", "side-effects: write");
    let (mut config, server) = model(2, None, |text| {
        if text.starts_with("north ") {
            [0, 1, 0]
        } else {
            [1, 0, 0]
        }
    });
    config["examples"] = json!({"forecast":["sample"]});
    config["preferences"] = json!({"forecast":["north"]});
    config["profiles"] = json!({"work":{"shipping":["transport"]}});
    h.config(config);
    let detail = h.run("--explain", "完全不同的问法");
    assert_eq!(detail["profiles"]["work"]["label"], "shipping");
    assert_eq!(detail["recall"]["intent"], "forecast");
    assert_eq!(detail["recall"]["candidates"], json!(["north"]));
    assert_eq!(h.run("--hook", "只读，完全不同的问法"), json!({}));
    let calls = server.join().unwrap();
    assert_eq!(calls.len(), 2);
    assert_eq!(calls[0].len(), 4);
    assert_eq!(calls[1].len(), 1);
}

#[test]
fn weak_preference_is_optional_and_still_checks_scope() {
    let host = Host::new();
    host.skill("north", "Plan a journey.", "side-effects: write");
    let (mut config, server) = model(4, None, |text| match text {
        "journey" => [66, 75, 0],
        "nearby" => [60, 80, 0],
        value if value.starts_with("north ") => [3, 5, 0],
        _ => [1, 0, 0],
    });
    config["examples"] = json!({"travel":["journey"],"other":["nearby"]});
    config["preferences"] = json!({"travel":["north"]});
    host.config(config.clone());
    let detail = host.run("--explain", "trip");
    assert_eq!(detail["recall"]["intent"], "");
    assert_eq!(detail["recall"]["candidates"], json!(["north"]));
    assert_eq!(host.route("trip"), "SKILL ROUTE V4: Consider north.");
    assert!(host.route("只读，trip").is_empty());
    config["flow"] = json!({"travel":{"silent":true}});
    host.config(config);
    assert!(host.route("trip").is_empty());
    let calls = server.join().unwrap();
    assert_eq!(calls.len(), 4);
    assert!(calls[1..].iter().all(|call| call.len() == 1));
}

#[test]
fn no_partial_directory_bias_when_cold() {
    let h = Host::new();
    for slug in ["one", "two", "three", "four"] {
        h.skill(slug, "Shared title", "");
    }
    let (config, server) = model(2, None, |text| {
        if text.starts_with("one ") || text == "request" {
            [1, 0, 0]
        } else {
            [0, 1, 0]
        }
    });
    h.config(config);
    let first = h.run("--explain", "request");
    assert_eq!(first["recall"]["backend"], "warming");
    assert_eq!(first["recall"]["candidates"], json!([]));
    let second = h.run("--explain", "request");
    assert_eq!(second["recall"]["backend"], "semantic");
    assert_eq!(second["recall"]["candidates"], json!(["one"]));
    assert_eq!(server.join().unwrap().len(), 2);
}

#[test]
fn timeout_is_silent_even_for_a_verbatim_description() {
    use std::net::TcpListener;
    use std::time::Duration;
    let h = Host::new();
    let phrase = "Inspect every rail connection";
    h.skill("rail", phrase, "");
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    h.config(json!({
        "defaults": false,
        "timeoutMs": 15,
        "embedding":{"endpoint":format!("http://{}/slow",listener.local_addr().unwrap()),"model":"test"},
        "examples":{"travel":[phrase]},
        "preferences":{"travel":["rail"]}
    }));
    // 监听端口不应答。即使与样例和技能介绍完全相同，超时也必须无提示。
    let before = std::time::Instant::now();
    let detail = h.run("--explain", phrase);
    assert_eq!(detail["recall"]["backend"], "degraded");
    assert_eq!(detail["recall"]["candidates"], json!([]));
    assert_eq!(detail["recall"]["intent"], "");
    assert_eq!(h.run("--hook", phrase), json!({}));
    assert!(before.elapsed() < Duration::from_secs(3));
    assert!(h.route("$rail").contains("Auto-invoke"));
}

#[test]
fn follow_up_requires_vectors_and_a_completed_turn_from_the_same_session() {
    let h = Host::new();
    h.skill("workshop", "Organize a workshop.", "");
    let name = ".codex/sessions/rollout-2026-01-01-demo.jsonl";
    let log = [
        json!({"ordinal":0,"type":"session_meta","payload":{"id":"demo"}}),
        json!({"ordinal":1,"type":"event_msg","payload":{"type":"task_started","turn_id":"a"}}),
        json!({"ordinal":2,"type":"response_item","payload":{
            "type":"message","role":"developer",
            "content":[{"type":"input_text","text":"SKILL ROUTE V4: Optional only (verify fit and scope): workshop. Phase hint=prepare."}],
            "internal_chat_message_metadata_passthrough":{
                "turn_id":"a","content_item_kinds":["hooks.additional_context"],
                "content_item_metadata":[{"provenance":{"type":"harness","hook":true}}]
            }
        }}),
        json!({"ordinal":3,"type":"event_msg","payload":{"type":"task_complete","turn_id":"a"}}),
    ].map(|row| row.to_string()).join("\n")+"\n";
    h.write(name, &log);
    let invoke = |sid: &str| {
        h.process(
            Path::new(env!("CARGO_BIN_EXE_skill-router")),
            "--hook",
            json!({"prompt":"继续上次的事","session_id":sid,"transcript_path":h.0.join(name)}),
            true,
        )
    };
    let (mut config, server) = model(3, None, |_| [0, 0, 1]);
    config["examples"] = json!({"next":["go on"]});
    config["flow"] = json!({"next":{"inherit":true,"references":["carry on"]}});
    h.config(config);
    let response = invoke("demo");
    let hint = response["hookSpecificOutput"]["additionalContext"]
        .as_str()
        .unwrap();
    assert!(hint.contains("Phase hint=prepare.") && !hint.contains("workshop"));
    assert_eq!(invoke("wrong"), json!({}));
    h.write(
        name,
        &format!("{log}{}\n", json!({"ordinal":4,"type":"compacted"})),
    );
    assert_eq!(invoke("demo"), json!({}));
    assert_eq!(server.join().unwrap().len(), 3);
    h.write(name, &log);
    // 目录、样例、阶段和所有历史向量仍在，服务已经停止。
    assert_eq!(invoke("demo"), json!({}));
}

const HOSTS: [(&str, &str, &str); 8] = [
    ("codex", ".codex", "hooks.json"),
    ("dsh", ".dsh", "cordis.patch.yml"),
    ("trae-cn", ".trae-cn", "hooks.json"),
    ("qwen", ".qwen", "settings.json"),
    ("kimi", ".kimi-code", "config.toml"),
    ("codebuddy", ".codebuddy", "settings.json"),
    ("qoder-cn", ".qoder-cn", "settings.json"),
    ("qoder", ".qoder", "settings.json"),
];

#[test]
fn agent_registration_preserves_existing_settings() {
    for (agent, dir, file) in HOSTS {
        let h = Host::new();
        let input = match agent {
            "dsh" => "# keep\n- id: agent-default-model\n  config:\n    model: owner-selected\n",
            "kimi" => {
                "# keep\ndefault_model = 'owner-selected'\n[[hooks]]\nevent = 'Stop'\ncommand = 'other'\n"
            }
            _ => {
                r#"{"model":"owner-selected","hooks":{"Stop":[{"hooks":[{"type":"command","command":"other"}]}]}}"#
            }
        };
        let path = format!("{dir}/{file}");
        h.write(&path, input);
        let p = h.0.join(path);
        let run = |mode| h.agent(agent, mode, json!({}));
        let target = PathBuf::from(run("--preview")["target"].as_str().unwrap());
        assert!(!target.exists());
        assert_eq!(fs::read_to_string(&p).unwrap(), input);
        let result = run("--install");
        assert_eq!(result["trustChanged"], false);
        assert_eq!(result["hooksChanged"], true);
        assert!(target.is_file());
        let after = fs::read_to_string(&p).unwrap();
        assert!(after.contains("owner-selected"));
        if agent == "dsh" {
            assert!(target.with_file_name("dsh.mjs").is_file());
            assert!(after.contains("id: skill-router"));
        } else {
            assert!(after.contains("SessionStart") && after.contains("UserPromptSubmit"));
            if cfg!(windows) && agent == "qwen" {
                let cfg: Value = serde_json::from_str(&after).unwrap();
                for event in ["SessionStart", "UserPromptSubmit"] {
                    let hook = &cfg["hooks"][event][0]["hooks"][0];
                    assert_eq!(hook["command"], target.to_str().unwrap());
                    assert_eq!(hook["args"], json!(["--agent", "qwen", "--hook"]));
                }
            } else {
                assert_eq!(after.matches(&format!("--agent {agent} --hook")).count(), 2);
            }
            if agent == "trae-cn" {
                assert_eq!(serde_json::from_str::<Value>(&after).unwrap()["version"], 1);
            }
        }
        assert_eq!(run("--install")["hooksChanged"], false);
        assert_eq!(fs::read_to_string(&p).unwrap(), after);
        if agent != "codex" {
            assert!(!h.0.join(".codex").exists());
        }
        assert_eq!(run("--uninstall")["removed"], true);
        assert!(!target.exists() && !target.with_file_name("dsh.mjs").exists());
        assert_eq!(run("--uninstall")["hooksChanged"], false);
        let restored = fs::read_to_string(p).unwrap();
        if file.ends_with(".json") {
            let cfg: Value = serde_json::from_str(&restored).unwrap();
            assert_eq!(cfg["model"], "owner-selected");
            assert_eq!(
                cfg["hooks"],
                serde_json::from_str::<Value>(input).unwrap()["hooks"]
            );
        } else {
            assert_eq!(restored, input);
        }
    }
}

fn fixture(h: &Host, root: &str, name: &str, extra: &str) {
    h.write(
        &format!("{root}/skills/{name}/SKILL.md"),
        &format!("---\nname: {name}\ndescription: sundial direction\n{extra}\n---\nBODY_MARKER"),
    );
}

#[test]
fn native_catalogs_are_isolated_and_never_rank_text() {
    let h = Host::new();
    for (agent, dir, _) in HOSTS {
        fixture(&h, dir, agent, "");
    }
    for (agent, _, _) in HOSTS {
        let catalog = h.agent(agent, "--catalog", json!({}));
        assert_eq!(catalog["skills"].as_array().unwrap().len(), 1);
        assert_eq!(catalog["skills"][0]["label"], agent);
        assert_eq!(catalog["decisionBy"], "current-agent-model");
        let hook = |input| h.agent(agent, "--hook", input);
        let start = hook(json!({"hook_event_name":"SessionStart","model":"never-echo"}));
        let hint = &start["hookSpecificOutput"];
        assert_eq!(hint["hookEventName"], "SessionStart");
        assert!(hint["additionalContext"].as_str().unwrap().len() < 180);
        assert!(!start.to_string().contains("never-echo"));
        assert_eq!(hook(json!({"prompt":"sundial direction"})), json!({}));
        let prompt = "$".to_owned() + agent;
        assert_eq!(
            hook(json!({"hook_event_name":"PreToolUse","prompt":prompt})),
            json!({})
        );
        let result = hook(
            json!({"hook_event_name":"UserPromptSubmit","prompt":prompt,"model":"never-echo"}),
        );
        assert_eq!(
            result["hookSpecificOutput"]["hookEventName"],
            "UserPromptSubmit"
        );
        let text = result.to_string();
        assert!(
            text.contains(agent) && !text.contains("BODY_MARKER") && !text.contains("never-echo")
        );
    }
}

#[test]
fn original_text_and_live_skill_visibility_win() {
    let h = Host::new();
    for dir in [".dsh", ".kimi-code", ".qwen"] {
        fixture(&h, dir, "alpha", "");
    }
    let hook = |agent, input| h.agent(agent, "--hook", input);
    let mixed = json!({"prompt":[{"type":"image_url","text":"$other"},{"type":"text","text":"$alpha"},{"type":"tool_result","text":"$other"}]});
    assert!(hook("kimi", mixed).to_string().contains("alpha"));
    assert_eq!(
        hook(
            "kimi",
            json!({"prompt":[{"type":"tool_result","text":"$alpha"}]})
        ),
        json!({})
    );
    assert_eq!(
        hook(
            "qwen",
            json!({"submitted_prompt":"hello","prompt":"$alpha"})
        ),
        json!({})
    );
    assert!(
        hook(
            "qwen",
            json!({"submitted_prompt":"$alpha","prompt":"hello"})
        )
        .to_string()
        .contains("alpha")
    );
    fixture(&h, ".dsh", "hidden", "disable-model-invocation: true");
    fixture(&h, ".dsh", "background", "user-invocable: false");
    h.write(
        ".dsh/skills/nested/inside/SKILL.md",
        "---\nname: inside\ndescription: nested\n---\n",
    );
    h.write(
        ".dsh/skills/flat.md",
        "---\nname: flat\ndescription: simple\n---\n",
    );
    let cat = h.agent("dsh", "--catalog", json!({}));
    assert_eq!(cat["skills"].as_array().unwrap().len(), 2);
    assert!(cat.to_string().contains("flat"));
    for name in ["hidden", "background", "inside"] {
        assert_eq!(
            hook("dsh", json!({"prompt":"$".to_owned()+name})),
            json!({})
        );
    }
    assert_eq!(
        hook("dsh", json!({"prompt":"$alpha","visible_skills":[]})),
        json!({})
    );
    assert!(
        hook("dsh", json!({"prompt":"$alpha","visible_skills":["alpha"]}))
            .to_string()
            .contains("alpha")
    );
}

#[test]
fn refuses_unsafe_edits_and_unknown_agents() {
    let h = Host::new();
    let exe = Path::new(env!("CARGO_BIN_EXE_skill-router"));
    for (agent, path, source) in [
        ("qwen", ".qwen/settings.json", "{\"hooks\":false}"),
        ("kimi", ".kimi-code/config.toml", "unfinished = ["),
        ("dsh", ".dsh/cordis.patch.yml", "invalid: root"),
        ("trae-cn", ".trae-cn/hooks.json", "{\"version\":2}"),
    ] {
        h.write(path, source);
        h.invoke(exe, &["--install", "--agent", agent], json!({}), false);
        assert_eq!(fs::read_to_string(h.0.join(path)).unwrap(), source);
        assert!(
            !h.0.join(path)
                .parent()
                .unwrap()
                .join("skill-router")
                .exists()
        );
    }
    for args in [
        ["--install", "--agent", "typo"],
        ["--agent", "dsh", "--bridge"],
        ["--install", "--hook", "--install"],
    ] {
        h.invoke(exe, &args, json!({}), false);
    }
    assert!(!h.0.join(".codex").exists());
}

#[test]
fn managed_entries_do_not_overwrite_manual_edits() {
    let exe = Path::new(env!("CARGO_BIN_EXE_skill-router"));
    for (agent, path, from, to) in [
        ("qwen", ".qwen/settings.json", "--hook", "--custom"),
        (
            "kimi",
            ".kimi-code/config.toml",
            "timeout = 3",
            "timeout = 8",
        ),
        (
            "dsh",
            ".dsh/cordis.patch.yml",
            "id: skill-router",
            "id: owner-edited",
        ),
    ] {
        let h = Host::new();
        let result = h.agent(agent, "--install", json!({}));
        let p = h.0.join(path);
        let original = fs::read_to_string(&p).unwrap();
        let edited = original.replace(from, to);
        assert_ne!(original, edited);
        h.write(path, &edited);
        for mode in ["--install", "--uninstall"] {
            h.invoke(exe, &["--agent", agent, mode], json!({}), false);
            assert_eq!(fs::read_to_string(&p).unwrap(), edited);
            assert!(Path::new(result["target"].as_str().unwrap()).is_file());
        }
    }
}

#[test]
fn dsh_empty_sequence_and_setup_cancel_are_reversible() {
    let h = Host::new();
    let path = ".dsh/cordis.patch.yml";
    let empty = "\n[]\r\n";
    h.write(path, empty);
    for mode in ["--install", "--install", "--uninstall"] {
        h.agent("dsh", mode, json!({}));
    }
    assert_eq!(fs::read_to_string(h.0.join(path)).unwrap(), empty);
    let mut child = Command::new(env!("CARGO_BIN_EXE_skill-router"))
        .arg("--setup")
        .env("CODEX_HOME", h.0.join(".codex"))
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(b"1\n\n").unwrap();
    assert!(child.wait().unwrap().success());
    assert!(!h.0.join(".codex").exists());
}

#[test]
fn second_installer_cannot_undo_an_active_installation() {
    let h = Host::new();
    let base = h.0.join(".dsh/skill-router");
    fs::create_dir_all(&base).unwrap();
    let lock = fs::File::create(base.join("install.lock")).unwrap();
    lock.lock().unwrap();
    let exe = Path::new(env!("CARGO_BIN_EXE_skill-router"));
    h.invoke(exe, &["--agent", "dsh", "--install"], json!({}), false);
    assert!(!base.join("bin").exists());
    assert!(!h.0.join(".dsh/cordis.patch.yml").exists());
    drop(lock);
    let target = h.agent("dsh", "--install", json!({}))["target"]
        .as_str()
        .unwrap()
        .to_owned();
    let lock = fs::File::open(base.join("install.lock")).unwrap();
    lock.lock().unwrap();
    h.invoke(exe, &["--agent", "dsh", "--uninstall"], json!({}), false);
    assert!(Path::new(&target).is_file() && base.join("bin/dsh.mjs").is_file());
    drop(lock);
    assert_eq!(h.agent("dsh", "--uninstall", json!({}))["removed"], true);
}

#[test]
fn native_policy_survives_without_hooks_and_is_reversible() {
    for ((agent, dir, _), name) in HOSTS.into_iter().zip([
        "AGENTS.md",
        "AGENTS.md",
        "user_rules/skill-router.md",
        "QWEN.md",
        "AGENTS.md",
        "rules/skill-router.md",
        "AGENTS.md",
        "AGENTS.md",
    ]) {
        let home = Host::new();
        let path = format!("{dir}/{name}");
        let original = "# Owner\r\n个人规则";
        home.write(&path, original);
        fixture(&home, dir, "sundial", "");
        let run = |mode| home.agent(agent, mode, json!({}));
        let file = home.0.join(&path);
        assert_eq!(
            Path::new(run("--preview")["instructions"].as_str().unwrap()),
            file
        );
        assert_eq!(fs::read_to_string(&file).unwrap(), original);
        assert_eq!(run("--install")["instructionsChanged"], true);
        assert_eq!(run("--install")["instructionsChanged"], false);
        let installed = fs::read_to_string(&file).unwrap();
        assert!(installed.starts_with(original));
        assert_eq!(installed.matches("Before each task").count(), 1);
        assert!(installed.len() - original.len() <= 180);
        assert!(!installed.contains("sundial"));
        if agent == "codex" {
            assert!(installed.contains("listed paths only"));
        }

        let status = run("--doctor");
        assert_eq!(status["registered"], true);
        assert_eq!(status["policyInstalled"], true);
        assert_eq!(
            status["automaticSkills"],
            if cfg!(feature = "bundled") { 2 } else { 1 }
        );
        assert_eq!(status["trust"], "unknown");
        for input in [
            json!({"hook_event_name":"SessionStart"}),
            json!({"prompt":"How does a sundial work?"}),
        ] {
            let output = home.agent(agent, "--hook", input.clone());
            if cfg!(feature = "bundled") && input.get("prompt").is_some() {
                assert!(output.to_string().contains("sundial"), "{agent}: {output}");
            } else {
                assert_eq!(output, json!({}));
            }
        }
        home.write(&path, &format!("{installed}\nMore personal rules"));
        run("--uninstall");
        assert_eq!(
            fs::read_to_string(file).unwrap(),
            format!("{original}\nMore personal rules")
        );
        assert_eq!(run("--doctor")["policyInstalled"], false);
    }
}

#[test]
fn override_and_edited_policy_are_protected() {
    let home = Host::new();
    home.write(".codex/AGENTS.md", "keep");
    home.write(".codex/AGENTS.override.md", "override");
    let result = home.run("--install", "");
    let path = home.0.join(".codex/AGENTS.override.md");
    assert_eq!(Path::new(result["instructions"].as_str().unwrap()), path);
    assert_eq!(
        fs::read_to_string(home.0.join(".codex/AGENTS.md")).unwrap(),
        "keep"
    );
    let edited = fs::read_to_string(&path)
        .unwrap()
        .replace("Before each task", "custom");
    fs::write(&path, &edited).unwrap();
    home.check_fail("--install");
    home.check_fail("--uninstall");
    assert_eq!(fs::read_to_string(path).unwrap(), edited);
    assert!(Path::new(result["target"].as_str().unwrap()).exists());
}

#[test]
fn feedback_requires_verified_content_even_without_a_hook() {
    let home = Host::new();
    home.skill("sundial", "Read a sundial", "");
    let skill = home.0.join(".codex/skills/sundial/SKILL.md");
    let body = fs::read_to_string(&skill).unwrap();
    let mut rows = vec![json!({"type":"session_meta","payload":{"id":"demo"}})];
    for (id, output) in [("partial", "Read a sundial"), ("complete", body.as_str())] {
        rows.extend([
            json!({"type":"event_msg","payload":{"type":"task_started","turn_id":id}}),
            json!({"type":"response_item","payload":{"type":"function_call","call_id":id,"arguments":json!({"cmd":format!("cat {}",skill.display())}).to_string()}}),
            json!({"type":"response_item","payload":{"type":"function_call_output","call_id":id,"output":output}}),
            json!({"type":"event_msg","payload":{"type":"task_complete","turn_id":id}}),
        ]);
    }
    let name = ".codex/sessions/rollout-test-demo.jsonl";
    home.write(
        name,
        &rows
            .iter()
            .map(Value::to_string)
            .collect::<Vec<_>>()
            .join("\n"),
    );
    let report = home.invoke(
        Path::new(env!("CARGO_BIN_EXE_skill-router")),
        &["--feedback", home.0.join(name).to_str().unwrap()],
        json!({}),
        true,
    );
    assert_eq!(report["completed_with_v4_hint"], 0);
    assert_eq!(report["completed_with_read_without_hint"], 1);
    assert_eq!(
        report["observations"][0]["full_text_visible"],
        json!(["sundial"])
    );
}

#[test]
fn fresh_policy_cleanup_and_preflight_do_not_lose_user_files() {
    let home = Host::new();
    let path = home.0.join(".codex/AGENTS.md");
    assert_eq!(home.run("--doctor", "")["policyInstalled"], false);
    assert!(!path.exists());
    home.run("--install", "");
    home.write(".codex/AGENTS.override.md", "new instructions");
    assert_eq!(
        Path::new(home.run("--preview", "")["instructions"].as_str().unwrap()),
        path
    );
    home.check_fail("--install");
    home.run("--uninstall", "");
    assert!(!path.exists());
    assert_eq!(
        fs::read_to_string(home.0.join(".codex/AGENTS.override.md")).unwrap(),
        "new instructions"
    );
    home.write(".codex/AGENTS.override.md", &"a".repeat(32768));
    home.check_fail("--install");
    assert!(!path.exists());
    home.write(".codex/AGENTS.override.md", "");
    home.write(".codex/AGENTS.md", "");
    home.run("--install", "");
    home.run("--uninstall", "");
    assert_eq!(fs::read_to_string(path).unwrap(), "");
}

#[cfg(unix)]
#[test]
fn rule_symlink_does_not_change_the_destination_or_start_installation() {
    let home = Host::new();
    home.write("original/skill-router.md", "owner");
    fs::create_dir(home.0.join(".codebuddy")).unwrap();
    std::os::unix::fs::symlink(home.0.join("original"), home.0.join(".codebuddy/rules")).unwrap();
    home.invoke(
        Path::new(env!("CARGO_BIN_EXE_skill-router")),
        &["--agent", "codebuddy", "--install"],
        json!({}),
        false,
    );
    assert_eq!(
        fs::read_to_string(home.0.join("original/skill-router.md")).unwrap(),
        "owner"
    );
    assert!(!home.0.join(".codebuddy/settings.json").exists());
    assert!(!home.0.join(".codebuddy/skill-router").exists());
}

#[test]
fn child_recall_is_incremental_and_never_injects_the_source() {
    let home = Host::new();
    let path = ".codex/skills/field/SKILL.md";
    let body = "---\nname: field\ndescription: General field guide\n---\n## Survey\nMeasure the canopy\n## Seeds\nStratify acorns";
    home.write(path, body);
    let (mut config, server) = model(5, None, |text| {
        if text.contains("canopy") || text == "tree height" {
            [1, 0, 0]
        } else {
            [0, 1, 0]
        }
    });
    home.config(config.clone());
    let warm = home.run("--warm", "");
    assert_eq!(warm["summary"]["children"], 2);
    assert_eq!(warm["summary"]["updated"], 3);
    assert_eq!(home.run("--warm", "")["summary"]["updated"], 0);
    let hint = home.route("tree height");
    assert!(hint.contains("field") && !hint.contains("canopy"));
    home.write(
        path,
        &body.replace("Measure the canopy", "Measure soil acidity"),
    );
    assert_eq!(home.run("--warm", "")["summary"]["updated"], 1);
    assert!(home.route("tree height").is_empty());
    config["parentChild"] = json!(false);
    home.config(config);
    assert_eq!(
        home.run("--explain", "tree height")["recall"]["children"],
        0
    );
    let calls = server.join().unwrap();
    assert_eq!(
        calls.iter().map(Vec::len).collect::<Vec<_>>(),
        [3, 1, 1, 1, 1]
    );
    assert!(calls[2][0].as_str().unwrap().contains("soil acidity"));
}

#[test]
fn partial_children_never_bias_ranking_and_filters_still_apply() {
    let home = Host::new();
    home.write(".codex/skills/atlas/SKILL.md", "---\nname: atlas\ndescription: A guide\nside-effects: write\n---\n# Topics\nriver map\n\nriver depth\n\nriver speed");
    home.skill("plain", "Water survey", "");
    let (config, server) = model(3, None, |text| {
        if text.starts_with("plain ") {
            [3, 4, 0]
        } else if text.contains("river") {
            [1, 0, 0]
        } else {
            [0, 0, 1]
        }
    });
    home.config(config);
    let first = home.run("--explain", "river route");
    assert_eq!(first["recall"]["children_ready"], 1);
    assert_eq!(first["recall"]["candidates"], json!(["plain"]));
    let second = home.run("--explain", "river route");
    assert_eq!(second["recall"]["children_ready"], 3);
    assert_eq!(second["recall"]["candidates"], json!(["atlas"]));
    assert_eq!(
        home.run("--explain", "只读 river route")["recall"]["candidates"],
        json!(["plain"])
    );
    assert_eq!(server.join().unwrap().len(), 3);
}

#[test]
fn reference_vectors_require_opt_in_and_remain_under_the_skill() {
    let home = Host::new();
    home.write(".codex/skills/book/SKILL.md", "---\nname: book\ndescription: Guide\n---\n[read](references/one.md) [skip](references/../other.md)");
    home.write(".codex/skills/book/references/one.md", "## Map\nLandmarks");
    home.write(".codex/skills/book/other.md", "## Outside\nNever include");
    let (mut config, server) = model(2, None, |_| [1, 0, 0]);
    home.config(config.clone());
    assert_eq!(home.run("--warm", "")["summary"]["children"], 0);
    config["childReferences"] = json!(true);
    home.config(config);
    assert_eq!(home.run("--warm", "")["summary"]["children"], 1);
    let calls = server.join().unwrap();
    assert_eq!(calls[1], vec![json!("Map Landmarks")]);
}

#[cfg(feature = "bundled")]
#[test]
fn fresh_install_retrieves_offline_without_warmup() {
    let home = Host::new();
    let run = |mode, q| home.agent("codex", mode, json!({"prompt":q}));
    let file = home.0.join(".codex/skills/router-meeting-notes/SKILL.md");
    run("--preview", "");
    assert!(!file.exists());
    run("--install", "");
    assert!(file.is_file());
    assert_eq!(
        run("--doctor", "")["embeddingModel"],
        if cfg!(feature = "qwen") {
            "Qwen3-Embedding-0.6B-Q8_0"
        } else {
            "potion-multilingual-128M-q4"
        }
    );
    let notes = "请把以下会议记录整理成决策和待办：周五小李交报告。";
    let first = run("--explain", notes);
    let a = &first["recall"];
    assert_eq!(a["backend"], "semantic");
    assert_eq!(a["ready"], a["total"]);
    assert!(a["children_ready"].as_u64().unwrap() > 0);
    assert_eq!(a["candidates"], json!(["router-meeting-notes"]));
    let second = run(
        "--explain",
        "Turn these meeting notes into action items with owners and deadlines.",
    );
    assert_eq!(second["recall"]["updated"], 0);
    assert_eq!(second["recall"]["candidates"], a["candidates"]);
    #[cfg(feature = "qwen")]
    {
        assert_eq!(run("--doctor", "")["bundledFilesReady"], true);
        assert_eq!(run("--hook", "帮我预订明天下午的小会议室"), json!({}));
        let repeat = run(
            "--explain",
            "Turn these meeting notes into action items with owners and deadlines.",
        );
        assert_eq!(
            repeat["recall"]["candidates"],
            second["recall"]["candidates"]
        );
        assert_eq!(
            repeat["recall"]["similarity"],
            second["recall"]["similarity"]
        );
        assert_eq!(run("--hook", "今天的会议几点结束"), json!({}));
        assert_eq!(run("--hook", "先别做，等我的下一条消息"), json!({}));
    }
    assert_eq!(run("--hook", "Please book a meeting room"), json!({}));
    assert_eq!(run("--hook", "今天天气怎么样"), json!({}));
    run("--uninstall", "");
    assert!(!file.exists());
    #[cfg(feature = "qwen")]
    assert!(!home.0.join(".codex/skill-router/bin/qwen").exists());
}

#[cfg(feature = "bundled")]
#[test]
fn starter_does_not_replace_user_content() {
    let name = ".codex/skills/router-meeting-notes/SKILL.md";
    for existing in [true, false] {
        let home = Host::new();
        let run = |mode| home.agent("codex", mode, json!({}));
        if existing {
            home.write(name, "personal");
        }
        run("--install");
        if !existing {
            home.write(name, "personal");
        }
        run("--install");
        run("--uninstall");
        assert_eq!(fs::read_to_string(home.0.join(name)).unwrap(), "personal");
    }
}

#[cfg(feature = "qwen")]
#[test]
fn qwen_install_fails_closed_and_preserves_local_files() {
    let home = Host::new();
    let engine = ".codex/skill-router/bin/qwen/qwen.gguf";
    home.write(engine, "owned");
    home.check_fail("--install");
    assert_eq!(fs::read_to_string(home.0.join(engine)).unwrap(), "owned");
    assert!(!home.0.join(".codex/skills/router-meeting-notes").exists());
    let empty = Host::new();
    let path = empty
        .0
        .join(format!("standalone{}", env::consts::EXE_SUFFIX));
    fs::copy(env!("CARGO_BIN_EXE_skill-router"), &path).unwrap();
    empty.process(&path, "--install", json!({}), false);
    assert!(!empty.0.join(".codex/hooks.json").exists());
}
