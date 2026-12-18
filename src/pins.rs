//! A4P 핀 — 여러 세션 가운데 자주 가는 것을 사용자가 정한 순서·붙인 이름으로 모아 둔다.
//!
//! 저장 파일 `pins.json` 자리(앞의 것이 있으면 그것):
//! `A4P_GRID_PINS_FILE`(시험용) → `$HERDR_PLUGIN_STATE_DIR/pins.json`
//! → `~/.local/state/herdr/plugins/<플러그인 이름>/pins.json`.
//! 파일이 없거나 깨져 있으면 빈 목록으로 시작한다(상황판이 죽지 않게).
use crate::model::Agent;
use serde::{Deserialize, Serialize};
use std::{
    collections::{HashMap, HashSet},
    env, fs,
    path::{Path, PathBuf},
    time::SystemTime,
};

/// 사이드바 표시를 쓸 때의 출처 이름과 토큰 이름 (`$pin`)
pub const SOURCE: &str = "user:a4p-pin";
pub const TOKEN: &str = "pin";
/// 이름은 이 글자 수까지
pub const NAME_MAX: usize = 40;
/// 핀한 칸이 새로 고침에서 이만큼 잇따라 안 보이면 뺀다 (herdr를 다시 켜는 동안 잠깐 비는 것 대비)
const MISSING_LIMIT: u32 = 2;

#[derive(Clone, Debug, Default, PartialEq, Deserialize, Serialize)]
#[serde(default)]
pub struct Pin {
    pub pane_id: String,
    pub name: String,
    pub session_ref: String,
    pub title: String,
}
impl Pin {
    /// 카드에 보일 이름: 붙인 이름, 없으면 원래 이름
    pub fn label<'a>(&'a self, fallback: &'a str) -> &'a str {
        if self.name.is_empty() {
            fallback
        } else {
            &self.name
        }
    }
    /// 사이드바 `pin` 토큰 값: 「📌 이름」, 이름이 없으면 「📌」
    pub fn token(&self) -> String {
        if self.name.is_empty() {
            "📌".into()
        } else {
            format!("📌 {}", self.name)
        }
    }
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct PinFile {
    pins: Vec<Pin>,
}

/// 사이드바 표시 바꿀 일: (칸, Some(값)) = 쓰기, (칸, None) = 지우기
pub type TokenChange = (String, Option<String>);

/// 새로 고침 결과를 핀에 맞춘 것
#[derive(Debug, Default)]
pub struct Reconcile {
    /// 핀 목록이 바뀌어 저장해야 한다
    pub changed: bool,
    pub tokens: Vec<TokenChange>,
    pub removed: Vec<Pin>,
}

#[derive(Default)]
pub struct PinStore {
    /// 없으면 저장하지 않는다(--demo)
    pub path: Option<PathBuf>,
    pub pins: Vec<Pin>,
    /// 핀이 바뀔 때마다 올라간다 — 화면 배치를 다시 계산하는 열쇠
    pub revision: u64,
    stamp: Option<(SystemTime, u64)>,
    missing: HashMap<String, u32>,
}

/// 핀 파일 자리. `--demo`에서는 시험용 `A4P_GRID_PINS_FILE`만 쓴다(가짜 칸이 진짜 핀에 섞이지 않게).
pub fn path_for(demo: bool) -> Option<PathBuf> {
    if let Some(p) = env::var_os("A4P_GRID_PINS_FILE").filter(|p| !p.is_empty()) {
        return Some(p.into());
    }
    if demo {
        return None;
    }
    if let Some(dir) = env::var_os("HERDR_PLUGIN_STATE_DIR").filter(|p| !p.is_empty()) {
        return Some(PathBuf::from(dir).join("pins.json"));
    }
    let home = env::var_os("HOME")
        .or_else(|| env::var_os("USERPROFILE"))
        .filter(|p| !p.is_empty())?;
    let id = env::var("HERDR_PLUGIN_ID")
        .ok()
        .filter(|s| !s.is_empty() && !s.contains(['/', '\\']) && s != "." && s != "..")
        .unwrap_or_else(|| "a4p-agent-grid".into());
    Some(
        PathBuf::from(home)
            .join(".local/state/herdr/plugins")
            .join(id)
            .join("pins.json"),
    )
}

/// 서브에이전트 카드(`칸#자식`)는 핀할 수 없다
pub fn pinnable(pane_id: &str) -> bool {
    !pane_id.is_empty() && !pane_id.contains('#')
}

/// 이름 다듬기: 제어 문자 빼고, 앞뒤 빈칸 빼고, NAME_MAX 글자까지
pub fn clean_name(text: &str) -> String {
    let text: String = text.chars().filter(|c| !c.is_control()).collect();
    text.trim()
        .chars()
        .take(NAME_MAX)
        .collect::<String>()
        .trim_end()
        .to_owned()
}

/// pin-current가 쓸 "지금 보던 칸": herdr가 넘겨준 호출 맥락(`focused_pane_id`) → 스냅숏의 `focused_pane_id`
pub fn focused_pane(context_json: Option<&str>, snapshot: &serde_json::Value) -> String {
    let from_context = context_json
        .and_then(|s| serde_json::from_str::<serde_json::Value>(s).ok())
        .and_then(|v| v["focused_pane_id"].as_str().map(str::to_owned))
        .filter(|s| !s.is_empty());
    from_context
        .or_else(|| snapshot["focused_pane_id"].as_str().map(str::to_owned))
        .unwrap_or_default()
}

fn read(path: &Path) -> Vec<Pin> {
    let Ok(data) = fs::read(path) else {
        return vec![];
    };
    let Ok(file) = serde_json::from_slice::<PinFile>(&data) else {
        return vec![];
    };
    let mut seen = HashSet::new();
    file.pins
        .into_iter()
        .filter(|p| pinnable(&p.pane_id) && seen.insert(p.pane_id.clone()))
        .map(|mut p| {
            p.name = clean_name(&p.name);
            p
        })
        .collect()
}

fn stamp(path: &Path) -> Option<(SystemTime, u64)> {
    let m = fs::metadata(path).ok()?;
    Some((m.modified().ok()?, m.len()))
}

impl PinStore {
    pub fn open(path: Option<PathBuf>) -> Self {
        let mut store = Self {
            path,
            ..Self::default()
        };
        store.reload();
        store
    }
    fn reload(&mut self) {
        if let Some(path) = &self.path {
            self.stamp = stamp(path);
            self.pins = read(path);
        }
        let pinned: HashSet<_> = self.pins.iter().map(|p| p.pane_id.clone()).collect();
        self.missing.retain(|p, _| pinned.contains(p));
        self.revision += 1;
    }
    /// 다른 창(pin-current·또 하나의 상황판)이 파일을 바꿨으면 다시 읽는다
    pub fn reload_if_changed(&mut self) -> bool {
        let Some(path) = &self.path else {
            return false;
        };
        if stamp(path) == self.stamp {
            return false;
        }
        self.reload();
        true
    }
    /// 임시 파일에 쓴 뒤 이름을 바꿔 한 번에 갈아 끼운다(쓰다 멈춰도 반쪽 파일이 남지 않게)
    pub fn save(&mut self) -> Result<(), String> {
        self.revision += 1;
        let Some(path) = self.path.clone() else {
            return Ok(());
        };
        if let Some(dir) = path.parent().filter(|d| !d.as_os_str().is_empty()) {
            fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        }
        let mut data =
            serde_json::to_vec_pretty(&serde_json::json!({"version":1,"pins":self.pins})).unwrap();
        data.push(b'\n');
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| "pins.json".into());
        let temp = path.with_file_name(format!(".{name}.{}.tmp", std::process::id()));
        fs::write(&temp, data).map_err(|e| format!("{}: {e}", temp.display()))?;
        if let Err(e) = fs::rename(&temp, &path) {
            let _ = fs::remove_file(&temp);
            return Err(format!("{}: {e}", path.display()));
        }
        self.stamp = stamp(&path);
        Ok(())
    }
    pub fn position(&self, pane: &str) -> Option<usize> {
        self.pins.iter().position(|p| p.pane_id == pane)
    }
    pub fn get(&self, pane: &str) -> Option<&Pin> {
        self.pins.iter().find(|p| p.pane_id == pane)
    }
    /// 맨 뒤에 핀을 붙인다. 새로 붙였으면 true
    pub fn pin(&mut self, agent: &Agent) -> bool {
        if !pinnable(&agent.pane_id) || self.position(&agent.pane_id).is_some() {
            return false;
        }
        self.pins.push(Pin {
            pane_id: agent.pane_id.clone(),
            name: String::new(),
            session_ref: agent.session_ref.clone(),
            title: agent.title.clone(),
        });
        true
    }
    pub fn unpin(&mut self, pane: &str) -> Option<Pin> {
        let i = self.position(pane)?;
        self.missing.remove(pane);
        Some(self.pins.remove(i))
    }
    /// 붙였으면 Some(true), 뗐으면 Some(false), 핀할 수 없는 카드면 None
    pub fn toggle(&mut self, agent: &Agent) -> Option<bool> {
        if self.unpin(&agent.pane_id).is_some() {
            Some(false)
        } else if self.pin(agent) {
            Some(true)
        } else {
            None
        }
    }
    /// 이름 붙이기(빈 이름 = 이름 지우기). 핀이 없으면 false
    pub fn rename(&mut self, pane: &str, name: &str) -> bool {
        let name = clean_name(name);
        match self.pins.iter_mut().find(|p| p.pane_id == pane) {
            Some(pin) => {
                pin.name = name;
                true
            }
            None => false,
        }
    }
    /// 순서 옮기기(-1 = 앞으로, +1 = 뒤로). 움직였으면 true
    pub fn move_by(&mut self, pane: &str, delta: isize) -> bool {
        let Some(from) = self.position(pane) else {
            return false;
        };
        let to = (from as isize + delta).clamp(0, self.pins.len() as isize - 1) as usize;
        if to == from {
            return false;
        }
        let pin = self.pins.remove(from);
        self.pins.insert(to, pin);
        true
    }
    /// 새 스냅숏에 핀을 맞춘다.
    /// - 칸에 에이전트가 있으면 제목·세션 번호를 새것으로.
    /// - 칸에 에이전트가 없는데 같은 세션이 다른 칸에 있으면 그 칸으로 옮긴다.
    /// - 칸은 있는데 에이전트만 없으면 그대로 둔다(화면에는 안 보임).
    /// - 칸 자체가 없으면 `prune`일 때만, 잇따라 MISSING_LIMIT번 없을 때 뺀다.
    ///
    /// 스냅숏이 비어 있으면(칸도 에이전트도 없음) 아무것도 하지 않는다 — herdr를 다시 켜는 중일 수 있다.
    pub fn reconcile(
        &mut self,
        agents: &[Agent],
        panes: &HashSet<String>,
        prune: bool,
    ) -> Reconcile {
        let mut result = Reconcile::default();
        if agents.is_empty() && panes.is_empty() {
            return result;
        }
        let live: HashMap<&str, &Agent> = agents.iter().map(|a| (a.pane_id.as_str(), a)).collect();
        let mut pinned: HashSet<String> = self.pins.iter().map(|p| p.pane_id.clone()).collect();
        let mut keep = Vec::with_capacity(self.pins.len());
        for mut pin in std::mem::take(&mut self.pins) {
            if let Some(agent) = live.get(pin.pane_id.as_str()) {
                self.missing.remove(&pin.pane_id);
                result.changed |= refresh(&mut pin, agent);
                keep.push(pin);
                continue;
            }
            let moved = (!pin.session_ref.is_empty())
                .then(|| {
                    agents
                        .iter()
                        .find(|a| a.session_ref == pin.session_ref && !pinned.contains(&a.pane_id))
                })
                .flatten();
            if let Some(agent) = moved {
                let old = std::mem::replace(&mut pin.pane_id, agent.pane_id.clone());
                self.missing.remove(&old);
                pinned.remove(&old);
                pinned.insert(pin.pane_id.clone());
                refresh(&mut pin, agent);
                if panes.contains(&old) {
                    result.tokens.push((old, None));
                }
                result.tokens.push((pin.pane_id.clone(), Some(pin.token())));
                result.changed = true;
                keep.push(pin);
                continue;
            }
            if panes.contains(&pin.pane_id) {
                self.missing.remove(&pin.pane_id);
                keep.push(pin);
                continue;
            }
            if !prune {
                keep.push(pin);
                continue;
            }
            let count = self.missing.entry(pin.pane_id.clone()).or_default();
            *count += 1;
            if *count >= MISSING_LIMIT {
                self.missing.remove(&pin.pane_id);
                result.removed.push(pin);
                result.changed = true;
            } else {
                keep.push(pin);
            }
        }
        self.pins = keep;
        result
    }
}

/// 살아 있는 에이전트에서 제목·세션 번호를 새로 받는다. 바뀌었으면 true
fn refresh(pin: &mut Pin, agent: &Agent) -> bool {
    let mut changed = false;
    if !agent.title.is_empty() && pin.title != agent.title {
        pin.title = agent.title.clone();
        changed = true;
    }
    if !agent.session_ref.is_empty() && pin.session_ref != agent.session_ref {
        pin.session_ref = agent.session_ref.clone();
        changed = true;
    }
    changed
}

#[cfg(test)]
mod tests {
    use super::*;

    fn agent(pane: &str, session: &str) -> Agent {
        Agent {
            pane_id: pane.into(),
            session_ref: session.into(),
            title: format!("{pane} 제목"),
            name: "claude".into(),
            ..Agent::default()
        }
    }
    fn panes(ids: &[&str]) -> HashSet<String> {
        ids.iter().map(|s| s.to_string()).collect()
    }
    fn ids(store: &PinStore) -> Vec<&str> {
        store.pins.iter().map(|p| p.pane_id.as_str()).collect()
    }

    #[test]
    fn save_and_load_roundtrip_keeps_order_names_and_hangul() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("deep/pins.json");
        let mut store = PinStore::open(Some(path.clone()));
        assert!(store.pins.is_empty());
        for (pane, session) in [("w4:p1C", "s1"), ("w1:p2", "s2"), ("w2:p3", "")] {
            assert!(store.pin(&agent(pane, session)));
        }
        assert!(store.rename("w1:p2", "  홈페이지 갈래  "));
        store.save().unwrap();
        let again = PinStore::open(Some(path.clone()));
        assert_eq!(ids(&again), ["w4:p1C", "w1:p2", "w2:p3"]);
        assert_eq!(again.get("w1:p2").unwrap().name, "홈페이지 갈래");
        assert_eq!(again.get("w4:p1C").unwrap().session_ref, "s1");
        assert_eq!(again.get("w4:p1C").unwrap().title, "w4:p1C 제목");
        let raw: serde_json::Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        assert_eq!(raw["version"], 1);
        assert_eq!(raw["pins"][1]["name"], "홈페이지 갈래");
        // 임시 파일이 남지 않는다
        let leftovers: Vec<_> = fs::read_dir(path.parent().unwrap())
            .unwrap()
            .flatten()
            .filter(|e| e.file_name().to_string_lossy().ends_with(".tmp"))
            .collect();
        assert!(leftovers.is_empty());
    }

    #[test]
    fn toggle_rename_and_reorder() {
        let mut store = PinStore::open(None);
        let a = agent("w1:p1", "s1");
        let b = agent("w1:p2", "s2");
        let c = agent("w1:p3", "s3");
        assert_eq!(store.toggle(&a), Some(true));
        assert_eq!(store.toggle(&b), Some(true));
        assert_eq!(store.toggle(&c), Some(true));
        assert_eq!(store.toggle(&b), Some(false));
        assert_eq!(ids(&store), ["w1:p1", "w1:p3"]);
        assert_eq!(store.toggle(&agent("w1:p1#child", "")), None);
        assert!(!store.rename("w9:p9", "없음"));
        assert!(store.rename("w1:p3", "설교\u{7} 준비"));
        assert_eq!(store.get("w1:p3").unwrap().name, "설교 준비");
        assert_eq!(store.get("w1:p3").unwrap().token(), "📌 설교 준비");
        assert!(store.rename("w1:p3", "   "));
        assert_eq!(store.get("w1:p3").unwrap().name, "");
        assert_eq!(store.get("w1:p3").unwrap().token(), "📌");
        assert_eq!(clean_name(&"가".repeat(60)).chars().count(), NAME_MAX);
        store.toggle(&b);
        // [p1, p3, p2]
        assert!(store.move_by("w1:p2", -1));
        assert_eq!(ids(&store), ["w1:p1", "w1:p2", "w1:p3"]);
        assert!(store.move_by("w1:p1", 1));
        assert_eq!(ids(&store), ["w1:p2", "w1:p1", "w1:p3"]);
        assert!(!store.move_by("w1:p3", 1));
        assert!(!store.move_by("w1:p2", -5));
        assert!(!store.move_by("w9:p9", 1));
    }

    #[test]
    fn reconcile_retargets_by_session_and_refreshes_titles() {
        let mut store = PinStore::open(None);
        store.pin(&agent("w1:p1", "s1"));
        store.pin(&agent("w1:p2", "s2"));
        store.rename("w1:p1", "강의");
        // p1의 세션이 p7로 옮겨 갔고 p1 칸은 아직 있다(에이전트만 없음)
        let mut moved = agent("w1:p7", "s1");
        moved.title = "새 제목".into();
        let r = store.reconcile(
            &[moved, agent("w1:p2", "s2")],
            &panes(&["w1:p1", "w1:p2", "w1:p7"]),
            true,
        );
        assert!(r.changed);
        assert_eq!(ids(&store), ["w1:p7", "w1:p2"]);
        assert_eq!(store.pins[0].name, "강의");
        assert_eq!(store.pins[0].title, "새 제목");
        assert_eq!(
            r.tokens,
            [
                ("w1:p1".to_string(), None),
                ("w1:p7".to_string(), Some("📌 강의".to_string()))
            ]
        );
        // 같은 세션이 이미 핀한 칸이면 옮기지 않는다
        let mut store = PinStore::open(None);
        store.pin(&agent("w1:p1", "s1"));
        store.pin(&agent("w1:p2", "s1"));
        let r = store.reconcile(&[agent("w1:p2", "s1")], &panes(&["w1:p1", "w1:p2"]), true);
        assert!(!r.changed);
        assert_eq!(ids(&store), ["w1:p1", "w1:p2"]);
    }

    #[test]
    fn reconcile_prunes_only_after_two_missing_refreshes_of_a_real_snapshot() {
        let mut store = PinStore::open(None);
        store.pin(&agent("w1:p1", "s1"));
        store.pin(&agent("w1:p2", "s2"));
        store.pin(&agent("w1:p3", ""));
        let live = [agent("w1:p2", "s2")];
        let all = panes(&["w1:p2", "w1:p3"]);
        // 빈 스냅숏(herdr 재시작 중)은 세지 않는다
        for _ in 0..3 {
            assert!(!store.reconcile(&[], &HashSet::new(), true).changed);
        }
        // 첫 번째: 아직 둔다. p3은 칸이 있으니(에이전트 없음) 계속 둔다
        let r = store.reconcile(&live, &all, true);
        assert!(!r.changed);
        assert_eq!(ids(&store), ["w1:p1", "w1:p2", "w1:p3"]);
        // 사이에 p1이 다시 보이면 처음부터 센다
        store.reconcile(&[agent("w1:p1", "s1"), agent("w1:p2", "s2")], &all, true);
        store.reconcile(&live, &all, true);
        assert_eq!(ids(&store), ["w1:p1", "w1:p2", "w1:p3"]);
        // prune 아님(pins-sync)이면 빼지 않는다
        store.reconcile(&live, &all, false);
        assert_eq!(ids(&store), ["w1:p1", "w1:p2", "w1:p3"]);
        // 잇따라 두 번째: 뺀다
        let r = store.reconcile(&live, &all, true);
        assert!(r.changed);
        assert_eq!(r.removed.len(), 1);
        assert_eq!(r.removed[0].pane_id, "w1:p1");
        assert!(r.tokens.is_empty());
        assert_eq!(ids(&store), ["w1:p2", "w1:p3"]);
    }

    #[test]
    fn corrupt_or_odd_files_become_an_empty_or_clean_list() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("pins.json");
        for text in ["", "not json", "[]", "{\"pins\":7}", "{\"pins\":[1,2]}"] {
            fs::write(&path, text).unwrap();
            assert!(PinStore::open(Some(path.clone())).pins.is_empty(), "{text}");
        }
        fs::write(
            &path,
            r#"{"version":9,"pins":[{"pane_id":"w1:p1","name":"하나","extra":true},{"pane_id":"w1:p1"},{"pane_id":""},{"pane_id":"w1:p1#c"},{"pane_id":"w1:p2"}]}"#,
        )
        .unwrap();
        let store = PinStore::open(Some(path.clone()));
        assert_eq!(ids(&store), ["w1:p1", "w1:p2"]);
        assert_eq!(store.pins[0].name, "하나");
        assert!(
            PinStore::open(Some(dir.path().join("missing.json")))
                .pins
                .is_empty()
        );
    }

    #[test]
    fn another_writer_is_noticed() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("pins.json");
        let mut first = PinStore::open(Some(path.clone()));
        assert!(!first.reload_if_changed());
        let mut second = PinStore::open(Some(path.clone()));
        second.pin(&agent("w1:p1", "s1"));
        second.save().unwrap();
        let before = first.revision;
        assert!(first.reload_if_changed());
        assert!(first.revision > before);
        assert_eq!(ids(&first), ["w1:p1"]);
        assert!(!first.reload_if_changed());
    }

    #[test]
    fn focused_pane_prefers_the_invocation_context() {
        let snapshot = serde_json::json!({"focused_pane_id":"w1:p9"});
        assert_eq!(
            focused_pane(Some(r#"{"focused_pane_id":"w4:p1C"}"#), &snapshot),
            "w4:p1C"
        );
        assert_eq!(focused_pane(Some("{bad"), &snapshot), "w1:p9");
        assert_eq!(
            focused_pane(Some(r#"{"focused_pane_id":""}"#), &snapshot),
            "w1:p9"
        );
        assert_eq!(focused_pane(None, &serde_json::json!({})), "");
    }
}
