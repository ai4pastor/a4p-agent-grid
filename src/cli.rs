use crate::{
    VERSION, app,
    client::{Client, Result},
    model::{State, agents_from, demo_state, now, panes_from},
    pins::{PinStore, focused_pane, path_for},
    sessions::Telemetry,
    view::View,
};
use std::{collections::HashSet, env, io::IsTerminal};
/// A4P: pin-current가 상황판 창에 넘기는 값 (herdr plugin pane open --env)
const NAME_PANE_ENV: &str = "A4P_GRID_NAME_PANE";
const MESSAGE_ENV: &str = "A4P_GRID_MESSAGE";
pub fn main(args: Vec<String>) -> Result<()> {
    if args.iter().any(|a| a == "--version") {
        println!("herdr-agent-grid {VERSION}");
        return Ok(());
    }
    if args.iter().any(|a| matches!(a.as_str(), "--help" | "-h")) {
        println!(
            "Herdr Agent Grid {VERSION}\n\nUsage: herdr-agent-grid [OPTIONS]\n       herdr-agent-grid install [--config PATH] [--open]\n       herdr-agent-grid open\n       herdr-agent-grid open-pins     핀 탭으로 열기\n       herdr-agent-grid pin-current   지금 칸을 핀하고 이름 쓰기\n       herdr-agent-grid pins-sync     핀의 사이드바 📌 표시 다시 쓰기\n\n  --tab TAB          First tab: pin, all, red, yellow, green, blue\n  --demo             Six synthetic agents\n  --render           Plain-text frame\n  --subagents        Subagent cards (with --render)\n  --list             Agents as JSON\n  --doctor           Check the Herdr connection\n  --icons MODE       auto, font, unicode, ascii\n  --no-motion        Still phase indicators\n  --width N          Render width (1–1000, default 160)\n  --height N         Render height (1–300, default 44)\n  --version          Print version\n\nKeys: arrows/hjkl, 0 pins, 1-5 color tabs, Tab next tab, p pin, n pin name, Shift+arrows reorder pins, / filter, z details, s subagents, a this/all agents, PgUp/PgDn children, Enter focus, r refresh, q close"
        );
        return Ok(());
    }
    if args.first().is_some_and(|a| a == "install") {
        return crate::install::run(&args[1..]);
    }
    if args.first().is_some_and(|a| a == "open") {
        return open(&args[1..]);
    }
    // A4P 핀 명령
    if let Some(cmd @ ("open-pins" | "pin-current" | "pins-sync")) =
        args.first().map(String::as_str)
    {
        if let Some(a) = args.get(1) {
            return Err(format!("Unknown {cmd} argument: {a}"));
        }
        return match cmd {
            "open-pins" => open_entry("pins", &[]),
            "pin-current" => pin_current(),
            _ => pins_sync(),
        };
    }
    let (mut demo, mut render, mut list, mut doctor, mut motion) = (
        false,
        false,
        false,
        false,
        env::var("HERDR_AGENT_GRID_MOTION")
            .or_else(|_| env::var("HERDR_GRID_MOTION"))
            .unwrap_or_default()
            != "off",
    );
    let (mut width, mut height) = (160usize, 44usize);
    let mut subagents = false;
    let mut tab = "";
    let mut icons = env::var("HERDR_AGENT_GRID_ICONS")
        .or_else(|_| env::var("HERDR_GRID_ICONS"))
        .unwrap_or("auto".into());
    let mut iter = args.iter();
    while let Some(arg) = iter.next() {
        match arg.as_str() {
            "--demo" => demo = true,
            "--render" => render = true,
            "--subagents" => subagents = true,
            "--list" => list = true,
            "--doctor" => doctor = true,
            "--no-motion" => motion = false,
            "--width" | "--height" => {
                let n = iter
                    .next()
                    .ok_or(format!("Missing value for {arg}"))?
                    .parse::<usize>()
                    .map_err(|_| format!("Invalid {arg}"))?;
                if arg == "--width" {
                    width = n;
                } else {
                    height = n;
                }
            }
            "--icons" => icons = iter.next().ok_or("Missing icon mode")?.clone(),
            "--tab" => {
                let name = iter.next().ok_or("Missing tab")?;
                tab = crate::view::tab_named(name)
                    .ok_or("Tab must be pin, all, red, yellow, green or blue")?;
            }
            _ => return Err(format!("Unknown argument: {arg}")),
        }
    }
    if !(1..=1000).contains(&width) || !(1..=300).contains(&height) {
        return Err("Frame dimensions must be between 1×1 and 1000×300".into());
    }
    if !matches!(icons.as_str(), "auto" | "font" | "unicode" | "ascii") {
        return Err("Icon mode must be auto, font, unicode or ascii".into());
    }
    if !demo && env::var("HERDR_ENV").unwrap_or_default() != "1" {
        return Err("run from a Herdr pane (or use --demo)".into());
    }
    let client = if demo { None } else { Some(Client::default()) };
    let mut state = if demo {
        demo_state()
    } else if render || list || doctor {
        State {
            agents: agents_from(&client.as_ref().unwrap().snapshot()?),
            updated: now(),
            ..State::default()
        }
    } else {
        State::default()
    };
    if doctor {
        println!("{}",serde_json::to_string_pretty(&serde_json::json!({"plugin":VERSION,"herdr":if demo{"demo"}else{"connected"},"agents":state.agents.len(),"socket":client.as_ref().and_then(|c|c.socket_path.as_ref()),"transport":client.as_ref().map(|c|if c.socket_path.is_some(){"socket"}else{"cli"})})).unwrap());
        return Ok(());
    }
    if list {
        println!("{}", serde_json::to_string_pretty(&state.agents).unwrap());
        return Ok(());
    }
    if render {
        let mut view = View::new(motion);
        view.icons = icons;
        view.tab = tab;
        view.set_pins(&PinStore::open(path_for(demo)));
        view.arrange(&state, width, height);
        if let Some(c) = &client {
            let mut telemetry = Telemetry::default();
            for a in &state.agents {
                state.metrics.insert(a.pane_id.clone(), telemetry.read(a));
            }
            for (id, lines) in app::targets(&view, &state) {
                if state
                    .metrics
                    .get(&id)
                    .is_some_and(|m| m.call_source == "transcript")
                {
                    continue;
                }
                match c.read(&id, lines) {
                    Ok(text) => {
                        let text = crate::model::clean(&text);
                        if let Some(m) = state.metrics.get_mut(&id) {
                            m.last_call = crate::telemetry::screen_call(&text);
                            if !m.last_call.is_empty() {
                                m.call_source = "screen".into();
                                m.call_at = Some(now());
                            }
                        }
                        state.previews.insert(id, text);
                    }
                    Err(e) => {
                        state.errors.insert(id, e);
                    }
                }
            }
        }
        if subagents {
            view.enter_subagents(&state);
            state = crate::subagents::state(&state, &view.scope);
        }
        println!(
            "{}",
            app::plain_frame(&view.draw(&state, width, height, now(), 0.0), width, height)
        );
        return Ok(());
    }
    if !std::io::stdin().is_terminal() || !std::io::stdout().is_terminal() {
        return Err("Needs a terminal; use the a4p-agent-grid.open plugin action".into());
    }
    let start = app::Start {
        tab,
        name_pane: env::var(NAME_PANE_ENV).unwrap_or_default(),
        message: env::var(MESSAGE_ENV).unwrap_or_default(),
    };
    app::run(
        client,
        if demo { Some(state) } else { None },
        motion,
        icons,
        start,
    )
}
/// Plugin action: open the grid popup through the running Herdr, without a shell.
fn open(args: &[String]) -> Result<()> {
    if let Some(a) = args.first() {
        return Err(format!("Unknown open argument: {a}"));
    }
    open_entry("grid", &[])
}
/// A4P: 매니페스트의 창(grid·pins)을 herdr 팝업으로 연다. `env`는 그 창에 넘길 값.
fn open_entry(entry: &str, env: &[(&str, String)]) -> Result<()> {
    // A4P: herdr가 넘겨주는 자기 플러그인 이름을 쓴다 (원본 herdr-agent-grid와 같이 깔려도 안 겹치게)
    let plugin = std::env::var("HERDR_PLUGIN_ID").unwrap_or_else(|_| "a4p-agent-grid".into());
    let pairs: Vec<String> = env.iter().map(|(k, v)| format!("{k}={v}")).collect();
    let mut args = vec![
        "plugin",
        "pane",
        "open",
        "--plugin",
        plugin.as_str(),
        "--entrypoint",
        entry,
        "--focus",
    ];
    for pair in &pairs {
        args.extend(["--env", pair.as_str()]);
    }
    let status = std::process::Command::new(crate::client::herdr_bin())
        .args(&args)
        .status()
        .map_err(|e| format!("Cannot run Herdr: {e}"))?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("Herdr could not open the grid ({status})"))
    }
}
/// A4P 핀 (⌥⇧P): 지금 보던 칸을 핀하고, 핀 탭을 열어 바로 이름을 쓰게 한다.
/// 지금 칸은 herdr가 단축키를 누른 순간에 넘겨준 맥락(`focused_pane_id`)에서 읽는다 —
/// 팝업이 뜨면 초점이 팝업으로 옮겨 가므로. 맥락이 없으면 스냅숏의 `focused_pane_id`.
fn pin_current() -> Result<()> {
    let client = Client::default();
    let snapshot = client.snapshot()?;
    let pane = focused_pane(
        env::var("HERDR_PLUGIN_CONTEXT_JSON").ok().as_deref(),
        &snapshot,
    );
    let agents = agents_from(&snapshot);
    let Some(agent) = agents.iter().find(|a| a.pane_id == pane) else {
        return open_entry(
            "pins",
            &[(
                MESSAGE_ENV,
                "지금 칸은 에이전트 칸이 아니어서 핀하지 못했습니다 — 에이전트 칸에서 다시 눌러 주세요"
                    .into(),
            )],
        );
    };
    let mut store = PinStore::open(path_for(false));
    if store.pin(agent) {
        store.save()?;
        let token = store.get(&pane).map(|p| p.token());
        // 사이드바 표시가 안 써져도 핀은 이미 저장됐다 — 창은 연다
        if let Err(e) = client.report_pin(&pane, token.as_deref()) {
            eprintln!("herdr-agent-grid: 사이드바 📌 표시를 못 썼습니다: {e}");
        }
    }
    open_entry("pins", &[(NAME_PANE_ENV, pane)])
}
/// A4P 핀: herdr를 다시 켠 뒤 등 — 모든 핀의 사이드바 📌 표시를 다시 쓴다.
/// 칸 번호가 바뀌었으면 같은 세션을 찾아 옮긴다. 이 명령은 핀을 빼지 않는다(스냅숏 한 번으로는 모른다).
fn pins_sync() -> Result<()> {
    let client = Client::default();
    let snapshot = client.snapshot()?;
    let agents = agents_from(&snapshot);
    let mut panes: HashSet<String> = panes_from(&snapshot).into_iter().collect();
    let mut store = PinStore::open(path_for(false));
    let result = store.reconcile(&agents, &panes, false);
    if result.changed {
        store.save()?;
    }
    panes.extend(agents.iter().map(|a| a.pane_id.clone()));
    let mut errors = vec![];
    let mut cleared = 0;
    for (pane, value) in result.tokens.iter().filter(|(_, v)| v.is_none()) {
        match client.report_pin(pane, value.as_deref()) {
            Ok(()) => cleared += 1,
            Err(e) => errors.push(format!("{pane}: {e}")),
        }
    }
    let mut applied = 0;
    for pin in store.pins.iter().filter(|p| panes.contains(&p.pane_id)) {
        match client.report_pin(&pin.pane_id, Some(&pin.token())) {
            Ok(()) => applied += 1,
            Err(e) => errors.push(format!("{}: {e}", pin.pane_id)),
        }
    }
    println!(
        "{}",
        serde_json::json!({"pins":store.pins.len(),"applied":applied,"cleared":cleared,"retargeted":result.tokens.iter().filter(|(_, v)| v.is_some()).count(),"errors":errors})
    );
    if errors.is_empty() {
        Ok(())
    } else {
        Err(format!(
            "사이드바 📌 표시를 일부 못 썼습니다 ({}개)",
            errors.len()
        ))
    }
}
