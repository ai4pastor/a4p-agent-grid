use grid_tools::checked;
#[cfg(unix)]
use grid_tools::terminal::Terminal;
use serde_json::{Value, json};
#[cfg(unix)]
use std::time::Duration;
use std::{fs, path::PathBuf, process::Command};
#[cfg(unix)]
const WAIT: Duration = Duration::from_secs(8);
fn app() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_xtask"))
        .parent()
        .unwrap()
        .join(format!("herdr-agent-grid{}", std::env::consts::EXE_SUFFIX))
}
struct Fixture {
    dir: tempfile::TempDir,
}
impl Fixture {
    fn new() -> Self {
        let mut dir = tempfile::Builder::new();
        dir.prefix("grid-test-");
        // Short Unix paths keep socket and PTY names within platform limits.
        #[cfg(unix)]
        let dir = dir.tempdir_in("/tmp").unwrap();
        #[cfg(not(unix))]
        let dir = dir.tempdir().unwrap();
        fs::write(dir.path().join("snapshot.json"),json!({"agents":[{"pane_id":"w1:p1","agent":"claude","name":"first","agent_status":"working"},{"pane_id":"w1:p2","agent":"codex","name":"second","agent_status":"blocked"}]}).to_string()).unwrap();
        Self { dir }
    }
    fn command(&self) -> Command {
        let mut c = Command::new(app());
        c.env("HERDR_ENV", "1")
            .env("HERDR_SOCKET_PATH", "")
            .env("HERDR_BIN_PATH", env!("CARGO_BIN_EXE_xtask"))
            .env("GRID_FIXTURE_ROOT", self.dir.path())
            .env("HERDR_AGENT_GRID_TRACE", "1")
            .env("HERDR_AGENT_GRID_ICONS", "unicode")
            .env("CLAUDE_CONFIG_DIR", self.dir.path().join("claude"))
            .env("HERDR_AGENT_GRID_CLAUDE_DIRS", "")
            // A4P 핀: 시험은 늘 임시 폴더의 핀 파일만 — 진짜 상태 폴더는 건드리지 않는다
            .env("A4P_GRID_PINS_FILE", self.pins_path())
            .env_remove("HERDR_PLUGIN_STATE_DIR")
            .env_remove("HERDR_PLUGIN_CONTEXT_JSON")
            .env_remove("A4P_GRID_NAME_PANE")
            .env_remove("A4P_GRID_MESSAGE");
        c
    }
    fn pins_path(&self) -> PathBuf {
        self.dir.path().join("state/pins.json")
    }
    /// 핀 파일의 (칸, 이름) 목록 — 파일이 없거나 깨졌으면 빈 목록
    fn pins(&self) -> Vec<(String, String)> {
        fs::read(self.pins_path())
            .ok()
            .and_then(|d| serde_json::from_slice::<Value>(&d).ok())
            .and_then(|v| v["pins"].as_array().cloned())
            .unwrap_or_default()
            .iter()
            .map(|p| {
                (
                    p["pane_id"].as_str().unwrap_or("").to_owned(),
                    p["name"].as_str().unwrap_or("").to_owned(),
                )
            })
            .collect()
    }
    fn write_pins(&self, pins: Value) {
        fs::create_dir_all(self.pins_path().parent().unwrap()).unwrap();
        fs::write(
            self.pins_path(),
            json!({"version":1,"pins":pins}).to_string(),
        )
        .unwrap();
    }
    #[cfg(unix)]
    fn start_with(&self, args: &[&str]) -> Terminal {
        Terminal::spawn(self.command().args(args), 140, 38).unwrap()
    }
    #[cfg(unix)]
    fn start(&self) -> Terminal {
        Terminal::spawn(&mut self.command(), 140, 38).unwrap()
    }
    fn calls(&self) -> Vec<Value> {
        fs::read_to_string(self.dir.path().join("calls.jsonl"))
            .unwrap_or_default()
            .lines()
            .map(|s| serde_json::from_str(s).unwrap())
            .collect()
    }
    #[cfg(unix)]
    fn children(&self, count: usize) {
        let id = "11111111-1111-1111-1111-111111111111";
        let store = self.dir.path().join("claude/projects/synthetic");
        let children = store.join(id).join("subagents");
        fs::create_dir_all(&children).unwrap();
        fs::write(
            store.join(format!("{id}.jsonl")),
            "{\"type\":\"cost-state\",\"totalCostUSD\":1.23}\n",
        )
        .unwrap();
        for i in 0..count {
            let name = if i == 0 {
                "API tests".into()
            } else if i == 1 {
                "Cost review".into()
            } else if i == 19 {
                "ZZZZ last child".into()
            } else {
                format!("Done{i:02}")
            };
            fs::write(
                children.join(format!("agent-{i}.meta.json")),
                json!({"description":name}).to_string(),
            )
            .unwrap();
            let mut record = json!({"type":"assistant","isSidechain":true,"timestamp":"2026-10-04T10:00:00Z","effort":if i==1{"medium"}else{"high"},"message":{"id":format!("child{i}"),"model":"claude-sonnet-4-6","content":[],"usage":{"input_tokens":1000,"output_tokens":1000}}});
            if i >= 3 {
                record["message"]["stop_reason"] = json!("end_turn")
            };
            fs::write(
                children.join(format!("agent-{i}.jsonl")),
                format!("{record}\n"),
            )
            .unwrap();
        }
        let path = self.dir.path().join("snapshot.json");
        let mut snapshot: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        snapshot["agents"][0]["agent_session"] = json!({"kind":"id","value":id});
        fs::write(path, snapshot.to_string()).unwrap();
    }
}
#[cfg(unix)]
fn finish(t: &mut Terminal) {
    t.wait_for(WAIT, |t| t.child.try_wait().unwrap().is_some())
        .unwrap();
    assert!(t.child.wait().unwrap().success());
    assert!(t.contains("\x1b[?1049l"));
}
#[test]
fn concurrent_mock_calls_keep_complete_log_records() {
    const WORKERS: usize = 32;
    const CALLS: usize = 4;
    let f = Fixture::new();
    let barrier = std::sync::Barrier::new(WORKERS);
    std::thread::scope(|scope| {
        for worker in 0..WORKERS {
            let root = f.dir.path();
            let barrier = &barrier;
            scope.spawn(move || {
                barrier.wait();
                for call in 0..CALLS {
                    checked(
                        Command::new(env!("CARGO_BIN_EXE_xtask"))
                            .env("GRID_FIXTURE_ROOT", root)
                            .args(["agent", "focus", &format!("worker-{worker}-call-{call}")]),
                    )
                    .unwrap();
                }
            });
        }
    });
    let calls = f.calls();
    assert_eq!(calls.len(), WORKERS * CALLS);
    for worker in 0..WORKERS {
        for call in 0..CALLS {
            assert!(calls.contains(&json!([
                "agent",
                "focus",
                format!("worker-{worker}-call-{call}")
            ])));
        }
    }
}
#[cfg(unix)]
#[test]
fn keyboard_focus_and_clean_terminal_exit() {
    let f = Fixture::new();
    let mut t = f.start();
    t.wait_for(WAIT, |t| t.contains("Bash")).unwrap();
    assert!(!t.contains("CURRENT PROMPT"));
    assert!(t.contains("first") && t.contains("second"));
    t.send(b"\x1b[C\r").unwrap();
    finish(&mut t);
    // A4P 순서: 입력 필요(p2) → 작업 중(p1). →로 둘째 카드 = p1 (Tab은 이제 탭 돌기)
    assert!(f.calls().contains(&json!(["agent", "focus", "w1:p1"])));
}
#[cfg(unix)]
#[test]
fn mouse_focus_and_escape_do_not_send_agent_input() {
    for mouse in [true, false] {
        let f = Fixture::new();
        let mut t = f.start();
        t.wait_for(WAIT, |t| t.contains("Bash")).unwrap();
        t.send(if mouse {
            b"\x1b[<0;4;8M\x1b[<0;4;8m"
        } else {
            b"\x1b"
        })
        .unwrap();
        finish(&mut t);
        let calls = f.calls();
        let focus: Vec<_> = calls.iter().filter(|c| c[0] == "agent").collect();
        assert_eq!(focus.len(), usize::from(mouse));
        if mouse {
            // A4P 순서: 첫 카드는 입력 필요인 p2
            assert_eq!(focus[0], &json!(["agent", "focus", "w1:p2"]));
        }
        assert!(
            calls
                .iter()
                .all(|c| ["api", "pane", "agent"].contains(&c[0].as_str().unwrap()))
        );
    }
}
#[cfg(unix)]
#[test]
fn details_scroll_reaches_every_child() {
    let f = Fixture::new();
    f.children(20);
    let mut t = f.start();
    t.wait_for(WAIT, |t| t.contains("3 working / 20 total"))
        .unwrap();
    assert!(!t.contains("ZZZZ"));
    // A4P 순서에서는 입력 필요(p2)가 첫 카드라, →로 자식이 달린 p1을 고른 뒤 자세히 본다
    t.send(b"\x1b[Cz").unwrap();
    t.wait_for(WAIT, |t| t.contains("PgUp/PgDn scroll"))
        .unwrap();
    assert!(t.contains("Cost review"));
    t.send(b"\x1b[6~").unwrap();
    t.wait_for(WAIT, |t| t.contains("ZZZZ")).unwrap();
    t.resize(80, 24).unwrap();
    t.send(b"\x1b[5~").unwrap();
    t.send(b"qq").unwrap();
    finish(&mut t);
    assert!(!f.calls().iter().any(|c| c[0] == "agent"));
}
#[cfg(unix)]
#[test]
fn fast_preview_and_keyboard_do_not_wait_for_slow_pane() {
    let f = Fixture::new();
    fs::write(f.dir.path().join("slow"), "").unwrap();
    let mut t = f.start();
    t.wait_for(WAIT, |t| t.contains("Bash")).unwrap();
    assert!(!f.dir.path().join("slow-finished").exists());
    t.send(b"q").unwrap();
    finish(&mut t);
    assert!(!f.dir.path().join("slow-finished").exists());
}
#[cfg(unix)]
#[test]
fn startup_failure_remains_visible_until_dismissed() {
    let f = Fixture::new();
    let mut t = Terminal::spawn(f.command().env("HERDR_ENV", "0"), 140, 38).unwrap();
    t.wait_for(WAIT, |t| t.contains("Press Enter to close"))
        .unwrap();
    assert!(t.child.try_wait().unwrap().is_none());
    assert!(t.contains("run from a Herdr pane"));
    t.send(b"\n").unwrap();
    t.wait_for(WAIT, |t| t.child.try_wait().unwrap().is_some())
        .unwrap();
    assert_eq!(t.child.wait().unwrap().code(), Some(2));
}
#[test]
fn installer_links_backs_up_reloads_and_preserves_symlinks() {
    let f = Fixture::new();
    let actual = f.dir.path().join("actual.toml");
    let before = "[keys]\nnext_tab=\"ctrl+tab\"\n";
    fs::write(&actual, before).unwrap();
    #[cfg(unix)]
    let link = {
        let link = f.dir.path().join("config.toml");
        std::os::unix::fs::symlink(&actual, &link).unwrap();
        link
    };
    // Windows symlinks need Developer Mode or elevation; install into the file directly.
    #[cfg(not(unix))]
    let link = actual.clone();
    let install = || {
        checked(
            f.command()
                .args(["install", "--config"])
                .arg(&link)
                .arg("--open"),
        )
        .unwrap()
    };
    install();
    let after = fs::read_to_string(&actual).unwrap();
    install();
    #[cfg(unix)]
    assert!(fs::symlink_metadata(&link).unwrap().is_symlink());
    assert_eq!(fs::read_to_string(actual).unwrap(), after);
    let backups: Vec<_> = fs::read_dir(f.dir.path())
        .unwrap()
        .flatten()
        .filter(|e| e.file_name().to_string_lossy().contains("bak-grid"))
        .collect();
    assert_eq!(backups.len(), 1);
    assert_eq!(fs::read_to_string(backups[0].path()).unwrap(), before);
    let calls = f.calls();
    let linked = calls
        .iter()
        .find(|c| c[0] == "plugin" && c[1] == "link")
        .unwrap();
    // Herdr receives a plain path, never a Windows verbatim (\\?\) path.
    let root = PathBuf::from(linked[2].as_str().unwrap());
    assert!(root.join("herdr-plugin.toml").is_file());
    assert!(!linked[2].as_str().unwrap().starts_with(r"\\?\"));
    assert!(calls.contains(&json!(["server", "reload-config"])));
    assert!(calls.contains(&json!([
        "plugin",
        "action",
        "invoke",
        "a4p-agent-grid.open"
    ])));
}
#[test]
fn cli_json_render_dimensions_and_errors() {
    let f = Fixture::new();
    let out = checked(f.command().args(["--demo", "--list"])).unwrap();
    let agents: Vec<Value> = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(agents.len(), 6);
    let out = checked(
        f.command()
            .args(["--demo", "--render", "--width", "80", "--height", "24"]),
    )
    .unwrap();
    assert_eq!(String::from_utf8(out.stdout).unwrap().lines().count(), 24);
    for args in [["--demo", "--width", "0"], ["--demo", "--icons", "bad"]] {
        assert!(!f.command().args(args).output().unwrap().status.success());
    }
}

#[cfg(unix)]
#[test]
fn completed_filter_button_keeps_dashboard_open() {
    let f = Fixture::new();
    let mut t = f.start();
    t.wait_for(WAIT, |t| t.contains("Hide completed/stale"))
        .unwrap();
    t.output.clear();
    t.send(b"\x1b[<0;3;5M\x1b[<0;3;5m").unwrap();
    t.wait_for(WAIT, |t| t.contains("Show")).unwrap();
    assert!(t.child.try_wait().unwrap().is_none());
    t.output.clear();
    t.send(b"d").unwrap();
    t.wait_for(WAIT, |t| t.contains("Hide")).unwrap();
    t.send(b"q").unwrap();
    finish(&mut t);
    assert!(!f.calls().iter().any(|c| c[0] == "agent"));
}

#[test]
fn cli_transport_lists_agents_and_reports_doctor() {
    let f = Fixture::new();
    let mut list = f.command();
    list.arg("--list");
    // Windows exposes a named pipe that the grid leaves to the Herdr CLI.
    if cfg!(windows) {
        list.env("HERDR_SOCKET_PATH", r"\\.\pipe\herdr-grid-missing");
    }
    let agents: Vec<Value> = serde_json::from_slice(&checked(&mut list).unwrap().stdout).unwrap();
    assert_eq!(agents.len(), 2);
    let doctor: Value =
        serde_json::from_slice(&checked(f.command().arg("--doctor")).unwrap().stdout).unwrap();
    assert_eq!(doctor["agents"], 2);
    assert_eq!(doctor["transport"], "cli");
    assert_eq!(
        f.calls().iter().filter(|c| c[0] == "api").count(),
        2,
        "{:?}",
        f.calls()
    );
}

#[test]
fn open_action_asks_herdr_for_the_grid_popup() {
    let f = Fixture::new();
    checked(f.command().arg("open")).unwrap();
    assert_eq!(
        f.calls(),
        [json!([
            "plugin",
            "pane",
            "open",
            "--plugin",
            "a4p-agent-grid",
            "--entrypoint",
            "grid",
            "--focus"
        ])]
    );
    assert!(
        !f.command()
            .args(["open", "extra"])
            .status()
            .unwrap()
            .success()
    );
}

// ---------- A4P 핀 ----------

#[cfg(unix)]
fn last_trace(t: &Terminal) -> Value {
    t.traces().pop().unwrap_or(Value::Null)
}
fn pin_token(pane: &str, value: &str) -> Value {
    json!([
        "pane",
        "report-metadata",
        pane,
        "--source",
        "user:a4p-pin",
        "--token",
        format!("pin={value}")
    ])
}
fn pin_clear(pane: &str) -> Value {
    json!([
        "pane",
        "report-metadata",
        pane,
        "--source",
        "user:a4p-pin",
        "--clear-token",
        "pin"
    ])
}
fn pin_popup(env: Option<String>) -> Value {
    let mut call = json!([
        "plugin",
        "pane",
        "open",
        "--plugin",
        "a4p-agent-grid",
        "--entrypoint",
        "pins",
        "--focus"
    ]);
    if let Some(env) = env {
        call.as_array_mut()
            .unwrap()
            .extend([json!("--env"), json!(env)]);
    }
    call
}

#[cfg(unix)]
#[test]
fn pin_tab_keeps_pin_order_and_digits_jump_to_that_session() {
    let f = Fixture::new();
    // 상태 순서로는 입력 필요인 p2가 먼저지만, 핀 순서는 p1 → p2
    f.write_pins(json!([{"pane_id":"w1:p1","name":"첫째"},{"pane_id":"w1:p2","name":"둘째"}]));
    let mut t = f.start();
    t.wait_for(WAIT, |t| t.contains("Bash")).unwrap();
    assert_eq!(last_trace(&t)["selected"], "w1:p2");
    // 탭 줄의 「0 📌 핀」을 누른다 (고른 카드는 핀 탭에도 있으니 그대로)
    t.send(b"\x1b[<0;4;2M\x1b[<0;4;2m").unwrap();
    t.wait_for(WAIT, |t| last_trace(t)["tab"] == "pin").unwrap();
    // Home = 첫 카드 = 핀 순서의 첫째(p1)
    t.send(b"\x1b[H").unwrap();
    t.wait_for(WAIT, |t| last_trace(t)["selected"] == "w1:p1")
        .unwrap();
    // 숫자 2 = 핀 둘째(p2)로 바로 간다 (상황판은 닫힌다)
    t.send(b"2").unwrap();
    finish(&mut t);
    let focus: Vec<_> = f.calls().into_iter().filter(|c| c[0] == "agent").collect();
    assert_eq!(focus, [json!(["agent", "focus", "w1:p2"])]);
}

#[cfg(unix)]
#[test]
fn p_toggles_the_pin_and_the_sidebar_token() {
    let f = Fixture::new();
    let mut t = f.start();
    t.wait_for(WAIT, |t| t.contains("Bash")).unwrap();
    t.send(b"p").unwrap();
    t.wait_for(WAIT, |_| {
        f.pins() == [("w1:p2".to_string(), String::new())]
            && f.calls().contains(&pin_token("w1:p2", "📌"))
    })
    .unwrap();
    t.send(b"p").unwrap();
    t.wait_for(WAIT, |_| {
        f.pins().is_empty() && f.calls().contains(&pin_clear("w1:p2"))
    })
    .unwrap();
    t.send(b"q").unwrap();
    finish(&mut t);
    assert!(!f.calls().iter().any(|c| c[0] == "agent"));
}

#[cfg(unix)]
#[test]
fn n_saves_a_hangul_name_with_enter() {
    let f = Fixture::new();
    let mut t = f.start();
    t.wait_for(WAIT, |t| t.contains("Bash")).unwrap();
    t.send(b"n").unwrap();
    t.wait_for(WAIT, |t| last_trace(t)["naming"] == "w1:p2")
        .unwrap();
    // 핀이 먼저 붙고, 이름은 Enter에 저장된다
    t.wait_for(WAIT, |_| f.pins() == [("w1:p2".to_string(), String::new())])
        .unwrap();
    t.send("홈페이지 갈래x\x7f\r".as_bytes()).unwrap();
    t.wait_for(WAIT, |_| {
        f.pins() == [("w1:p2".to_string(), "홈페이지 갈래".to_string())]
            && f.calls().contains(&pin_token("w1:p2", "📌 홈페이지 갈래"))
    })
    .unwrap();
    // Esc는 이름 쓰기만 그만둔다
    t.send(b"n\x1b").unwrap();
    t.wait_for(WAIT, |t| last_trace(t)["naming"] == "").unwrap();
    t.send(b"q").unwrap();
    finish(&mut t);
    assert_eq!(
        f.pins(),
        [("w1:p2".to_string(), "홈페이지 갈래".to_string())]
    );
    assert!(!f.calls().iter().any(|c| c[0] == "agent"));
}

#[cfg(unix)]
#[test]
fn shift_arrows_reorder_pins_on_the_pin_tab() {
    let f = Fixture::new();
    f.write_pins(json!([{"pane_id":"w1:p1","name":"첫째"},{"pane_id":"w1:p2","name":"둘째"}]));
    let mut t = f.start_with(&["--tab", "pin"]);
    t.wait_for(WAIT, |t| {
        let trace = last_trace(t);
        trace["tab"] == "pin" && trace["selected"] == "w1:p1" && trace["pins"] == 2
    })
    .unwrap();
    // ⇧↓ = 뒤로
    t.send(b"\x1b[1;2B").unwrap();
    t.wait_for(WAIT, |_| {
        f.pins().iter().map(|p| p.0.as_str()).collect::<Vec<_>>() == ["w1:p2", "w1:p1"]
    })
    .unwrap();
    // ⇧← = 앞으로
    t.send(b"\x1b[1;2D").unwrap();
    t.wait_for(WAIT, |_| {
        f.pins().iter().map(|p| p.0.as_str()).collect::<Vec<_>>() == ["w1:p1", "w1:p2"]
    })
    .unwrap();
    t.send(b"q").unwrap();
    finish(&mut t);
    // 순서만 바꿨으니 사이드바 표시는 다시 쓰지 않는다
    assert!(!f.calls().iter().any(|c| c[1] == "report-metadata"));
}

#[cfg(unix)]
#[test]
fn pin_current_popup_starts_naming_that_pane() {
    let f = Fixture::new();
    f.write_pins(json!([{"pane_id":"w1:p1"},{"pane_id":"w1:p2"}]));
    let mut t = Terminal::spawn(
        f.command()
            .args(["--tab", "pin"])
            .env("A4P_GRID_NAME_PANE", "w1:p2"),
        140,
        38,
    )
    .unwrap();
    t.wait_for(WAIT, |t| {
        let trace = last_trace(t);
        trace["naming"] == "w1:p2" && trace["selected"] == "w1:p2"
    })
    .unwrap();
    t.send("강의\r".as_bytes()).unwrap();
    t.wait_for(WAIT, |_| {
        f.pins()
            == [
                ("w1:p1".to_string(), String::new()),
                ("w1:p2".to_string(), "강의".to_string()),
            ]
    })
    .unwrap();
    t.send(b"q").unwrap();
    finish(&mut t);
}

#[test]
fn open_pins_and_pin_current_ask_herdr_for_the_pin_popup() {
    let f = Fixture::new();
    checked(f.command().arg("open-pins")).unwrap();
    assert_eq!(f.calls(), [pin_popup(None)]);
    for cmd in ["open-pins", "pin-current", "pins-sync"] {
        assert!(!f.command().args([cmd, "extra"]).status().unwrap().success());
    }
    // 단축키를 누른 순간의 칸(호출 맥락)을 핀하고, 이름 쓰기로 연다
    let f = Fixture::new();
    checked(f.command().arg("pin-current").env(
        "HERDR_PLUGIN_CONTEXT_JSON",
        r#"{"focused_pane_id":"w1:p2"}"#,
    ))
    .unwrap();
    assert_eq!(f.pins(), [("w1:p2".to_string(), String::new())]);
    let calls = f.calls();
    assert_eq!(calls[0], json!(["api", "snapshot"]));
    assert!(calls.contains(&pin_token("w1:p2", "📌")));
    assert_eq!(
        calls.last().unwrap(),
        &pin_popup(Some("A4P_GRID_NAME_PANE=w1:p2".into()))
    );
    // 이미 핀한 칸이면 다시 붙이지 않고 이름 쓰기만
    checked(f.command().arg("pin-current").env(
        "HERDR_PLUGIN_CONTEXT_JSON",
        r#"{"focused_pane_id":"w1:p2"}"#,
    ))
    .unwrap();
    assert_eq!(f.pins().len(), 1);
    assert_eq!(
        f.calls()
            .iter()
            .filter(|c| c[1] == "report-metadata")
            .count(),
        1
    );
    // 맥락이 없으면 스냅숏의 focused_pane_id
    let f = Fixture::new();
    let path = f.dir.path().join("snapshot.json");
    let mut snapshot: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    snapshot["focused_pane_id"] = json!("w1:p1");
    fs::write(&path, snapshot.to_string()).unwrap();
    checked(f.command().arg("pin-current")).unwrap();
    assert_eq!(f.pins(), [("w1:p1".to_string(), String::new())]);
    // 에이전트 칸이 아니면 핀하지 않고 알림과 함께 핀 탭을 연다
    let f = Fixture::new();
    checked(f.command().arg("pin-current").env(
        "HERDR_PLUGIN_CONTEXT_JSON",
        r#"{"focused_pane_id":"w1:p9"}"#,
    ))
    .unwrap();
    assert!(f.pins().is_empty());
    let calls = f.calls();
    assert!(!calls.iter().any(|c| c[1] == "report-metadata"));
    let open = calls.last().unwrap().as_array().unwrap();
    assert_eq!(open[..8], pin_popup(None).as_array().unwrap()[..]);
    assert_eq!(open[8], "--env");
    assert!(open[9].as_str().unwrap().starts_with("A4P_GRID_MESSAGE="));
}

#[test]
fn pins_sync_rewrites_tokens_and_follows_a_moved_session() {
    let f = Fixture::new();
    let path = f.dir.path().join("snapshot.json");
    let mut snapshot: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    snapshot["agents"][0]["agent_session"] = json!({"kind":"id","value":"session-1"});
    fs::write(&path, snapshot.to_string()).unwrap();
    // 「옮김」은 사라진 칸 w9:p9에 있었지만 같은 세션이 지금 w1:p1에 있다
    f.write_pins(json!([
        {"pane_id":"w9:p9","name":"옮김","session_ref":"session-1"},
        {"pane_id":"w1:p2","name":""},
        {"pane_id":"w8:p8","name":"없는 칸"}
    ]));
    let out = checked(f.command().arg("pins-sync")).unwrap();
    let summary: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(summary["retargeted"], 1);
    assert_eq!(summary["applied"], 2);
    // 스냅숏 한 번으로는 빼지 않는다
    assert_eq!(
        f.pins(),
        [
            ("w1:p1".to_string(), "옮김".to_string()),
            ("w1:p2".to_string(), String::new()),
            ("w8:p8".to_string(), "없는 칸".to_string())
        ]
    );
    let calls = f.calls();
    assert!(calls.contains(&pin_token("w1:p1", "📌 옮김")));
    assert!(calls.contains(&pin_token("w1:p2", "📌")));
    assert!(!calls.iter().any(|c| c[2] == "w8:p8" || c[2] == "w9:p9"));
}

#[test]
fn pin_tab_render_and_tab_argument() {
    let f = Fixture::new();
    f.write_pins(json!([{"pane_id":"w5:p1","name":"홈페이지 갈래"},{"pane_id":"w3:p1"}]));
    let out = checked(f.command().args([
        "--demo", "--render", "--tab", "pin", "--width", "140", "--height", "38",
    ]))
    .unwrap();
    let frame = String::from_utf8(out.stdout).unwrap();
    assert!(frame.contains("0 📌 핀 2"), "{frame}");
    let first = frame.find("01  홈페이지 갈래").unwrap();
    let second = frame.find("02  Add retry handling").unwrap();
    assert!(first < second);
    // 핀 탭에는 핀한 카드만
    assert!(!frame.contains("Polish dashboard layout"));
    assert!(frame.contains("1~9 그 세션으로"));
    assert!(
        !f.command()
            .args(["--demo", "--render", "--tab", "nope"])
            .output()
            .unwrap()
            .status
            .success()
    );
    let empty = Fixture::new();
    let out = checked(empty.command().args([
        "--demo", "--render", "--tab", "pin", "--width", "140", "--height", "38",
    ]))
    .unwrap();
    assert!(
        String::from_utf8(out.stdout)
            .unwrap()
            .contains("핀한 세션이 없습니다")
    );
}
