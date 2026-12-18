use crate::{
    client::{Client, Result},
    model::{State, now},
    pins::{NAME_MAX, PinStore, TokenChange, pinnable},
    refresh::Refresher,
    subagents::parent_pane,
    view::{Draw, PIN_TAB, View},
};
use crossterm::{
    cursor::{Hide, Show},
    event::{
        self, DisableMouseCapture, EnableMouseCapture, Event, KeyCode, KeyEvent, KeyEventKind,
        KeyModifiers, MouseButton, MouseEventKind,
    },
    execute,
    terminal::{EnterAlternateScreen, LeaveAlternateScreen, disable_raw_mode, enable_raw_mode},
};
use ratatui::{
    Terminal,
    backend::CrosstermBackend,
    style::{Color, Modifier, Style},
};
use std::{
    collections::HashMap,
    io::{self, Write},
    sync::Arc,
    time::{Duration, Instant},
};
pub fn styles() -> HashMap<String, Style> {
    let light = std::env::var("HERDR_AGENT_GRID_THEME")
        .or_else(|_| std::env::var("HERDR_GRID_THEME"))
        .is_ok_and(|s| s == "light");
    let colors: HashMap<String, String> = serde_json::from_str(if light {
        include_str!("../assets/light.json")
    } else {
        include_str!("../assets/dark.json")
    })
    .unwrap();
    let mut styles = HashMap::new();
    for (name, color) in colors {
        let mut style = Style::default();
        // Let the terminal choose foreground/background for readable native themes.
        if !matches!(name.as_str(), "normal" | "title" | "metric") {
            let rgb = u32::from_str_radix(&color[1..], 16).unwrap();
            style = style.fg(Color::Rgb((rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8));
        }
        if matches!(name.as_str(), "title" | "metric" | "brand" | "selected")
            || name.starts_with("focus:")
            || name.starts_with("harness:")
        {
            style = style.add_modifier(Modifier::BOLD);
        }
        styles.insert(name, style);
    }
    for status in ["working", "done", "blocked", "idle", "unknown"] {
        styles.insert(
            format!("selection:{status}"),
            styles[status].add_modifier(Modifier::REVERSED | Modifier::BOLD),
        );
    }
    // A4P 상태 색 (herdr-attention 분류): 글자·테두리 att:<색>, 색 막대 att:<색>:bar
    let rgb = |hex: u32| Color::Rgb((hex >> 16) as u8, (hex >> 8) as u8, hex as u8);
    for (cat, color, ink) in [
        ("red", 0xff453a, 0xffffff),
        ("yellow", 0xffd60a, 0x1a1600),
        ("green", 0x30d158, 0x0b2914),
        ("blue", 0x64d2ff, 0x06202e),
        ("unknown", 0x8b93a3, 0x111111),
    ] {
        let text = Style::default().fg(rgb(color));
        let text = if matches!(cat, "red" | "yellow") {
            text.add_modifier(Modifier::BOLD)
        } else {
            text
        };
        styles.insert(format!("att:{cat}"), text);
        styles.insert(
            format!("focus:att:{cat}"),
            Style::default().fg(rgb(color)).add_modifier(Modifier::BOLD),
        );
        styles.insert(
            format!("att:{cat}:bar"),
            Style::default()
                .bg(rgb(color))
                .fg(rgb(ink))
                .add_modifier(Modifier::BOLD),
        );
    }
    // A4P 핀 탭: 색 탭들과 겹치지 않는 차분한 장미색
    styles.insert("tab:pin".into(), Style::default().fg(rgb(0xf5a3c7)));
    styles.insert(
        "tab:pin:on".into(),
        Style::default()
            .bg(rgb(0xf5a3c7))
            .fg(rgb(0x2a0c1c))
            .add_modifier(Modifier::BOLD),
    );
    styles.insert("tab:all".into(), Style::default());
    styles.insert(
        "tab:all:on".into(),
        Style::default()
            .bg(rgb(0xe8e2ff))
            .fg(rgb(0x111111))
            .add_modifier(Modifier::BOLD),
    );
    styles
}
pub fn paint(
    terminal: &mut Terminal<CrosstermBackend<io::Stdout>>,
    commands: &[Draw],
    styles: &HashMap<String, Style>,
) -> io::Result<()> {
    terminal.draw(|f| {
        let b = f.buffer_mut();
        for c in commands {
            if c.x < b.area.width as usize && c.y < b.area.height as usize {
                b.set_stringn(
                    c.x as u16,
                    c.y as u16,
                    &c.text,
                    (b.area.width as usize).saturating_sub(c.x),
                    *styles.get(&c.style).unwrap_or(&Style::default()),
                );
            }
        }
    })?;
    Ok(())
}
struct Restore;
impl Drop for Restore {
    fn drop(&mut self) {
        restore();
    }
}
pub fn restore() {
    let _ = disable_raw_mode();
    let _ = execute!(
        io::stdout(),
        DisableMouseCapture,
        Show,
        LeaveAlternateScreen
    );
}
pub fn targets(view: &View, state: &State) -> HashMap<String, usize> {
    // Subagent cards are read through their parent's pane.
    view.visible
        .iter()
        .map(|i| (parent_pane(&state.agents[*i].pane_id).to_owned(), 40))
        .collect()
}
pub enum Action {
    Continue,
    Quit,
    Focus,
    Refresh,
    /// Enter or leave the subagents view.
    Subagents,
    /// Switch the subagents view between one agent and all agents.
    Scope,
    /// A4P 핀: 고른 카드에 핀을 붙이거나 뗀다 (p)
    TogglePin,
    /// A4P 핀: 이름 쓰기를 시작했다 — 핀이 없으면 먼저 붙인다 (n)
    PinForName,
    /// A4P 핀: 쓴 이름을 저장한다 (이름 쓰기 중 Enter)
    Rename,
    /// A4P 핀: 고른 핀을 앞(-1)·뒤(+1)로 옮긴다 (핀 탭에서 ⇧↑↓)
    MovePin(isize),
}
/// A4P: 처음 열 때 정할 것 — 탭, 이름 쓰기를 바로 시작할 칸(pin-current), 알림 한 줄
#[derive(Default)]
pub struct Start {
    pub tab: &'static str,
    pub name_pane: String,
    pub message: String,
}
pub fn key(view: &mut View, state: &State, event: KeyEvent) -> Action {
    let code = event.code;
    if event.modifiers.contains(KeyModifiers::CONTROL) && matches!(code, KeyCode::Char('c' | 'd')) {
        return Action::Quit;
    }
    // A4P 핀 이름 쓰기: 찾기 칸과 같은 방식 (Enter 저장 · Esc 취소 · Backspace)
    if !view.naming.is_empty() {
        match code {
            KeyCode::Esc => {
                view.naming.clear();
                view.name_input.clear();
            }
            KeyCode::Enter => return Action::Rename,
            KeyCode::Backspace => {
                view.name_input.pop();
            }
            KeyCode::Char(c) if !c.is_control() && view.name_input.chars().count() < NAME_MAX => {
                view.name_input.push(c)
            }
            _ => {}
        }
        return Action::Continue;
    }
    if view.searching {
        match code {
            KeyCode::Esc => {
                view.searching = false;
                view.query.clear();
            }
            KeyCode::Enter => view.searching = false,
            KeyCode::Backspace => {
                view.query.pop();
            }
            KeyCode::Char(c) if !c.is_control() && view.query.chars().count() < 200 => {
                view.query.push(c)
            }
            _ => {}
        }
        return Action::Continue;
    }
    // A4P: 알림·오류 한 줄은 다음 키에서 지운다
    view.message.clear();
    view.notice.clear();
    if view.subagents {
        if matches!(code, KeyCode::Char('p' | 'n')) {
            view.message =
                "서브에이전트 카드는 핀할 수 없습니다 — s 로 에이전트 카드로 돌아가세요".into();
            return Action::Continue;
        }
    } else {
        let pin_tab = view.on_pin_tab();
        match code {
            // A4P 탭: 0 핀 · 1 전체 · 2 입력 필요 · 3 확인 안 함 · 4 확인함 · 5 작업 중
            KeyCode::Char('0') => {
                view.tab = PIN_TAB;
                return Action::Continue;
            }
            // 핀 탭에서는 숫자 1~9 = 그 순서의 핀 세션으로 바로 간다
            KeyCode::Char(c @ '1'..='9') if pin_tab => {
                return focus_pin(view, state, (c as u8 - b'1') as usize);
            }
            KeyCode::Char(c @ '1'..='5') => {
                view.tab = crate::view::TABS[(c as u8 - b'1') as usize].0;
                return Action::Continue;
            }
            KeyCode::Tab => {
                view.cycle_tab(1);
                return Action::Continue;
            }
            KeyCode::BackTab => {
                view.cycle_tab(-1);
                return Action::Continue;
            }
            KeyCode::Char('p') if !view.selected.is_empty() => return Action::TogglePin,
            KeyCode::Char('n') if !view.selected.is_empty() => {
                if !pinnable(&view.selected) {
                    view.message = "서브에이전트 카드는 핀할 수 없습니다".into();
                    return Action::Continue;
                }
                let pane = view.selected.clone();
                view.start_naming(&pane);
                return Action::PinForName;
            }
            // 핀 탭의 ⇧↑↓(⇧←→도) = 핀 순서 옮기기
            KeyCode::Up | KeyCode::Left
                if pin_tab && event.modifiers.contains(KeyModifiers::SHIFT) =>
            {
                return Action::MovePin(-1);
            }
            KeyCode::Down | KeyCode::Right
                if pin_tab && event.modifiers.contains(KeyModifiers::SHIFT) =>
            {
                return Action::MovePin(1);
            }
            _ => {}
        }
    }
    let delta = match code {
        KeyCode::Esc | KeyCode::Char('q') => {
            if view.zoom {
                view.zoom = false;
            } else if !view.query.is_empty() {
                view.query.clear();
            } else if view.subagents {
                return Action::Subagents;
            } else {
                return Action::Quit;
            }
            0
        }
        KeyCode::Char('/') => {
            view.searching = true;
            0
        }
        KeyCode::Char('z') => {
            view.zoom = !view.zoom;
            0
        }
        KeyCode::Char('d') => {
            view.toggle_completed();
            0
        }
        KeyCode::Char('r') => return Action::Refresh,
        KeyCode::Char('s') => return Action::Subagents,
        KeyCode::Char('a') if view.subagents => return Action::Scope,
        KeyCode::Enter if !view.selected.is_empty() => return Action::Focus,
        KeyCode::Right | KeyCode::Char('l') | KeyCode::Tab => 1,
        KeyCode::Left | KeyCode::Char('h') | KeyCode::BackTab => -1,
        KeyCode::Down | KeyCode::Char('j') => {
            if view.zoom {
                1
            } else {
                view.geometry.columns as isize
            }
        }
        KeyCode::Up | KeyCode::Char('k') => {
            if view.zoom {
                -1
            } else {
                -(view.geometry.columns as isize)
            }
        }
        KeyCode::PageDown | KeyCode::Char(']') => {
            if view.scroll_children(view.child_capacity as isize) {
                0
            } else {
                view.geometry.capacity as isize
            }
        }
        KeyCode::PageUp | KeyCode::Char('[') => {
            if view.scroll_children(-(view.child_capacity as isize)) {
                0
            } else {
                -(view.geometry.capacity as isize)
            }
        }
        KeyCode::Home => -(view.items.len() as isize),
        KeyCode::End => view.items.len() as isize,
        _ => 0,
    };
    if delta != 0 {
        view.move_by(
            state,
            delta,
            matches!(code, KeyCode::Tab | KeyCode::BackTab),
        );
    }
    Action::Continue
}
/// A4P 핀 탭의 숫자 키: n번째 핀 세션으로 (Enter와 같은 길)
fn focus_pin(view: &mut View, state: &State, n: usize) -> Action {
    let Some(pin) = view.pins.get(n) else {
        view.message = if view.pins.is_empty() {
            "핀한 세션이 없습니다 — 카드를 고르고 p 를 누르세요".into()
        } else {
            format!("{}번 핀이 없습니다 (핀 {}개)", n + 1, view.pins.len())
        };
        return Action::Continue;
    };
    if state.agents.iter().any(|a| a.pane_id == pin.pane_id) {
        view.selected = pin.pane_id.clone();
        Action::Focus
    } else {
        view.message = format!(
            "{}번 핀({})은 지금 열린 세션이 없습니다",
            n + 1,
            pin.label(&pin.title)
        );
        Action::Continue
    }
}
/// A4P 핀 바꾸기(p·n·Enter·⇧↑↓): 파일에 저장하고, herdr 사이드바에 쓸 표시 목록을 돌려준다.
/// `state`는 에이전트 목록(서브에이전트 카드 보기가 아닌 것).
pub fn pin_action(
    view: &mut View,
    pins: &mut PinStore,
    state: &State,
    action: &Action,
) -> Vec<TokenChange> {
    // 다른 창이 그 사이에 파일을 바꿨으면 그것 위에서 고친다
    pins.reload_if_changed();
    let agent = |pane: &str| state.agents.iter().find(|a| a.pane_id == pane);
    let mut tokens = vec![];
    match action {
        Action::TogglePin => {
            let pane = view.selected.clone();
            if !pinnable(&pane) {
                view.message = "서브에이전트 카드는 핀할 수 없습니다".into();
                return tokens;
            }
            if pins.unpin(&pane).is_some() {
                tokens.push((pane, None));
                view.notice = "핀을 뺐습니다".into();
            } else if let Some(a) = agent(&pane) {
                pins.pin(a);
                tokens.push((pane.clone(), pins.get(&pane).map(|p| p.token())));
                view.notice = "📌 핀했습니다 — 0 키 = 핀 탭 · n = 이름 붙이기".into();
            } else {
                return tokens;
            }
        }
        Action::PinForName => {
            let pane = view.naming.clone();
            if pins.position(&pane).is_some() {
                return tokens;
            }
            let Some(a) = agent(&pane) else {
                view.naming.clear();
                view.name_input.clear();
                return tokens;
            };
            pins.pin(a);
            tokens.push((pane.clone(), pins.get(&pane).map(|p| p.token())));
        }
        Action::Rename => {
            let pane = std::mem::take(&mut view.naming);
            let name = std::mem::take(&mut view.name_input);
            if pins.position(&pane).is_none() {
                match agent(&pane) {
                    Some(a) => {
                        pins.pin(a);
                    }
                    None => {
                        view.message = "그 세션이 없어져서 이름을 저장하지 못했습니다".into();
                        return tokens;
                    }
                }
            }
            pins.rename(&pane, &name);
            let pin = pins.get(&pane).cloned().unwrap_or_default();
            view.notice = if pin.name.is_empty() {
                "핀 이름을 지웠습니다".into()
            } else {
                format!("📌 이름을 붙였습니다: {}", pin.name)
            };
            tokens.push((pane, Some(pin.token())));
        }
        Action::MovePin(delta) => {
            if !pins.move_by(&view.selected, *delta) {
                return tokens;
            }
        }
        _ => return tokens,
    }
    if let Err(e) = pins.save() {
        view.message = format!("핀을 저장하지 못했습니다: {e}");
    }
    view.set_pins(pins);
    tokens
}
/// A4P 핀: herdr 사이드바 표시를 쓰거나 지운다. 실패해도 화면은 계속 — 첫 오류만 돌려준다.
pub fn report_pins(client: &Client, tokens: &[TokenChange]) -> std::result::Result<(), String> {
    let mut first = Ok(());
    for (pane, value) in tokens {
        if let Err(e) = client.report_pin(pane, value.as_deref())
            && first.is_ok()
        {
            first = Err(e);
        }
    }
    first
}
pub fn plain_frame(commands: &[Draw], width: usize, height: usize) -> String {
    let mut b = ratatui::buffer::Buffer::empty(ratatui::layout::Rect::new(
        0,
        0,
        width as u16,
        height as u16,
    ));
    for c in commands {
        if c.x < width && c.y < height {
            b.set_stringn(
                c.x as u16,
                c.y as u16,
                &c.text,
                width - c.x,
                Style::default(),
            );
        }
    }
    (0..height)
        .map(|y| {
            let mut row = String::new();
            let mut x = 0;
            while x < width {
                let s = b[(x as u16, y as u16)].symbol();
                row.push_str(s);
                x += crate::model::width(s).max(1);
            }
            row
        })
        .collect::<Vec<_>>()
        .join("\n")
}
enum UiEvent {
    Input(Event),
    Refresh,
    Error(String),
}
struct StopInput(Arc<std::sync::atomic::AtomicBool>);
impl Drop for StopInput {
    fn drop(&mut self) {
        self.0.store(true, std::sync::atomic::Ordering::Relaxed);
    }
}
pub fn run(
    client: Option<Client>,
    demo: Option<State>,
    motion: bool,
    icons: String,
    start: Start,
) -> Result<()> {
    // A4P 핀: 파일에서 읽어 두고, 다른 창이 바꾸면 다시 읽는다
    let mut pins = PinStore::open(crate::pins::path_for(demo.is_some()));
    let (tx, rx) = std::sync::mpsc::sync_channel(128);
    let refresh = client.clone().map(|c| {
        let tx = tx.clone();
        Refresher::start_with_wakeup(c, move || {
            let _ = tx.try_send(UiEvent::Refresh);
        })
    });
    let mut state = Arc::new(demo.unwrap_or_default());
    let styles = styles();
    let panic = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        restore();
        panic(info);
    }));
    enable_raw_mode().map_err(|e| e.to_string())?;
    let _restore = Restore;
    execute!(io::stdout(), EnterAlternateScreen, EnableMouseCapture, Hide)
        .map_err(|e| e.to_string())?;
    let mut terminal =
        Terminal::new(CrosstermBackend::new(io::stdout())).map_err(|e| e.to_string())?;
    // One input reader; both keyboard events and published telemetry wake the UI.
    let stop = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let _stop = StopInput(stop.clone());
    std::thread::spawn(move || {
        while !stop.load(std::sync::atomic::Ordering::Relaxed) {
            match event::poll(Duration::from_millis(100)) {
                Ok(false) => continue,
                Ok(true) => match event::read() {
                    Ok(e) => {
                        if tx.send(UiEvent::Input(e)).is_err() {
                            return;
                        }
                    }
                    Err(e) => {
                        let _ = tx.send(UiEvent::Error(e.to_string()));
                        return;
                    }
                },
                Err(e) => {
                    let _ = tx.send(UiEvent::Error(e.to_string()));
                    return;
                }
            }
        }
    });
    let mut view = View::new(motion);
    view.icons = icons;
    view.tab = start.tab;
    view.set_pins(&pins);
    if !start.name_pane.is_empty() {
        view.tab = PIN_TAB;
        view.start_naming(&start.name_pane);
    }
    view.notice = start.message;
    // 핀을 마지막으로 맞춘 스냅숏(state.updated) — 스냅숏마다 한 번만 맞춘다
    let mut reconciled = None;
    // What the view draws: the agent inventory, or its subagents as cards.
    let mut shown = state.clone();
    let mut shown_for: Option<Option<String>> = None;
    let start = Instant::now();
    let mut dirty = true;
    let mut previous_tick = u64::MAX;
    let trace = std::env::var_os("HERDR_AGENT_GRID_TRACE").is_some();
    let mut input = 0u64;
    loop {
        if let Some(r) = &refresh {
            let next = r.get();
            if !Arc::ptr_eq(&next, &state) {
                state = next;
                dirty = true;
                shown_for = None;
            }
        }
        if pins.reload_if_changed() {
            view.set_pins(&pins);
            dirty = true;
        }
        // A4P 핀: 새 스냅숏마다 칸 옮김(같은 세션)·사라진 칸(두 번 잇따라)을 맞춘다
        if let Some(c) = &client
            && state.error.is_empty()
            && state.updated != 0.0
            && reconciled != Some(state.updated)
        {
            reconciled = Some(state.updated);
            let panes = state.panes.iter().cloned().collect();
            let result = pins.reconcile(&state.agents, &panes, true);
            if result.changed {
                if let Err(e) = pins.save() {
                    view.message = format!("핀을 저장하지 못했습니다: {e}");
                }
                view.set_pins(&pins);
                dirty = true;
            }
            if let Err(e) = report_pins(c, &result.tokens) {
                view.message = format!("사이드바 📌 표시를 못 썼습니다: {e}");
            }
        }
        let wanted = view.subagents.then(|| view.scope.clone());
        if shown_for.as_ref() != Some(&wanted) {
            shown = if view.subagents {
                Arc::new(crate::subagents::state(&state, &view.scope))
            } else {
                state.clone()
            };
            shown_for = Some(wanted);
        }
        let size = terminal.size().map_err(|e| e.to_string())?;
        let (w, h) = (size.width as usize, size.height as usize);
        view.arrange(&shown, w, h);
        if let Some(r) = &refresh {
            r.request(targets(&view, &shown), false);
        }
        let animating = view.animating(&shown);
        let tick = (start.elapsed().as_secs_f64() * if animating { 10.0 } else { 1.0 }) as u64;
        if dirty || tick != previous_tick {
            paint(
                &mut terminal,
                &view.draw(&shown, w, h, now(), start.elapsed().as_secs_f64()),
                &styles,
            )
            .map_err(|e| e.to_string())?;
            if trace {
                print!(
                    "\x1b]777;{}\x07",
                    serde_json::json!({"input":input,"selected":view.selected,"query":view.query,"zoom":view.zoom,"revision":state.revision,"ready":!state.agents.is_empty() && state.metrics.len()==state.agents.len(),"tab":view.tab,"naming":view.naming,"pins":view.pins.len()})
                );
                io::stdout().flush().map_err(|e| e.to_string())?;
            }
            dirty = false;
            previous_tick = tick;
        }
        let event = match rx.recv_timeout(Duration::from_millis(if animating { 100 } else { 250 }))
        {
            Ok(UiEvent::Input(e)) => e,
            Ok(UiEvent::Error(e)) => return Err(e),
            Ok(UiEvent::Refresh) | Err(std::sync::mpsc::RecvTimeoutError::Timeout) => continue,
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => {
                return Err("Terminal input disconnected".into());
            }
        };
        dirty = true;
        let action = match event {
            Event::Key(k) if k.kind != KeyEventKind::Release => {
                input += 1;
                key(&mut view, &shown, k)
            }
            Event::Mouse(m) => match m.kind {
                MouseEventKind::Down(MouseButton::Left) => {
                    if view.click_controls(m.column as usize, m.row as usize) {
                        continue;
                    }
                    let hit = view
                        .visible
                        .iter()
                        .zip(&view.geometry.rects)
                        .find(|(_, r)| {
                            m.column as usize >= r.x
                                && (m.column as usize) < r.x + r.width
                                && m.row as usize >= r.y + view.top
                                && (m.row as usize) < r.y + view.top + r.height
                        })
                        .map(|(i, _)| *i);
                    if let Some(i) = hit {
                        view.selected = shown.agents[i].pane_id.clone();
                        Action::Focus
                    } else {
                        Action::Continue
                    }
                }
                MouseEventKind::ScrollUp => {
                    view.move_by(&shown, -1, false);
                    Action::Continue
                }
                MouseEventKind::ScrollDown => {
                    view.move_by(&shown, 1, false);
                    Action::Continue
                }
                _ => Action::Continue,
            },
            _ => Action::Continue,
        };
        match action {
            Action::Quit => break,
            Action::Refresh => {
                if let Some(r) = &refresh {
                    r.request(targets(&view, &shown), true);
                }
            }
            Action::Subagents => {
                if view.subagents {
                    view.leave_subagents();
                } else {
                    view.enter_subagents(&state);
                }
            }
            Action::Scope => view.toggle_scope(&state),
            Action::TogglePin | Action::PinForName | Action::Rename | Action::MovePin(_) => {
                let tokens = pin_action(&mut view, &mut pins, &state, &action);
                if let Some(c) = &client
                    && let Err(e) = report_pins(c, &tokens)
                {
                    view.message = format!("사이드바 📌 표시를 못 썼습니다: {e}");
                }
            }
            Action::Focus => {
                if let Some(c) = &client {
                    match c.focus(parent_pane(&view.selected)) {
                        Ok(()) => break,
                        Err(e) => view.message = crate::model::clean(&e),
                    }
                } else {
                    view.zoom = !view.zoom;
                }
            }
            Action::Continue => {}
        }
    }
    Ok(())
}
