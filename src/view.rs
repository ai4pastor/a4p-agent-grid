use crate::costs;
use crate::model::*;
use crate::visuals::*;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
pub struct Draw {
    pub x: usize,
    pub y: usize,
    pub text: String,
    pub style: String,
}
struct Painter {
    width: usize,
    height: usize,
    commands: Vec<Draw>,
}
impl Painter {
    fn put(
        &mut self,
        x: usize,
        y: usize,
        text: impl AsRef<str>,
        style: impl AsRef<str>,
        limit: usize,
    ) {
        if x < self.width && y < self.height {
            self.commands.push(Draw {
                x,
                y,
                text: clip(text.as_ref(), (self.width - x).min(limit), true),
                style: style.as_ref().into(),
            });
        }
    }
    fn inside(&mut self, r: Rect, row: usize, text: impl AsRef<str>, style: impl AsRef<str>) {
        if row > 0 && row < r.height - 1 {
            self.put(r.x + 2, r.y + row, text, style, r.width - 4);
        }
    }
}
fn status(s: &str) -> &str {
    if matches!(s, "working" | "blocked" | "done" | "idle" | "unknown") {
        s
    } else {
        "unknown"
    }
}
/// A4P 색 탭 (숫자 1~5): 분류값과 이름
pub const TABS: [(&str, &str); 5] = [
    ("all", "전체"),
    ("red", "█ 입력 필요"),
    ("yellow", "█ 확인 안 함"),
    ("green", "✓ 확인함"),
    ("blue", "◐ 작업 중"),
];
/// A4P 핀 탭 (숫자 0): 핀한 세션만, 사용자가 정한 순서로
pub const PIN_TAB: &str = "pin";
pub const PIN_LABEL: &str = "📌 핀";
/// 좁은 화면(80칸 등)에서 탭 여섯이 한 줄에 다 들어가도록 쓰는 짧은 이름 (핀, 그다음 TABS 순서)
const TAB_SHORT: [&str; 6] = [PIN_LABEL, "전체", "█ 입력", "█ 안봄", "✓ 확인", "◐ 작업"];
/// Tab·Shift+Tab으로 도는 순서: 핀 → 전체 → 색 탭 넷
pub const TAB_ORDER: [&str; 6] = [PIN_TAB, "all", "red", "yellow", "green", "blue"];
/// `--tab` 값 → 탭 이름
pub fn tab_named(name: &str) -> Option<&'static str> {
    TAB_ORDER.into_iter().find(|t| *t == name)
}
fn tab_on(tab: &str, cat: &str) -> bool {
    tab == cat || (cat == "all" && tab.is_empty())
}
pub fn children_summary(children: &[Subagent]) -> String {
    let working = children.iter().filter(|c| c.status == "working").count();
    let unknown = children.iter().filter(|c| c.status == "unknown").count();
    format!(
        "{working} working / {} total{}",
        children.len(),
        if unknown > 0 {
            format!(" · {unknown} unknown")
        } else {
            String::new()
        }
    )
}
fn child_style(child: &Subagent) -> (&str, &str) {
    match child.status.as_str() {
        "working" => ("●", "working"),
        "done" => ("✓", "done"),
        "failed" => ("!", "failed"),
        _ => ("?", "muted"),
    }
}
fn completed_or_stale(status: &str) -> bool {
    matches!(status, "done" | "completed" | "idle" | "stale")
}
fn child_row(values: [&str; 4], width: usize) -> String {
    let rest = width.saturating_sub(24).max(2);
    let model = (rest / 2).clamp(1, 26);
    let sizes = [rest - model, model, 10, 8];
    values
        .iter()
        .zip(sizes)
        .map(|(v, n)| padded(v, n))
        .collect::<Vec<_>>()
        .join("  ")
}
pub fn children_lines(
    children: &[Subagent],
    width: usize,
    space: usize,
    now: f64,
    mut offset: usize,
    scrolling: bool,
) -> (Vec<(String, String)>, usize, usize) {
    if space == 0 {
        return (vec![], 0, 0);
    }
    if width < 64 && space == 2 && !children.is_empty() {
        offset = if scrolling {
            offset.min(children.len() - 1)
        } else {
            0
        };
        let child = &children[offset];
        let (glyph, style) = child_style(child);
        let count = format!(" · subagent {}/{}", offset + 1, children.len());
        let name = format!(
            "{glyph} {}{count}",
            clip(
                &child.name,
                width.saturating_sub(2 + count.chars().count()).max(1),
                true
            )
        );
        let suffix = format!(
            " · {} · {}",
            cost(
                child.cost,
                child.estimated_cost,
                child.cost_partial,
                child.estimate_partial
            ),
            child_time(child, now)
        );
        let model = format!(
            "  {}",
            clip(
                &model_effort(&child.model, &child.effort),
                width.saturating_sub(2 + suffix.chars().count()).max(1),
                true
            )
        );
        return (
            vec![(name, style.into()), (model + &suffix, "muted".into())],
            1,
            offset,
        );
    }
    let wide = width >= 64;
    let headers = if wide && space >= 4 { 2 } else { 1 };
    let per_child = if wide || space <= 3 { 1 } else { 2 };
    let mut capacity = space.saturating_sub(headers) / per_child;
    let overflow = children.len() > capacity;
    let footer = overflow && space > headers + per_child;
    if footer {
        capacity = (space - headers - 1) / per_child;
        capacity = capacity.max(1);
    }
    offset = if scrolling {
        offset.min(children.len().saturating_sub(capacity))
    } else {
        0
    };
    let shown = &children[offset..(offset + capacity).min(children.len())];
    let header = if overflow && !footer {
        format!("SUBAGENTS {}/{} · z details", shown.len(), children.len())
    } else {
        format!("SUBAGENTS  {}", children_summary(children))
    };
    let mut lines = vec![(header, "accent".into())];
    if headers == 2 {
        lines.push((
            child_row(["NAME", "MODEL@EFFORT", "API COST", "TIME"], width),
            "muted".into(),
        ));
    }
    for c in shown {
        let (glyph, style) = child_style(c);
        let name = format!("{glyph} {}", c.name);
        let model = model_effort(&c.model, &c.effort);
        let cost = cost(c.cost, c.estimated_cost, c.cost_partial, c.estimate_partial);
        let elapsed = child_time(c, now);
        if per_child == 1 {
            lines.push((
                child_row([&name, &model, &cost, &elapsed], width),
                style.into(),
            ));
        } else {
            lines.push((name, style.into()));
            let suffix = format!(" · {cost} · {elapsed}");
            lines.push((
                format!(
                    "  {}{suffix}",
                    clip(
                        &model,
                        width.saturating_sub(2 + suffix.chars().count()).max(1),
                        true
                    )
                ),
                "muted".into(),
            ));
        }
    }
    if footer {
        lines.push((
            if scrolling {
                format!(
                    "{}–{} / {} · PgUp/PgDn scroll",
                    offset + 1,
                    offset + shown.len(),
                    children.len()
                )
            } else {
                format!("+{} more · z details", children.len() - shown.len())
            },
            "muted".into(),
        ));
    }
    (lines, capacity, offset)
}
fn wrap_cells(text: &str, width: usize) -> Vec<String> {
    let width = width.max(1);
    let mut lines = vec![];
    let mut line = String::new();
    let mut used = 0;
    for word in text.split_whitespace() {
        if !line.is_empty() {
            if used + 1 + crate::model::width(word) > width {
                lines.push(std::mem::take(&mut line));
                used = 0;
            } else {
                line.push(' ');
                used += 1;
            }
        }
        for c in word.chars() {
            let size = crate::model::width(&c.to_string());
            let (c, size) = if size > width { ('…', 1) } else { (c, size) };
            if used + size > width {
                lines.push(std::mem::take(&mut line));
                used = 0;
            }
            if size > 0 || !line.is_empty() {
                line.push(c);
                used += size;
            }
        }
    }
    if !line.is_empty() {
        lines.push(line);
    }
    lines
}

/// 카드 배치를 다시 계산할지 가르는 값(원본 7칸 + A4P 색 탭 이름 + A4P 핀 판 번호)
type ArrangementKey = (
    u64,
    usize,
    usize,
    String,
    String,
    bool,
    bool,
    &'static str,
    u64,
);
/// 카드 목록을 다시 거를지 가르는 값(원본 3칸 + A4P 색 탭 이름 + A4P 핀 판 번호)
type InventoryKey = (u64, String, bool, &'static str, u64);

#[derive(Default)]
pub struct View {
    pub selected: String,
    pub query: String,
    pub searching: bool,
    pub zoom: bool,
    pub hide_completed: bool,
    pub completed_button: Option<Rect>,
    pub message: String,
    pub items: Vec<usize>,
    pub visible: Vec<usize>,
    pub geometry: Layout,
    pub page: usize,
    pub page_count: usize,
    pub top: usize,
    pub motion: bool,
    pub icons: String,
    pub child_offsets: HashMap<String, usize>,
    pub child_capacity: usize,
    pub child_count: usize,
    /// Subagent cards instead of agent cards.
    pub subagents: bool,
    /// The agent whose subagents are shown; empty for every agent's.
    pub scope: String,
    pub scope_label: String,
    /// The agent card selected before entering the subagents view.
    pub return_to: String,
    /// A4P 색 탭: "pin"·"all"(빈 값도 전체)·"red"·"yellow"·"green"·"blue"
    pub tab: &'static str,
    pub tab_buttons: Vec<(Rect, &'static str)>,
    /// A4P 핀 목록(순서대로)과 칸 → 자리 번호
    pub pins: Vec<crate::pins::Pin>,
    pin_pos: HashMap<String, usize>,
    pins_rev: u64,
    /// A4P 핀 이름 쓰는 중인 칸(빈 값 = 안 씀)과 쓰고 있는 글자
    pub naming: String,
    pub name_input: String,
    /// A4P: 알림 한 줄(핀했습니다 등) — 다음 키를 누르면 사라진다
    pub notice: String,
    indices: HashMap<String, usize>,
    inventory_key: Option<InventoryKey>,
    arrangement_key: Option<ArrangementKey>,
    overview_revision: Option<u64>,
    overview_value: (HashMap<String, usize>, String),
}
impl View {
    pub fn new(motion: bool) -> Self {
        Self {
            motion,
            ..Self::default()
        }
    }
    pub fn index(&self) -> usize {
        *self.indices.get(&self.selected).unwrap_or(&0)
    }
    /// A4P 핀: 저장된 핀 목록을 화면에 들인다
    pub fn set_pins(&mut self, store: &crate::pins::PinStore) {
        self.pins = store.pins.clone();
        self.pin_pos = self
            .pins
            .iter()
            .enumerate()
            .map(|(i, p)| (p.pane_id.clone(), i))
            .collect();
        self.pins_rev = store.revision;
    }
    pub fn pin_of(&self, pane: &str) -> Option<&crate::pins::Pin> {
        self.pin_pos.get(pane).map(|i| &self.pins[*i])
    }
    /// 지금 핀 탭인가 (서브에이전트 카드 보기에서는 탭이 없다)
    pub fn on_pin_tab(&self) -> bool {
        !self.subagents && self.tab == PIN_TAB
    }
    /// A4P: Tab·Shift+Tab으로 탭 돌기
    pub fn cycle_tab(&mut self, delta: isize) {
        let now = if self.tab.is_empty() { "all" } else { self.tab };
        let i = TAB_ORDER.iter().position(|t| *t == now).unwrap_or(1) as isize;
        self.tab = TAB_ORDER[(i + delta).rem_euclid(TAB_ORDER.len() as isize) as usize];
    }
    /// A4P 핀: 이름 쓰기 시작 — 이미 붙인 이름이 있으면 그것부터 고친다
    pub fn start_naming(&mut self, pane: &str) {
        self.naming = pane.into();
        self.name_input = self
            .pin_of(pane)
            .map(|p| p.name.clone())
            .unwrap_or_default();
    }
    pub fn move_by(&mut self, state: &State, delta: isize, wrap: bool) {
        if self.items.is_empty() {
            return;
        }
        let raw = self.index() as isize + delta;
        let index = if wrap {
            raw.rem_euclid(self.items.len() as isize)
        } else {
            raw.clamp(0, self.items.len() as isize - 1)
        } as usize;
        self.selected = state.agents[self.items[index]].pane_id.clone();
    }
    fn invalidate(&mut self) {
        self.inventory_key = None;
        self.arrangement_key = None;
        self.overview_revision = None;
        self.child_offsets.clear();
        self.zoom = false;
    }
    fn set_scope(&mut self, state: &State, parent: &str) {
        self.scope = parent.into();
        self.scope_label = state
            .agents
            .iter()
            .find(|a| a.pane_id == parent)
            .map(|a| {
                if a.title.is_empty() {
                    a.name.clone()
                } else {
                    a.title.clone()
                }
            })
            .unwrap_or_else(|| "all agents".into());
        self.selected.clear();
        self.invalidate();
    }
    /// Shows the selected agent's subagents as cards, or every agent's when
    /// the selection has none. `state` is the agent inventory.
    pub fn enter_subagents(&mut self, state: &State) {
        let parent = self.selected.clone();
        self.return_to = parent.clone();
        self.subagents = true;
        self.query.clear();
        let own = crate::subagents::count(state, &parent) > 0;
        self.set_scope(state, if own { &parent } else { "" });
    }
    pub fn leave_subagents(&mut self) {
        self.subagents = false;
        self.selected = std::mem::take(&mut self.return_to);
        self.scope.clear();
        self.query.clear();
        self.invalidate();
    }
    /// Switches between the entry agent's subagents and every agent's.
    pub fn toggle_scope(&mut self, state: &State) {
        let parent = if self.scope.is_empty() && crate::subagents::count(state, &self.return_to) > 0
        {
            self.return_to.clone()
        } else {
            String::new()
        };
        self.set_scope(state, &parent);
    }
    pub fn child_offset(&self) -> usize {
        *self.child_offsets.get(&self.selected).unwrap_or(&0)
    }
    pub fn toggle_completed(&mut self) {
        self.hide_completed = !self.hide_completed;
        self.child_offsets.clear();
    }
    pub fn click_controls(&mut self, x: usize, y: usize) -> bool {
        if let Some((_, tab)) = self
            .tab_buttons
            .iter()
            .find(|(r, _)| x >= r.x && x < r.x + r.width && y == r.y)
        {
            self.tab = tab;
            return true;
        }
        if self
            .completed_button
            .is_some_and(|r| x >= r.x && x < r.x + r.width && y == r.y)
        {
            self.toggle_completed();
            true
        } else {
            false
        }
    }
    pub fn scroll_children(&mut self, delta: isize) -> bool {
        if !self.zoom || self.child_count == 0 || self.child_capacity == 0 {
            return false;
        }
        let index = (self.child_offset() as isize + delta).clamp(
            0,
            self.child_count.saturating_sub(self.child_capacity) as isize,
        );
        self.child_offsets
            .insert(self.selected.clone(), index as usize);
        true
    }
    pub fn arrange(&mut self, state: &State, width: usize, height: usize) {
        let key = (
            state.revision,
            width,
            height,
            self.selected.clone(),
            self.query.clone(),
            self.zoom,
            self.hide_completed,
            self.tab,
            self.pins_rev,
        );
        if state.revision != 0 && self.arrangement_key.as_ref() == Some(&key) {
            return;
        }
        let query = casefold(&self.query);
        let inv = (
            state.revision,
            query.clone(),
            self.hide_completed,
            self.tab,
            self.pins_rev,
        );
        // A4P 핀 탭: 핀한 세션만, 핀 순서 그대로(상태로 다시 줄 세우지 않는다)
        let pin_tab = self.on_pin_tab();
        if state.revision == 0 || self.inventory_key.as_ref() != Some(&inv) {
            self.items = state
                .agents
                .iter()
                .enumerate()
                .filter(|(_, a)| {
                    // 핀 탭은 끝난 카드 숨기기와 상관없이 늘 같은 목록
                    pin_tab
                        || !self.hide_completed
                        || !completed_or_stale(&a.status)
                        || state.metrics.get(&a.pane_id).is_some_and(|m| {
                            m.subagents.iter().any(|c| !completed_or_stale(&c.status))
                        })
                })
                .filter(|(_, a)| {
                    query.is_empty()
                        || casefold(&format!(
                            "{} {} {} {} {} {}",
                            a.name,
                            a.kind,
                            a.title,
                            a.workspace,
                            a.status,
                            state
                                .metrics
                                .get(&a.pane_id)
                                .map(|m| m.last_call.as_str())
                                .unwrap_or("")
                        ))
                        .contains(&query)
                })
                .filter(|(_, a)| {
                    if pin_tab {
                        self.pin_pos.contains_key(&a.pane_id)
                    } else {
                        self.subagents || tab_on(self.tab, "all") || attention(a) == self.tab
                    }
                })
                .map(|(i, _)| i)
                .collect();
            if self.subagents {
                self.items
                    .sort_by_key(|i| state.agents[*i].status != "working");
            } else if pin_tab {
                self.items
                    .sort_by_key(|i| self.pin_pos.get(&state.agents[*i].pane_id).copied());
            } else {
                self.items
                    .sort_by_key(|i| attention_rank(attention(&state.agents[*i])));
            }
            self.indices = self
                .items
                .iter()
                .enumerate()
                .map(|(i, n)| (state.agents[*n].pane_id.clone(), i))
                .collect();
            self.inventory_key = Some(inv);
        }
        // A4P 핀 이름 쓰는 중(pin-current로 열었을 때도)에는 그 카드를 고른 채로 둔다
        if !self.naming.is_empty() && self.indices.contains_key(&self.naming) {
            self.selected = self.naming.clone();
        }
        if !self.indices.contains_key(&self.selected) {
            self.selected = self
                .items
                .first()
                .map(|n| state.agents[*n].pane_id.clone())
                .unwrap_or_default();
        }
        self.top = if height >= 18 { 5 } else { 2 };
        let index = self.index();
        self.geometry = layout(
            width,
            height.saturating_sub(self.top + 2).max(1),
            if self.zoom && !self.items.is_empty() {
                1
            } else {
                self.items.len()
            },
        );
        self.page = index / self.geometry.capacity;
        self.page_count = self.items.len().div_ceil(self.geometry.capacity).max(1);
        let start = if self.zoom {
            index
        } else {
            self.page * self.geometry.capacity
        };
        let end =
            (start + if self.zoom { 1 } else { self.geometry.capacity }).min(self.items.len());
        self.visible = self.items[start..end].to_vec();
        self.arrangement_key = Some((
            state.revision,
            width,
            height,
            self.selected.clone(),
            self.query.clone(),
            self.zoom,
            self.hide_completed,
            self.tab,
            self.pins_rev,
        ));
    }
    pub fn animating(&self, state: &State) -> bool {
        if self.zoom
            && self.geometry.rects.first().is_some_and(|r| r.height < 17)
            && state
                .metrics
                .get(&self.selected)
                .is_some_and(|m| !m.subagents.is_empty())
        {
            return false;
        }
        self.motion
            && self.visible.iter().zip(&self.geometry.rects).any(|(i, r)| {
                state.agents[*i].status == "working" && r.height >= 12 && r.width >= 4
            })
    }
    fn overview(&mut self, state: &State) -> (HashMap<String, usize>, String) {
        if state.revision != 0 && self.overview_revision == Some(state.revision) {
            return self.overview_value.clone();
        }
        let mut counts = HashMap::from([
            ("working".into(), 0),
            ("blocked".into(), 0),
            ("done".into(), 0),
            ("idle".into(), 0),
            ("unknown".into(), 0),
        ]);
        let mut seen = HashSet::new();
        let mut spaces = HashSet::new();
        let mut reported = vec![];
        for a in &state.agents {
            *counts.get_mut(status(&a.status)).unwrap() += 1;
            spaces.insert(&a.workspace);
            let metrics = state.metrics.get(&a.pane_id);
            let key = costs::session_key(a, metrics);
            if seen.insert(key.clone()) {
                reported.push((key, metrics));
            }
        }
        let (total_cost, covered) = costs::overview(&reported);
        let ts: Vec<_> = reported
            .iter()
            .filter_map(|(_, m)| *m)
            .filter(|m| m.tokens.is_some())
            .collect();
        let aggregate = Metrics {
            tokens: if ts.is_empty() {
                None
            } else {
                Some(ts.iter().map(|m| m.tokens.unwrap()).sum())
            },
            tokens_partial: ts.iter().any(|m| m.tokens_partial),
            ..Metrics::default()
        };
        let summary = format!(
            "{} {} · {} workspaces   API cost {} ({}/{} {})   Tokens {} ({}/{} reported)",
            state.agents.len(),
            if self.subagents {
                "subagents"
            } else {
                "agents"
            },
            spaces.len(),
            if total_cost.amount.is_none() {
                "unavailable".into()
            } else {
                total_cost.label()
            },
            covered,
            reported.len(),
            "covered",
            tokens(&aggregate),
            ts.len(),
            reported.len()
        );
        self.overview_revision = Some(state.revision);
        self.overview_value = (counts.clone(), summary.clone());
        (counts, summary)
    }
    pub fn draw(
        &mut self,
        state: &State,
        width: usize,
        height: usize,
        now: f64,
        tick: f64,
    ) -> Vec<Draw> {
        self.arrange(state, width, height);
        self.child_capacity = 0;
        self.child_count = 0;
        self.completed_button = None;
        let mut p = Painter {
            width,
            height,
            commands: Vec::with_capacity(250),
        };
        let (counts, summary) = self.overview(state);
        let context = if !self.query.is_empty() {
            format!("/ {} of {}", self.items.len(), state.agents.len())
        } else if self.zoom {
            if self.subagents {
                "/ subagent details"
            } else {
                "/ agent details"
            }
            .into()
        } else if self.subagents && self.page_count <= 1 {
            format!("/ {}", self.scope_label)
        } else if self.page_count > 1 {
            format!("/ page {} of {}", self.page + 1, self.page_count)
        } else {
            String::new()
        };
        let title = match (self.subagents, width >= 55) {
            (false, true) => "  ◆ 에이전트 상황판",
            (false, false) => " ◆ 상황판",
            (true, true) => "  ◆ SUBAGENTS",
            (true, false) => " ◆ SUBS",
        };
        let title_w = crate::model::width(title);
        p.put(0, 0, title, "brand", title_w);
        let connection = if !state.error.is_empty() {
            "OFFLINE"
        } else if state.updated != 0.0 {
            "LIVE"
        } else {
            "CONNECTING"
        };
        if width >= 55 {
            p.put(
                width - connection.len() - 3,
                0,
                format!("● {connection}"),
                if !state.error.is_empty() {
                    "blocked"
                } else if state.updated != 0.0 {
                    "done"
                } else {
                    "muted"
                },
                width,
            );
        }
        let active = counts["working"];
        let bx = (title_w + 2).max(if width >= 55 { 19 } else { 10 });
        let bw = width.saturating_sub(bx + if width >= 55 { connection.len() + 6 } else { 1 });
        let active_badge = match (self.subagents, width >= 55) {
            (false, true) => format!(" 작업 중 {active} / 전체 {} ", state.agents.len()),
            (false, false) => format!(" 작업 중 {active} "),
            (true, true) => format!(" {active} ACTIVE / {} TOTAL ", state.agents.len()),
            (true, false) => format!(" {active} ACTIVE "),
        };
        p.put(
            bx,
            0,
            &active_badge,
            match (self.subagents, active > 0) {
                (false, true) => "att:blue:bar",
                (true, true) => "selection:working",
                _ => "selection:idle",
            },
            bw,
        );
        if !context.is_empty() && width >= 90 {
            let cx = bx + crate::model::width(&active_badge) + 2;
            p.put(
                cx,
                0,
                context,
                "muted",
                width.saturating_sub(cx + connection.len() + 6),
            );
        }
        self.tab_buttons.clear();
        if self.subagents {
            let mut x = 2;
            for (s, label) in [
                ("working", "working"),
                ("blocked", "failed"),
                ("done", "done"),
                ("idle", "idle"),
                ("unknown", "unknown"),
            ] {
                if counts[s] > 0 {
                    let v = format!("{} {label}", counts[s]);
                    p.put(x, 1, &v, s, width);
                    x += v.len() + 4;
                }
            }
        } else {
            // A4P 탭 막대: 0 📌 핀 · 1 전체 · 2 입력 필요 · 3 확인 안 함 · 4 확인함 · 5 작업 중
            let mut per_cat: HashMap<&str, usize> = HashMap::new();
            let mut pinned = 0;
            for a in &state.agents {
                *per_cat.entry(attention(a)).or_default() += 1;
                pinned += usize::from(self.pin_pos.contains_key(&a.pane_id));
            }
            let count_of = |cat: &str| match cat {
                PIN_TAB => pinned,
                "all" => state.agents.len(),
                _ => per_cat.get(cat).copied().unwrap_or(0),
            };
            let tabs: Vec<_> = std::iter::once((PIN_TAB, PIN_LABEL))
                .chain(TABS.iter().copied())
                .collect();
            // 다 들어가지 않으면 짧은 이름으로 (탭 여섯 · 80칸)
            let full: usize = tabs
                .iter()
                .enumerate()
                .map(|(i, (cat, label))| {
                    crate::model::width(&format!(" {i} {label}"))
                        + format!(" {} ", count_of(cat)).len()
                        + 1
                })
                .sum();
            let compact = 2 + full > width;
            let mut x = 2;
            for (i, (cat, label)) in tabs.into_iter().enumerate() {
                let n = count_of(cat);
                let label = if compact { TAB_SHORT[i] } else { label };
                let on = tab_on(self.tab, cat);
                let style = match (cat, on) {
                    ("all" | PIN_TAB, true) => format!("tab:{cat}:on"),
                    ("all" | PIN_TAB, false) => format!("tab:{cat}"),
                    (_, true) => format!("att:{cat}:bar"),
                    (_, false) => format!("att:{cat}"),
                };
                let head = format!(" {i} {label}");
                let count = format!(" {n} ");
                let hw = crate::model::width(&head);
                p.put(x, 1, &head, &style, hw);
                // 입력 필요는 고르지 않은 탭이어도 숫자를 빨간 막대로 — 놓치지 않게
                let count_style = if cat == "red" && n > 0 && !on {
                    "att:red:bar".to_string()
                } else {
                    style.clone()
                };
                p.put(x + hw, 1, &count, &count_style, count.len());
                let tw = hw + count.len();
                self.tab_buttons.push((
                    Rect {
                        x,
                        y: 1,
                        width: tw,
                        height: 1,
                    },
                    cat,
                ));
                x += tw + 1;
            }
        }
        if state.agents.is_empty() {
            p.put(
                2,
                1,
                if state.updated != 0.0 {
                    if self.subagents {
                        "No subagents"
                    } else {
                        "No active agents"
                    }
                } else {
                    "Waiting for Herdr…"
                },
                "muted",
                width,
            );
        }
        if self.top == 5 {
            p.put(2, 2, summary, "muted", width);
            p.put(
                2,
                3,
                if state.error.is_empty() {
                    "API token cost  ·  ~ estimated  ·  ≥ partial  ·  — unavailable".into()
                } else {
                    format!("Connection unavailable · {}", state.error)
                },
                if state.error.is_empty() {
                    "muted"
                } else {
                    "blocked"
                },
                width,
            );
            let label = if self.hide_completed {
                "[Show completed/stale]"
            } else {
                "[Hide completed/stale]"
            };
            if width >= label.len() + 4 {
                p.put(2, 4, label, "selection:unknown", label.len());
                self.completed_button = Some(Rect {
                    x: 2,
                    y: 4,
                    width: label.len(),
                    height: 1,
                });
                p.put(
                    label.len() + 4,
                    4,
                    format!(
                        "{} / {} {} shown · d toggle",
                        self.items.len(),
                        state.agents.len(),
                        if self.subagents {
                            "subagents"
                        } else {
                            "agents"
                        }
                    ),
                    "muted",
                    width.saturating_sub(label.len() + 4),
                );
            }
        }
        if width < 12 || height < 7 {
            p.put(
                0,
                2.min(height.saturating_sub(1)),
                "Enlarge terminal",
                "muted",
                width,
            );
            return p.commands;
        }
        if self.items.is_empty() {
            p.put(
                2,
                (self.top + 1).max(height / 2),
                if self.subagents && self.hide_completed && self.query.is_empty() {
                    "No active subagents · Show completed/stale to restore cards"
                } else if self.subagents && self.query.is_empty() {
                    "No subagents yet · a toggles this agent / all agents"
                } else if self.on_pin_tab() && self.query.is_empty() {
                    if self.pins.is_empty() {
                        "핀한 세션이 없습니다 — 카드를 고르고 p 를 누르세요"
                    } else {
                        "핀한 세션이 지금 하나도 열려 있지 않습니다 — Tab 으로 다른 탭"
                    }
                } else if self.hide_completed && self.query.is_empty() {
                    "No active agents · Show completed/stale to restore cards"
                } else if self.query.is_empty() {
                    "Waiting for agents in this session"
                } else {
                    "No agents match this filter"
                },
                "muted",
                width,
            );
        }
        let empty = Metrics::default();
        for (i, original) in self.visible.iter().zip(&self.geometry.rects) {
            let a = &state.agents[*i];
            let r = Rect {
                y: original.y + self.top,
                ..*original
            };
            let (x, y, w, h) = (r.x, r.y, r.width, r.height);
            if w < 4 || h < 4 {
                continue;
            }
            let selected = a.pane_id == self.selected;
            let m = state.metrics.get(&a.pane_id).unwrap_or(&empty);
            let shown_children: std::borrow::Cow<'_, [Subagent]> = if self.hide_completed {
                std::borrow::Cow::Owned(
                    m.subagents
                        .iter()
                        .filter(|c| !completed_or_stale(&c.status))
                        .cloned()
                        .collect(),
                )
            } else {
                std::borrow::Cow::Borrowed(&m.subagents)
            };
            let phase = phase(&a.status, m);
            // Failed subagents share the `blocked` colors but are not waiting on input.
            let phase = if self.subagents && phase == "blocked" {
                "failed"
            } else {
                phase
            };
            // A4P: 에이전트 카드는 herdr-attention 분류(빨강·노랑·초록·파랑)로 색을 입힌다.
            // 서브에이전트 카드(cat 빈 값)는 원래 방식 그대로.
            let cat = if self.subagents { "" } else { attention(a) };
            let badge: String = if cat.is_empty() {
                badge(phase).into()
            } else if cat == "blue" {
                working_label(phase).into()
            } else {
                attention_label(cat).into()
            };
            let ss: String = if cat.is_empty() {
                status(&a.status).into()
            } else {
                format!("att:{cat}")
            };
            let border = if !cat.is_empty() {
                if selected {
                    format!("focus:att:{cat}")
                } else {
                    format!("att:{cat}")
                }
            } else if selected {
                format!("focus:{ss}")
            } else if matches!(a.status.as_str(), "working" | "blocked" | "done") {
                a.status.clone()
            } else {
                "border".into()
            };
            let settled = if cat.is_empty() {
                matches!(a.status.as_str(), "done" | "idle") && !selected
            } else {
                cat == "green" && !selected
            };
            let (tl, hor, tr, bl, br, ver) = if selected {
                ("╔", "═", "╗", "╚", "╝", "║")
            } else {
                ("╭", "─", "╮", "╰", "╯", "│")
            };
            p.put(x, y, format!("{tl}{}{tr}", hor.repeat(w - 2)), &border, w);
            p.put(
                x,
                y + h - 1,
                format!("{bl}{}{br}", hor.repeat(w - 2)),
                &border,
                w,
            );
            for row in 1..h - 1 {
                p.put(x, y + row, ver, &border, 1);
                p.put(x + w - 1, y + row, ver, &border, 1);
            }
            // A4P 핀: 핀 탭에서는 번호 = 핀 순서, 이름 = 붙인 이름(없으면 원래 제목).
            // 다른 탭에서도 핀한 카드는 📌 와 붙인 이름을 보인다.
            let pin_tab = self.on_pin_tab();
            let pin = if self.subagents {
                None
            } else {
                self.pin_of(&a.pane_id)
            };
            let named = pin.is_some_and(|p| !p.name.is_empty());
            let number = match (pin_tab, pin) {
                (true, Some(_)) => self.pin_pos[&a.pane_id] + 1,
                _ => self.indices[&a.pane_id] + 1,
            };
            let label = match (pin_tab, pin) {
                (true, Some(p)) => p.label(&a.title).to_owned(),
                (false, Some(p)) => format!("📌 {}", p.label(&a.name)),
                _ => a.name.clone(),
            };
            if !cat.is_empty() && (selected || matches!(cat, "red" | "yellow")) {
                // 색 막대 제목줄: 고른 카드, 그리고 입력 필요·확인 안 함 카드는 늘
                let mark = if selected { "▶ " } else { "" };
                let text = padded(
                    &format!(" {mark}{}  {number:02}  {label} ", attention_label(cat)),
                    w - 4,
                );
                p.put(x + 2, y, text, format!("att:{cat}:bar"), w - 4);
            } else if !cat.is_empty() {
                p.put(
                    x + 2,
                    y,
                    format!("   {number:02}  {label} "),
                    format!("att:{cat}"),
                    w - 5,
                );
            } else if selected {
                let tag = if w >= 30 { " SELECTED " } else { "" };
                let title = padded(&format!(" ▶ {number:02}  {label} "), w - 4 - tag.len()) + tag;
                p.put(x + 2, y, title, format!("selection:{ss}"), w - 4);
            } else {
                p.put(
                    x + 2,
                    y,
                    format!("   {number:02}  {label} "),
                    if matches!(a.status.as_str(), "working" | "blocked" | "done") {
                        &border
                    } else {
                        "title"
                    },
                    w - 5,
                );
            }
            let harness = harness(&a.kind);
            p.put(
                x + 2,
                y + 1,
                crate::visuals::icon(&harness, &self.icons),
                format!("harness:{harness}"),
                1,
            );
            p.put(
                x + 4,
                y + 1,
                model_effort(&m.model, &m.effort),
                "title",
                w - 6,
            );
            // 핀 탭에서 이름을 붙였으면 원래 제목은 흐리게 둘째 줄에
            let title_style = if pin_tab && named {
                "muted"
            } else if settled {
                "settled"
            } else {
                "title"
            };
            p.inside(r, 2, &a.title, title_style);
            let age = duration(m.started_at.map(|t| m.ended_at.unwrap_or(now) - t));
            let last_age = duration(m.call_at.map(|t| now - t));
            let mut call = if m.last_call.is_empty() {
                "Not available".into()
            } else {
                m.last_call.clone()
            };
            if let Some(done) = m.call_done {
                call += if done {
                    "  ·  returned"
                } else {
                    "  ·  called"
                };
            }
            let msg = if m.last_message.is_empty() {
                "Message unavailable".into()
            } else {
                format!("» {}", m.last_message)
            };
            if self.zoom && !m.subagents.is_empty() && h < 17 {
                p.inside(
                    r,
                    3,
                    format!("{age} · {} · {} tokens", cost_label(m), tokens(m)),
                    "muted",
                );
                p.inside(r, 4, format!("{badge} · {}", a.workspace), ss);
            } else if h >= 12 {
                let blen = crate::model::width(&badge);
                p.put(
                    x + 2,
                    y + 3,
                    &a.workspace,
                    "muted",
                    w.saturating_sub(blen + 6).max(1),
                );
                if w > blen + 8 {
                    p.put(x + w - blen - 2, y + 3, &badge, &ss, blen);
                }
                let rows = if h >= 14 { 2 } else { 1 };
                if !cat.is_empty() && cat != "blue" {
                    // A4P: 끝난 카드 가운데 줄 — 한글 폭(2칸)을 세어 가운데 맞춘다
                    let note = attention_note(cat);
                    let inner = w - 4;
                    let nw = crate::model::width(note).min(inner);
                    let left = (inner - nw) / 2;
                    let ny = y + 4 + rows / 2;
                    p.put(x + 2, ny, "─".repeat(left), "border", left);
                    p.put(x + 2 + left, ny, note, &ss, nw);
                    p.put(
                        x + 2 + left + nw,
                        ny,
                        "─".repeat(inner - left - nw),
                        "border",
                        inner - left - nw,
                    );
                } else {
                    for (cx, cy, text, style) in
                        core_runs(phase, w - 4, rows, tick, &a.pane_id, self.motion)
                    {
                        p.commands.push(Draw {
                            x: x + 2 + cx,
                            y: y + 4 + cy,
                            text,
                            style,
                        });
                    }
                }
                let cr = if h >= 14 { 6 } else { 5 };
                let latest = if m.last_call.is_empty() {
                    "Latest call —".into()
                } else {
                    format!("▸ {call}")
                };
                let right = if m.call_at.is_none() {
                    String::new()
                } else if m.call_source == "screen" {
                    format!("seen {last_age}")
                } else {
                    format!("{last_age} ago")
                };
                let len = right.chars().count();
                p.put(
                    x + 2,
                    y + cr,
                    latest,
                    if settled {
                        "settled"
                    } else if !m.last_call.is_empty() {
                        "accent"
                    } else {
                        "muted"
                    },
                    w.saturating_sub(4 + len + if right.is_empty() { 0 } else { 2 }),
                );
                if w >= 40 {
                    p.put(x + w - len - 2, y + cr, right, "muted", len);
                } else if h < 14 {
                    p.inside(
                        r,
                        6,
                        if m.call_at.is_some() {
                            format!("Last call {last_age}")
                        } else {
                            String::new()
                        },
                        "muted",
                    );
                }
                p.inside(r, 7, &msg, if settled { "settled" } else { "normal" });
                if !m.subagents.is_empty() && h < 14 {
                    p.inside(
                        r,
                        6,
                        format!(
                            "↳ {} subagent{} · z details · s cards",
                            m.subagents.len(),
                            if m.subagents.len() != 1 { "s" } else { "" }
                        ),
                        "accent",
                    );
                }
                p.put(x + 1, y + 8, "─".repeat(w - 2), "border", w - 2);
                let column = (w - 4) / 3;
                for (off, label, value) in [
                    (0, "SESSION", age.clone()),
                    (
                        column,
                        if m.subagents.is_empty() || column < 15 {
                            "TOKENS"
                        } else {
                            "SESSION TOKENS"
                        },
                        tokens(m),
                    ),
                    (
                        column * 2,
                        if !m.subagents.is_empty() {
                            if m.cost.is_some() {
                                "REPORTED COST"
                            } else {
                                "COMBINED COST"
                            }
                        } else if costs::total(m).estimated {
                            "EST. COST"
                        } else {
                            "API COST"
                        },
                        if costs::total(m).amount.is_some() {
                            cost_label(m)
                        } else {
                            "Unavailable".into()
                        },
                    ),
                ] {
                    p.put(x + 2 + off, y + 9, label, "muted", column);
                    p.put(
                        x + 2 + off,
                        y + 10,
                        value,
                        if settled { "settled" } else { "metric" },
                        column,
                    );
                }
                if h >= 14 {
                    if !m.subagents.is_empty() {
                        p.inside(r, 11, costs::breakdown(m), "muted");
                        if !self.zoom || h < 17 {
                            let (lines, _, _) = children_lines(
                                &shown_children,
                                w - 4,
                                h.saturating_sub(13 + usize::from(!m.issue.is_empty())),
                                now,
                                0,
                                false,
                            );
                            for (row, (text, style)) in lines.iter().enumerate() {
                                p.inside(r, row + 12, text, style);
                            }
                        }
                    } else {
                        p.inside(r, 12, "TRAIL", "muted");
                        if m.trail.is_empty() {
                            p.put(x + 8, y + 12, "—", "muted", 1);
                        } else {
                            let take = ((w.saturating_sub(12)) / 2).max(1);
                            for (off, entry) in m
                                .trail
                                .iter()
                                .skip(m.trail.len().saturating_sub(take))
                                .enumerate()
                            {
                                let (glyph, style) = tool_glyph(&entry.name);
                                p.put(
                                    x + 8 + off * 2,
                                    y + 12,
                                    glyph,
                                    if entry.error { "failed" } else { style },
                                    1,
                                );
                            }
                        }
                    }
                    if !m.issue.is_empty() {
                        p.inside(r, h - 2, format!("! {}", m.issue), "blocked");
                    }
                }
            } else {
                p.inside(
                    r,
                    3,
                    format!("Last  {call}"),
                    if m.last_call.is_empty() {
                        "muted"
                    } else {
                        "accent"
                    },
                );
                p.inside(
                    r,
                    4,
                    format!(
                        "Time  {age}  ·  {} {last_age}",
                        if m.call_source == "screen" {
                            "Seen"
                        } else {
                            "Call"
                        }
                    ),
                    "muted",
                );
                p.inside(
                    r,
                    5,
                    format!(
                        "API   {}  ·  {} tokens",
                        if costs::total(m).amount.is_some() {
                            cost_label(m)
                        } else {
                            "Unavailable".into()
                        },
                        tokens(m)
                    ),
                    "metric",
                );
                let blen = crate::model::width(&badge);
                p.put(x + 2, y + 6, &badge, &ss, blen);
                if w > blen + 8 {
                    let detail = if !m.subagents.is_empty() {
                        format!(
                            "↳ {} subagent{} · z",
                            m.subagents.len(),
                            if m.subagents.len() != 1 { "s" } else { "" }
                        )
                    } else if h >= 9 {
                        a.workspace.clone()
                    } else {
                        msg.clone()
                    };
                    p.put(x + blen + 4, y + 6, detail, "muted", w - blen - 6);
                }
                p.inside(r, 7, &msg, "muted");
            }
            if self.zoom && !m.subagents.is_empty() && h >= 8 {
                let last = h - 2 - usize::from(!m.issue.is_empty());
                let reserve = if h >= 22 { 3 } else { 0 };
                let start = if h >= 17 { 12 } else { 5 };
                let (lines, capacity, offset) = children_lines(
                    &shown_children,
                    w - 4,
                    (last - reserve + 1).saturating_sub(start),
                    now,
                    self.child_offset(),
                    true,
                );
                self.child_offsets.insert(a.pane_id.clone(), offset);
                self.child_capacity = capacity;
                self.child_count = shown_children.len();
                for (row, (text, style)) in lines.iter().enumerate() {
                    p.inside(r, start + row, text, style);
                }
                let mut row = start + lines.len();
                let mut details = vec![
                    ("DETAILS".into(), "muted"),
                    (
                        format!(
                            "Metrics source   {}",
                            if m.source.is_empty() {
                                "Herdr status"
                            } else {
                                &m.source
                            }
                        ),
                        "muted",
                    ),
                ];
                if !m.call_detail.is_empty() {
                    details.push((format!("Tool target      {}", m.call_detail), "normal"));
                }
                details.extend([
                    (format!("API cost         {}", cost_detail(m)), "muted"),
                    (
                        if m.tokens_partial {
                            "Token coverage   Partial transcript · lower bound"
                        } else {
                            "Token count      Includes input, output and cached input"
                        }
                        .into(),
                        "muted",
                    ),
                    (
                        if costs::total(m).partial && m.cost.is_none() {
                            "Cost coverage    Partial usage/model history · lower bound".into()
                        } else {
                            format!(
                                "Model / effort   {}@{}",
                                if m.model.is_empty() {
                                    "Not reported"
                                } else {
                                    &m.model
                                },
                                if m.effort.is_empty() { "?" } else { &m.effort }
                            )
                        },
                        "muted",
                    ),
                    (
                        format!(
                            "Latest call      {}",
                            if m.call_source == "screen" {
                                "Terminal observation"
                            } else if !m.call_source.is_empty() {
                                "Session transcript"
                            } else {
                                "Not reported"
                            }
                        ),
                        "muted",
                    ),
                ]);
                for (text, style) in details
                    .iter()
                    .take((last - reserve + 1).saturating_sub(row))
                {
                    p.inside(r, row, text, *style);
                    row += 1;
                }
                if reserve > 0 {
                    p.inside(
                        r,
                        row,
                        format!(
                            "LATEST ASSISTANT MESSAGE  {}",
                            m.message_at
                                .map(|t| format!("{} ago", duration(Some(now - t))))
                                .unwrap_or_default()
                        ),
                        "muted",
                    );
                    let lines = wrap_cells(
                        if m.last_message.is_empty() {
                            "Message unavailable"
                        } else {
                            &m.last_message
                        },
                        w - 4,
                    );
                    let available = 6.min(last.saturating_sub(row));
                    for (idx, line) in lines.iter().take(available).enumerate() {
                        p.inside(
                            r,
                            row + 1 + idx,
                            if idx == available - 1 && lines.len() > available {
                                clip(line, w - 5, false) + "…"
                            } else {
                                line.clone()
                            },
                            "normal",
                        );
                    }
                }
            } else if self.zoom && h >= 23 {
                p.inside(r, 14, "DETAILS", "muted");
                let observed = if m.status_since != 0.0 {
                    duration(Some(now - m.status_since))
                } else {
                    "—".into()
                };
                p.inside(
                    r,
                    15,
                    format!("Status observed  ≥{observed}   ·   {}", a.pane_id),
                    "normal",
                );
                p.inside(
                    r,
                    16,
                    format!(
                        "Model / effort   {}@{}",
                        if m.model.is_empty() {
                            "Not reported"
                        } else {
                            &m.model
                        },
                        if m.effort.is_empty() { "?" } else { &m.effort }
                    ),
                    "normal",
                );
                p.inside(
                    r,
                    17,
                    format!(
                        "Metrics source   {}",
                        if m.source.is_empty() {
                            "Herdr status"
                        } else {
                            &m.source
                        }
                    ),
                    "normal",
                );
                p.inside(
                    r,
                    18,
                    format!(
                        "Latest call      {}",
                        if m.call_source == "screen" {
                            "Terminal observation"
                        } else if !m.call_source.is_empty() {
                            "Session transcript"
                        } else {
                            "Not reported"
                        }
                    ),
                    "normal",
                );
                let extra = usize::from(!m.call_detail.is_empty() && h >= 28);
                if extra > 0 {
                    p.inside(
                        r,
                        19,
                        format!("Tool target      {}", m.call_detail),
                        "normal",
                    );
                }
                p.inside(
                    r,
                    19 + extra,
                    format!("API cost         {}", cost_detail(m)),
                    "muted",
                );
                p.inside(
                    r,
                    20 + extra,
                    "Token count      Includes input, output and cached input",
                    "muted",
                );
                if m.tokens_partial {
                    p.inside(
                        r,
                        21 + extra,
                        "Token coverage   Partial transcript · shown as a lower bound",
                        "muted",
                    );
                } else if m.estimate_partial && m.cost.is_none() {
                    p.inside(
                        r,
                        21 + extra,
                        "Cost coverage    Partial usage/model history · shown as a lower bound",
                        "muted",
                    );
                }
                if h >= 27 {
                    let mr = 22 + extra;
                    p.inside(
                        r,
                        mr,
                        format!(
                            "LATEST ASSISTANT MESSAGE  {}",
                            m.message_at
                                .map(|t| format!("{} ago", duration(Some(now - t))))
                                .unwrap_or_default()
                        ),
                        "muted",
                    );
                    let lines = wrap_cells(
                        if m.last_message.is_empty() {
                            "Message unavailable"
                        } else {
                            &m.last_message
                        },
                        w - 4,
                    );
                    let available = 6.min(h.saturating_sub(mr + 2));
                    for (row, line) in lines.iter().take(available).enumerate() {
                        p.inside(
                            r,
                            mr + 1 + row,
                            if row == available - 1 && lines.len() > available {
                                clip(line, w - 5, false) + "…"
                            } else {
                                line.clone()
                            },
                            "normal",
                        );
                    }
                }
            }
        }
        if !self.naming.is_empty() {
            // A4P 핀 이름 쓰기 칸 (찾기 칸과 같은 모양)
            p.put(
                0,
                height - 2,
                format!("  📌 이름: {}▏", self.name_input),
                "selected",
                width,
            );
        } else if self.searching || !self.query.is_empty() {
            p.put(
                0,
                height - 2,
                format!(
                    "  / {}{}",
                    self.query,
                    if self.searching { "▏" } else { "" }
                ),
                "selected",
                width,
            );
        } else if !self.message.is_empty() {
            p.put(
                0,
                height - 2,
                format!("  {}", self.message),
                "blocked",
                width,
            );
        } else if !self.notice.is_empty() {
            p.put(0, height - 2, format!("  {}", self.notice), "accent", width);
        } else if let Some(i) = self.items.get(self.index()) {
            let a = &state.agents[*i];
            let m = state.metrics.get(&a.pane_id).unwrap_or(&empty);
            let detail = if !m.issue.is_empty() {
                &m.issue
            } else if state.errors.contains_key(&a.pane_id) {
                "Activity read unavailable"
            } else if !m.source.is_empty() {
                &m.source
            } else {
                "Herdr status"
            };
            let children = if m.subagents.is_empty() {
                String::new()
            } else {
                format!(
                    " · subagents {} · z details · s cards",
                    children_summary(&m.subagents)
                )
            };
            p.put(
                0,
                height - 2,
                format!("  {}{children} · {}  /  {detail}", a.name, a.workspace),
                "muted",
                width,
            );
        }
        // A4P: 핀 탭은 핀 안내, 다른 탭은 앞에 「0 핀」·뒤에 「p 핀 n 이름」. 화면이 좁으면 짧은 안내.
        let (full, short) = if self.on_pin_tab() {
            (
                "  1~9 그 세션으로   Enter 그 칸으로   Tab 탭   p 핀 풀기   n 이름   ⇧↑↓ 순서   Esc 닫기",
                "  1~9 그 세션  Tab 탭  p 풀기  n 이름  ⇧↑↓ 순서  Esc 닫기",
            )
        } else if self.page_count > 1 && !self.zoom {
            (
                "  0 핀   1~5 탭   ↑↓←→ 고르기   Enter 그 칸으로   PgUp/PgDn 쪽 넘기기   p 핀   n 이름   z 자세히   / 찾기   Esc 닫기",
                "  0 핀  1~5 탭  Enter 그 칸  PgUp/PgDn 쪽  p 핀  n 이름  Esc 닫기",
            )
        } else {
            (
                "  0 핀   1~5 탭   ↑↓←→ 고르기   Enter 그 칸으로   p 핀   n 이름   z 자세히   s 서브에이전트   / 찾기   r 새로고침   Esc 닫기",
                "  0 핀  1~5 탭  Enter 그 칸  p 핀  n 이름  / 찾기  Esc 닫기",
            )
        };
        let mut legend = if crate::model::width(full) <= width {
            full
        } else {
            short
        };
        if !self.naming.is_empty() {
            legend = "  이름을 쓰고 Enter 저장   비우고 Enter = 이름 지우기   Esc 취소";
        } else if self.searching {
            legend = "  글자를 치면 거르기   Enter 끝   Esc 지우기";
        } else if self.zoom && self.child_count > 0 {
            legend = "  PgUp/PgDn scroll subagents   ←→ agent   Enter open   z grid   / filter   Esc back";
        } else if self.subagents {
            legend = if self.scope.is_empty() {
                "  ↑↓←→ select   Enter open parent   z details   a this agent   / filter   s/Esc agents"
            } else {
                "  ↑↓←→ select   Enter open parent   z details   a all agents   / filter   s/Esc agents"
            };
        }
        p.put(0, height - 1, legend, "muted", width);
        p.commands
    }
}
