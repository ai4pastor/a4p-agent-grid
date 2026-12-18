use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
#[cfg(unix)]
use herdr_agent_grid::client::Client;
use herdr_agent_grid::{
    app::{Action, key},
    install::write_config,
    model::*,
    telemetry::{Cursor, rates},
    view::View,
};
use serde_json::json;
use std::{fs, io::Write};
#[cfg(unix)]
use std::{
    io::{BufRead, BufReader},
    os::unix::{fs::PermissionsExt, net::UnixListener},
    time::Duration,
};

#[test]
fn tiny_terminals_unicode_and_huge_inventories_stay_in_bounds() {
    let mut state = demo_state();
    for a in &mut state.agents {
        a.title = "評審 e\u{301}\x1b]52;c;secret\x07".repeat(20);
    }
    for (w, h) in [
        (1, 1),
        (2, 2),
        (12, 8),
        (20, 20),
        (80, 24),
        (140, 38),
        (240, 64),
    ] {
        for zoom in [false, true] {
            let mut v = View::new(true);
            v.zoom = zoom;
            for c in v.draw(&state, w, h, now(), 1.0) {
                assert!(c.x + width(&c.text) <= w);
                assert!(c.y < h);
                assert!(!c.text.contains('\x1b'));
            }
        }
    }
    assert_eq!(casefold("Straße Σς"), "strasse σσ");
    let a = state.agents[0].clone();
    state.agents = (0..1000)
        .map(|i| Agent {
            pane_id: format!("p{i}"),
            ..a.clone()
        })
        .collect();
    let mut v = View::new(true);
    v.arrange(&state, 80, 24);
    let mut seen = std::collections::HashSet::new();
    loop {
        seen.extend(v.visible.iter().copied());
        if v.page + 1 == v.page_count {
            break;
        }
        v.move_by(&state, v.geometry.capacity as isize, false);
        v.arrange(&state, 80, 24);
    }
    assert_eq!(seen.len(), 1000);
}
#[test]
fn search_zoom_and_escape_preserve_navigation_contract() {
    let s = demo_state();
    let mut v = View::new(false);
    v.arrange(&s, 140, 38);
    let send = |v: &mut View, k| key(v, &s, KeyEvent::new(k, KeyModifiers::NONE));
    send(&mut v, KeyCode::Char('/'));
    send(&mut v, KeyCode::Char('q'));
    assert_eq!(v.query, "q");
    send(&mut v, KeyCode::Esc);
    assert!(!v.searching);
    assert!(v.query.is_empty());
    send(&mut v, KeyCode::Char('z'));
    assert!(v.zoom);
    assert!(matches!(send(&mut v, KeyCode::Esc), Action::Continue));
    assert!(!v.zoom);
    assert!(matches!(send(&mut v, KeyCode::Esc), Action::Quit));
}
#[test]
fn truncated_claude_tail_partial_append_and_inode_replacement() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("log.jsonl");
    let mut data = "{\"type\":\"ignored\"}\n".repeat(130000);
    data.push_str(&json!({"type":"assistant","message":{"id":"last","model":"claude-opus-5-5","usage":{"input_tokens":5,"output_tokens":2}}}).to_string());
    data.push('\n');
    fs::write(&path, data).unwrap();
    let mut c = Cursor::default();
    c.update(&path, rates()).unwrap();
    assert_eq!(c.metrics.tokens, Some(7));
    assert!(c.metrics.tokens_partial);
    assert!(c.metrics.estimate_partial);
    let mut f = fs::OpenOptions::new().append(true).open(&path).unwrap();
    write!(f, "{{\"type\":\"cost-state\",\"totalCostUSD\":2}}").unwrap();
    c.update(&path, rates()).unwrap();
    assert_eq!(c.metrics.cost, None);
    writeln!(f).unwrap();
    c.update(&path, rates()).unwrap();
    assert_eq!(c.metrics.cost, Some(2.0));
    let next = dir.path().join("new");
    fs::write(&next, "{\"type\":\"ignored\"}\n").unwrap();
    fs::rename(next, &path).unwrap();
    c.update(&path, rates()).unwrap();
    assert_eq!(c.metrics.cost, None);
    assert_eq!(c.metrics.tokens, None);
}
#[cfg(unix)]
#[test]
fn socket_focus_is_delivered_once_even_when_reply_is_lost() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("herdr.sock");
    let listener = UnixListener::bind(&path).unwrap();
    let server = std::thread::spawn(move || {
        let (stream, _) = listener.accept().unwrap();
        let mut line = String::new();
        BufReader::new(stream).read_line(&mut line).unwrap();
        let r: serde_json::Value = serde_json::from_str(&line).unwrap();
        assert_eq!(r["method"], "agent.focus");
        assert_eq!(r["params"]["target"], "p1");
    });
    let c = Client {
        socket_path: Some(path),
        bin: "must-never-execute".into(),
        timeout: Duration::from_millis(200),
    };
    assert!(c.focus("p1").unwrap_err().contains("closed"));
    server.join().unwrap();
}
#[cfg(unix)]
#[test]
fn socket_timeout_is_bounded_and_server_errors_surface() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("herdr.sock");
    let listener = UnixListener::bind(&path).unwrap();
    let server = std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        let mut line = String::new();
        BufReader::new(stream.try_clone().unwrap())
            .read_line(&mut line)
            .unwrap();
        writeln!(stream, "{{\"error\":{{\"message\":\"synthetic error\"}}}}").unwrap();
    });
    let c = Client {
        socket_path: Some(path),
        bin: "unused".into(),
        timeout: Duration::from_millis(100),
    };
    assert_eq!(c.snapshot().unwrap_err(), "synthetic error");
    server.join().unwrap();
}
#[test]
fn atomic_config_preserves_permissions_and_rejects_concurrent_edit() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("config.toml");
    fs::write(&path, "a=1\n").unwrap();
    #[cfg(unix)]
    fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).unwrap();
    write_config(&path, "a=1\n", "a=2\n").unwrap();
    assert_eq!(fs::read_to_string(&path).unwrap(), "a=2\n");
    #[cfg(unix)]
    assert_eq!(
        fs::metadata(&path).unwrap().permissions().mode() & 0o777,
        0o600
    );
    assert!(write_config(&path, "a=1\n", "a=3\n").is_err());
    assert_eq!(fs::read_to_string(&path).unwrap(), "a=2\n");
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 2);
}

#[cfg(unix)]
#[test]
fn background_publication_wakes_consumers_and_preserves_snapshots() {
    use herdr_agent_grid::refresh::Refresher;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("herdr.sock");
    let listener = UnixListener::bind(&path).unwrap();
    let server = std::thread::spawn(move || {
        for status in ["working", "done"] {
            let (mut stream, _) = listener.accept().unwrap();
            let mut request = String::new();
            BufReader::new(stream.try_clone().unwrap())
                .read_line(&mut request)
                .unwrap();
            writeln!(stream,"{}",json!({"result":{"snapshot":{"agents":[{"pane_id":"p1","agent":"gemini","agent_status":status}]}}})).unwrap();
        }
    });
    let (tx, rx) = std::sync::mpsc::channel();
    let worker = Refresher::start_with_wakeup(
        Client {
            socket_path: Some(path),
            bin: "unused".into(),
            timeout: Duration::from_secs(1),
        },
        move || {
            let _ = tx.send(());
        },
    );
    rx.recv_timeout(Duration::from_secs(2)).unwrap();
    let first = worker.get();
    assert!(
        !first.agents.is_empty(),
        "initial refresh error: {}",
        first.error
    );
    assert_eq!(first.agents[0].status, "working");
    worker.request(Default::default(), true);
    let deadline = std::time::Instant::now() + Duration::from_secs(3);
    loop {
        assert!(
            std::time::Instant::now() < deadline,
            "{}",
            serde_json::to_string(&*worker.get()).unwrap()
        );
        rx.recv_timeout(Duration::from_secs(2)).unwrap();
        if worker.get().agents[0].status == "done" {
            break;
        }
    }
    assert_eq!(first.agents[0].status, "working");
    drop(worker);
    server.join().unwrap();
}

#[cfg(unix)]
#[test]
fn unresponsive_socket_has_a_total_deadline() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("herdr.sock");
    let listener = UnixListener::bind(&path).unwrap();
    let (tx, rx) = std::sync::mpsc::channel();
    let server = std::thread::spawn(move || {
        let (stream, _) = listener.accept().unwrap();
        let mut request = String::new();
        BufReader::new(stream.try_clone().unwrap())
            .read_line(&mut request)
            .unwrap();
        let _ = rx.recv_timeout(Duration::from_secs(2));
        drop(stream);
    });
    let c = Client {
        socket_path: Some(path),
        bin: "unused".into(),
        timeout: Duration::from_millis(30),
    };
    let start = std::time::Instant::now();
    assert_eq!(c.snapshot().unwrap_err(), "Herdr request timed out");
    assert!(start.elapsed() < Duration::from_secs(1));
    tx.send(()).unwrap();
    server.join().unwrap();
}

#[test]
fn completed_filter_hides_parents_and_child_rows_without_changing_totals() {
    let mut state = State {
        revision: 1,
        ..Default::default()
    };
    for (i, status) in [
        "working", "blocked", "done", "stale", "idle", "unknown", "idle",
    ]
    .into_iter()
    .enumerate()
    {
        let id = format!("p{i}");
        state.agents.push(Agent {
            pane_id: id.clone(),
            name: id.clone(),
            status: status.into(),
            ..Default::default()
        });
        state.metrics.insert(
            id,
            Metrics {
                estimated_cost: Some(1.0),
                ..Default::default()
            },
        );
    }
    state.metrics.get_mut("p6").unwrap().subagents = vec![
        Subagent {
            id: "active".into(),
            name: "active-child".into(),
            status: "working".into(),
            estimated_cost: Some(2.0),
            ..Default::default()
        },
        Subagent {
            id: "done".into(),
            name: "completed-child".into(),
            status: "done".into(),
            estimated_cost: Some(3.0),
            ..Default::default()
        },
    ];
    let mut view = View::new(false);
    let frame = view.draw(&state, 140, 38, 0.0, 0.0);
    let overview = frame
        .iter()
        .find(|c| c.y == 2 && c.text.contains("API cost"))
        .unwrap()
        .text
        .clone();
    let button = view.completed_button.unwrap();
    assert!(view.click_controls(button.x, button.y));
    view.draw(&state, 140, 38, 0.0, 0.0);
    // A4P 순서: 입력 필요(p1) → 작업 중(p0) → 확인함(p6) → 알 수 없음(p5)
    assert_eq!(view.items, vec![1, 0, 6, 5]);
    view.selected = "p6".into();
    view.zoom = true;
    let frame = view.draw(&state, 140, 38, 0.0, 0.0);
    assert_eq!(
        frame
            .iter()
            .find(|c| c.y == 2 && c.text.contains("API cost"))
            .unwrap()
            .text,
        overview
    );
    assert!(frame.iter().any(|c| c.text.contains("active-child")));
    assert!(!frame.iter().any(|c| c.text.contains("completed-child")));
    assert_eq!(view.child_count, 1);
    assert!(frame.iter().any(|c| c.text.contains("Combined ~$6.00")));
    view.query = "p2".into();
    view.arrange(&state, 140, 38);
    assert!(view.items.is_empty());
    key(
        &mut view,
        &state,
        KeyEvent::new(KeyCode::Char('d'), KeyModifiers::NONE),
    );
    view.arrange(&state, 140, 38);
    assert_eq!(view.items, vec![2]);
    assert_eq!(view.selected, "p2");
}

/// A4P 핀: 키 → 탭·이름 쓰기·순서 옮기기, 저장까지 (터미널 없이)
#[test]
fn pin_keys_follow_the_pin_tab_contract() {
    use herdr_agent_grid::{app::pin_action, pins::PinStore, view::PIN_TAB};
    let s = demo_state();
    let mut v = View::new(false);
    let mut pins = PinStore::open(None);
    v.set_pins(&pins);
    v.arrange(&s, 140, 38);
    let press = |v: &mut View, k, m| key(v, &s, KeyEvent::new(k, m));
    let plain = KeyModifiers::NONE;
    // Tab·Shift+Tab은 탭을 돈다: 전체 → 입력 필요, 핀 ← 전체
    assert!(matches!(
        press(&mut v, KeyCode::Tab, plain),
        Action::Continue
    ));
    assert_eq!(v.tab, "red");
    press(&mut v, KeyCode::BackTab, KeyModifiers::SHIFT);
    press(&mut v, KeyCode::BackTab, KeyModifiers::SHIFT);
    assert_eq!(v.tab, PIN_TAB);
    press(&mut v, KeyCode::BackTab, KeyModifiers::SHIFT);
    assert_eq!(v.tab, "blue");
    press(&mut v, KeyCode::Char('0'), plain);
    assert_eq!(v.tab, PIN_TAB);
    // 핀이 없으면 숫자는 안내만
    assert!(matches!(
        press(&mut v, KeyCode::Char('1'), plain),
        Action::Continue
    ));
    assert!(v.message.contains("핀한 세션이 없습니다"));
    // 핀 탭에서 숫자는 탭을 바꾸지 않는다 — Tab으로 전체 탭에 가서 셋을 핀
    press(&mut v, KeyCode::Tab, plain);
    assert_eq!(v.tab, "all");
    v.arrange(&s, 140, 38);
    for pane in ["w2:p1", "w3:p1", "w5:p1"] {
        v.selected = pane.into();
        let action = press(&mut v, KeyCode::Char('p'), plain);
        assert!(matches!(action, Action::TogglePin));
        let tokens = pin_action(&mut v, &mut pins, &s, &action);
        assert_eq!(tokens, [(pane.to_string(), Some("📌".to_string()))]);
    }
    assert!(v.notice.contains("핀했습니다"));
    // 핀 탭: 상태 순서가 아니라 핀 순서
    press(&mut v, KeyCode::Char('0'), plain);
    v.arrange(&s, 140, 38);
    let order: Vec<_> = v
        .items
        .iter()
        .map(|i| s.agents[*i].pane_id.as_str())
        .collect();
    assert_eq!(order, ["w2:p1", "w3:p1", "w5:p1"]);
    // 숫자 2 = 둘째 핀으로 바로 (Enter와 같은 Focus)
    assert!(matches!(
        press(&mut v, KeyCode::Char('2'), plain),
        Action::Focus
    ));
    assert_eq!(v.selected, "w3:p1");
    assert!(matches!(
        press(&mut v, KeyCode::Char('7'), plain),
        Action::Continue
    ));
    assert!(v.message.contains("7번 핀이 없습니다"));
    // ⇧↓ = 뒤로, 그냥 ↓ = 고르기만
    let action = press(&mut v, KeyCode::Down, KeyModifiers::SHIFT);
    assert!(matches!(action, Action::MovePin(1)));
    assert!(pin_action(&mut v, &mut pins, &s, &action).is_empty());
    let ids: Vec<_> = pins.pins.iter().map(|p| p.pane_id.as_str()).collect();
    assert_eq!(ids, ["w2:p1", "w5:p1", "w3:p1"]);
    assert!(matches!(
        press(&mut v, KeyCode::Up, plain),
        Action::Continue
    ));
    // n = 이름 쓰기: 한글·Backspace·Enter
    v.selected = "w5:p1".into();
    assert!(matches!(
        press(&mut v, KeyCode::Char('n'), plain),
        Action::PinForName
    ));
    assert_eq!(v.naming, "w5:p1");
    for c in "설교 준비x".chars() {
        press(&mut v, KeyCode::Char(c), plain);
    }
    press(&mut v, KeyCode::Backspace, plain);
    // 이름 쓰는 동안 숫자·p는 글자다
    assert_eq!(v.name_input, "설교 준비");
    let action = press(&mut v, KeyCode::Enter, plain);
    assert!(matches!(action, Action::Rename));
    let tokens = pin_action(&mut v, &mut pins, &s, &action);
    assert_eq!(
        tokens,
        [("w5:p1".to_string(), Some("📌 설교 준비".to_string()))]
    );
    assert!(v.naming.is_empty());
    assert_eq!(pins.get("w5:p1").unwrap().name, "설교 준비");
    let frame = herdr_agent_grid::app::plain_frame(&v.draw(&s, 140, 38, now(), 0.0), 140, 38);
    assert!(frame.contains("설교 준비"), "{frame}");
    // 핀 안 한 카드에 n = 먼저 핀하고 이름 쓰기, Esc = 이름만 그만
    v.tab = "all";
    v.selected = "w6:p1".into();
    let action = press(&mut v, KeyCode::Char('n'), plain);
    assert_eq!(
        pin_action(&mut v, &mut pins, &s, &action),
        [("w6:p1".to_string(), Some("📌".to_string()))]
    );
    press(&mut v, KeyCode::Esc, plain);
    assert!(v.naming.is_empty());
    assert_eq!(pins.pins.len(), 4);
    // p 다시 = 핀 빼기 → 사이드바 표시 지우기
    let action = press(&mut v, KeyCode::Char('p'), plain);
    assert_eq!(
        pin_action(&mut v, &mut pins, &s, &action),
        [("w6:p1".to_string(), None)]
    );
    // 서브에이전트 카드에서는 핀하지 않는다
    v.subagents = true;
    assert!(matches!(
        press(&mut v, KeyCode::Char('p'), plain),
        Action::Continue
    ));
    assert!(v.message.contains("서브에이전트"));
    // 좁은 화면에서도 핀 탭·긴 한글 이름·이름 쓰기 칸이 화면 밖으로 나가지 않는다
    let mut all = PinStore::open(None);
    for a in &s.agents {
        all.pin(a);
        all.rename(&a.pane_id, &"아주 긴 이름 ".repeat(6));
    }
    for (w, h) in [(1, 1), (2, 2), (12, 8), (20, 20), (80, 24), (140, 38)] {
        let mut v = View::new(true);
        v.set_pins(&all);
        v.tab = PIN_TAB;
        v.start_naming(&s.agents[0].pane_id);
        v.name_input = "가".repeat(40);
        for c in v.draw(&s, w, h, now(), 1.0) {
            assert!(c.x + width(&c.text) <= w, "{w}x{h} {c:?}");
            assert!(c.y < h);
        }
    }
}
