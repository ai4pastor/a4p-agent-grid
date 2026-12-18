# A4P 에이전트 상황판 (a4p-agent-grid)

herdr에서 키 하나로 **모든 에이전트를 카드로 한눈에** 보는 상황판입니다.
[jeffarese/herdr-agent-grid](https://github.com/jeffarese/herdr-agent-grid) v2.1.0(MIT)을 목회자 수강생용으로 고친 판입니다.

## 원본에서 바꾼 것

- **위쪽 색 탭**: `1` 전체 · `2` █ 입력 필요(빨강) · `3` █ 확인 안 함(노랑) · `4` ✓ 확인함(초록) · `5` ◐ 작업 중(파랑). 숫자 키나 클릭으로 바꿉니다. 입력 필요가 있으면 탭의 숫자가 빨간 막대로 표시됩니다.
- **카드 색**: 입력 필요·확인 안 함 카드는 제목줄 전체가 색 막대입니다. 확인함은 차분하게, 작업 중은 파랑(노랑과 헷갈리지 않게).
- **순서**: 입력 필요 → 작업 중 → 확인 안 함 → 확인함.
- **분류 기준**: [herdr-attention](https://github.com/ai4pastor/herdr-attention) 플러그인이 칸마다 써 둔 값(`att_state`)을 읽어서, 왼쪽 사이드바 색 표시와 똑같이 나눕니다. 그 플러그인이 없으면 herdr 상태로 짐작합니다(blocked = 입력 필요, working = 작업 중, done = 확인 안 함, idle = 확인함).
- 머리줄·탭·배지·아래 안내줄을 한국어로. 플러그인 이름을 `a4p-agent-grid`로 바꿔서 원본과 같이 깔려도 겹치지 않습니다.
- **📌 핀 탭**(`0`, 2.1.0-a4p.2): 고른 세션만 정한 순서·붙인 이름으로. 아래 「📌 핀」.

## 설치

필요한 것: macOS, herdr 0.9 이상. 설치할 때 미리 빌드한 실행 파일(애플 칩·인텔)을 받아 SHA-256으로 확인합니다. 이 맥에 Rust(cargo) 1.88 이상이 있으면 소스에서 빌드합니다.

```sh
herdr plugin install ai4pastor/a4p-agent-grid
```

단축키(`~/.config/herdr/config.toml`):

```toml
[[keys.command]]
key = "prefix+a"
type = "plugin_action"
command = "a4p-agent-grid.open"
description = "에이전트 상황판"
```

Ghostty에서 ⌥A 한 번으로 열려면 Ghostty 설정에 `keybind = alt+KeyA=text:\x1b[24~a` (herdr 접두키에 `f12`가 있을 때).

카드를 고르고 Enter를 누르면 그 칸으로 갑니다(그러면 herdr-attention이 "확인함"으로 바꿉니다). Esc·`q` = 닫기.
카드의 비용 숫자는 API 요금으로 환산한 추정치라 구독 요금제와는 무관합니다.

## 📌 핀

에이전트를 여러 프로젝트에 많이 띄우면, 색 탭은 상태에 따라 순서가 바뀌어서 "그 세션이 어디 있더라" 하고 찾게 됩니다.
핀 탭은 **내가 고른 세션만, 내가 정한 순서와 이름으로** 늘 같은 자리에 둡니다.

| 키 | 하는 일 |
| --- | --- |
| `0` | 📌 핀 탭 (맨 앞 탭). 탭 줄의 「0 📌 핀」을 눌러도 됩니다 |
| `Tab` · `Shift+Tab` | 탭을 차례로 돌기 (핀 → 전체 → 입력 필요 → 확인 안 함 → 확인함 → 작업 중) |
| 핀 탭에서 `1`~`9` | 그 번호의 세션으로 바로 갑니다(Enter와 같음 — 상황판이 닫히고 그 칸으로). 카드 번호 = 핀 순서 |
| `p` | 고른 카드를 핀하기 / 빼기 (어느 탭에서나). 새 핀은 맨 뒤에 붙습니다 |
| `n` | 이름 붙이기 (핀이 없으면 먼저 핀합니다). 한글로 쓰고 `Enter` 저장 · 비우고 `Enter` = 이름 지우기 · `Esc` = 그만두기 |
| 핀 탭에서 `Shift+↑` · `Shift+↓` | 핀 순서를 앞으로 · 뒤로 (`Shift+←` · `Shift+→`도 같음) |

- 핀 탭의 카드 제목은 붙인 이름(없으면 원래 제목)이고, 원래 제목은 둘째 줄에 흐리게 남습니다. 다른 탭에서도 핀한 카드는 제목에 📌가 붙습니다.
- 서브에이전트 카드는 핀할 수 없습니다.
- **저절로 빠짐**: 핀한 칸을 닫으면, 상황판이 새로 고칠 때 두 번 잇따라 그 칸이 안 보이면 핀이 빠집니다(herdr를 다시 켜는 동안 잠깐 비는 것은 세지 않습니다).
  같은 대화가 다른 칸으로 옮겨 가면 핀도 따라갑니다. 칸은 그대로인데 에이전트만 꺼졌으면 핀은 남고 카드만 안 보입니다.
- **사이드바 표시**: 핀한 칸에는 herdr 사이드바용 표시 `pin` = 「📌 이름」(이름이 없으면 「📌」)을 씁니다(출처 `user:a4p-pin`). 핀을 빼면 지웁니다.
  사이드바에 보이게 하려면 `~/.config/herdr/config.toml`의 사이드바 줄 구성에 `{ token = "$pin", bold = true }`를 넣습니다(한 줄에 토큰은 16개까지).
- **저장 파일**: `~/.local/state/herdr/plugins/a4p-agent-grid/pins.json` (herdr가 알려 주는 플러그인 상태 폴더 `$HERDR_PLUGIN_STATE_DIR`가 있으면 그 안).
  파일이 없거나 깨져 있으면 빈 목록으로 시작합니다. 상황판 창이 둘이어도 파일이 바뀌면 다시 읽습니다.

herdr 동작(단축키는 내 `config.toml`에서 묶습니다 — 예: ⌥P · ⌥⇧P):

| 동작 | 하는 일 |
| --- | --- |
| `a4p-agent-grid.open-pins` | 핀 탭으로 상황판 열기 (⌥P) |
| `a4p-agent-grid.pin-current` | 지금 보던 에이전트 칸을 핀하고, 핀 탭을 열어 바로 이름 쓰기 (⌥⇧P). 에이전트 칸이 아니면 핀 탭만 열고 알려 줍니다 |
| `a4p-agent-grid.pins-sync` | herdr를 다시 켠 뒤 등 — 핀한 칸의 사이드바 📌 표시를 다시 씁니다(칸 번호가 바뀐 대화는 따라갑니다. 핀을 빼지는 않습니다) |

```toml
[[keys.command]]
key = "alt+p"
type = "plugin_action"
command = "a4p-agent-grid.open-pins"
description = "📌 핀한 세션"

[[keys.command]]
key = "alt+shift+p"
type = "plugin_action"
command = "a4p-agent-grid.pin-current"
description = "📌 지금 칸 핀하기"
```

## 개발 메모

- 시험: `cargo test --workspace`. 화면을 일부러 바꿨으면 눈으로 확인한 뒤 `A4P_UPDATE_FRAMES=1 cargo test -p herdr-agent-grid --test regression`으로 화면 원본(`tests/fixtures/frames.json`)을 다시 만듭니다.
- 원본 새 버전 합치기: `git fetch upstream --tags` 후 `a4p` 브랜치에 합칩니다. 원본 저작권 표시(LICENSE)는 그대로 둡니다.

---

아래는 원본 설명(영어)입니다.

<p align="center">
  <img src="docs/media/hero.png" alt="herdr-agent-grid — Your agents. One command center." width="900">
</p>

<p align="center">
  <strong>A full-panel command center for the agents running in Herdr.</strong><br>
  Working agents first. Harness icons. Subagents. Latest messages. Clear API cost.
</p>

<p align="center">
  <a href="#get-started">Get started</a> ·
  <a href="docs/media/demo.mp4">Watch the 30-second demo</a> ·
  <a href="docs/metrics.md">Metric sources</a> ·
  <a href="benchmarks/README.md">Performance</a>
</p>

<p align="center">
  <img alt="Native Rust" src="https://img.shields.io/badge/native-Rust-fb923c?style=flat-square">
  <img alt="Herdr 0.9+" src="https://img.shields.io/badge/Herdr-0.9%2B-b39dff?style=flat-square">
  <img alt="macOS, Linux and Windows" src="https://img.shields.io/badge/macOS%20%7C%20Linux%20%7C%20Windows-supported-34d399?style=flat-square">
  <img alt="MIT License" src="https://img.shields.io/badge/license-MIT-9da5ba?style=flat-square">
</p>

![Agent Grid with synthetic agents, orange working cards and green completed cards](docs/media/preview.gif)

*All demo agents, messages and costs are synthetic. The video renders the same
TUI draw commands as the plugin, with scripted updates and navigation.*

## See the whole team

Trigger one panel to see agents across every workspace in your current Herdr
session. Each card tells you what the agent is doing, what it said most
recently, how long it has been running, and its token usage and API cost.
Select a card and press Enter to jump straight to its terminal.

| At a glance | In the panel |
| --- | --- |
| **Active work first** | A prominent `ACTIVE / TOTAL` count shows working agents across the inventory. Stable ordering puts working agents first. |
| **A readable visual language** | Orange for working, green for done, explicit text labels for every state. Small violet, cyan and amber cores indicate thinking, writing and tool activity. |
| **Harness + model** | A harness icon followed by `Model@Effort`, with model versions preserved. |
| **Delegated work** | Parent cards fill their spare rows with children, working first, with separate working/total counts. Child rows show name, `Model@Effort`, API cost and time. Press `z`, then PgUp/PgDn, to reach every child. |
| **Subagent cards** | Press `s` to see the selected agent's subagents as full cards, with the same status, model, latest call, message, time, cost and trail. `a` switches between that agent and every agent's subagents; Enter focuses the parent's pane. |
| **The latest update** | Recent tool call, call age, assistant message and a compact tool trail. Expand with `z` for message context and the tool’s file target or description. |
| **Honest costs** | Reported API totals take precedence. Estimates show `~`; partial coverage shows `≥`; missing data stays unavailable. |
| **Keyboard flow** | Arrows, Vim keys, Tab, filtering, pagination and mouse selection. Responsive cards with a persistent key legend. |
| **Clear selection** | A double border and filled `SELECTED` title bar make arrow navigation easy to follow, while preserving status colors. |

The visual direction builds on [agent-swarm](https://github.com/jeffarese/agent-swarm).
Phase animation indicates observed activity; it is not a throughput chart.

## Get started

Built in **Rust**. Requires Herdr 0.9+ on macOS 11+, Linux with glibc 2.35+,
or Windows 10 (1803+) and 11. Native releases support Apple Silicon, Intel Macs,
and Linux and Windows on x86_64/ARM64. **No compiler is needed for release bundles.**

Download the archive for your platform from [Releases](https://github.com/jeffarese/herdr-agent-grid/releases/latest),
extract it somewhere permanent, and run `./install.sh --open` inside it. On
Windows, run `powershell -ExecutionPolicy Bypass -File install.ps1 --open`.
Checksums are published in `SHA256SUMS`.

Herdr's [GitHub plugin installer](https://herdr.dev/docs/cli-reference/#plugins)
also runs the manifest build hook to prepare the native executable:

```sh
herdr plugin install jeffarese/herdr-agent-grid --ref v2.1.0
herdr plugin action invoke herdr-agent-grid.open
```

Use the release/source installer above to add keyboard shortcuts automatically.
Herdr refuses to replace a locally linked plugin through GitHub install; update
that checkout with `git pull --ff-only && ./install.sh` instead.

Or build from source in a Herdr terminal (Rust 1.88+):

```sh
git clone https://github.com/jeffarese/herdr-agent-grid.git
cd herdr-agent-grid
./install.sh --open
```

On Windows, use PowerShell; building needs Rust with the MSVC build tools:

```powershell
git clone https://github.com/jeffarese/herdr-agent-grid.git
cd herdr-agent-grid
powershell -ExecutionPolicy Bypass -File install.ps1 --open
```

The installer links the plugin, backs up your configuration, adds **Cmd+G**,
**prefix then A**, and **Ctrl+Alt+G**, and reloads Herdr. Re-running it is
idempotent. Existing `herdr-grid.open` bindings migrate to
`herdr-agent-grid.open`, preserving your custom keys and comments.

Use `--config /path/to/config.toml` for a custom configuration; the default is
`~/.config/herdr/config.toml`, or `%APPDATA%\herdr\config.toml` on Windows. For an
existing source installation, run `git pull --ff-only && ./install.sh` (or
`install.ps1`). The plugin ID and shortcuts stay the same. Without a Rust
toolchain, the source installer downloads the matching version’s native binary
and verifies its checksum.

Windows support follows Herdr's
[Windows plugin support](https://herdr.dev/docs/windows-beta/), which Herdr
marks as preview. On Windows the grid talks to Herdr through its CLI
(`HERDR_BIN_PATH`) rather than the named pipe, and reads Claude and Codex
sessions from `%USERPROFILE%`.

<details>
<summary>Manual installation and upgrading from herdr-grid</summary>

```sh
herdr plugin link "$PWD" --enabled
herdr plugin action invoke herdr-agent-grid.open
```

For a manual upgrade, change any old shortcut command from `herdr-grid.open`
to `herdr-agent-grid.open`, then run `herdr server reload-config`.

To remove the plugin, run `herdr plugin unlink herdr-agent-grid`, remove its
`[[keys.command]]` shortcut block, and reload the configuration.

</details>

## Make it yours

Harness logos use an existing **Herdr Agent Icons Max** font when available.
Unicode and ASCII fallbacks work without it. The plugin does not install
fonts or change your terminal settings.

```sh
bin/herdr-agent-grid --demo                     # Try the panel without Herdr
bin/herdr-agent-grid --demo --icons unicode     # Portable harness marks
bin/herdr-agent-grid --demo --icons ascii --no-motion
```

| Setting | Values |
| --- | --- |
| `HERDR_AGENT_GRID_ICONS` | `auto` (default), `font`, `unicode`, `ascii` |
| `HERDR_AGENT_GRID_MOTION` | `on` (default), `off` |
| `HERDR_AGENT_GRID_THEME` | `light` for darker accents on a light terminal |
| `HERDR_AGENT_GRID_CLAUDE_DIRS` | Additional Claude config roots, separated by `:` (`;` on Windows) |

Legacy `HERDR_GRID_*` settings remain supported. `font` mode is useful when
viewing through a terminal with the icon font while the plugin runs remotely.
Colors inherit your terminal background; textual status labels remain visible
on terminals without color support.

## Controls

| Input | Action |
| --- | --- |
| Arrows or `h/j/k/l` | Select a card |
| Tab / Shift+Tab | Next / previous agent |
| Enter or click card | Focus the agent and close the panel |
| `z` | Expand or collapse details |
| `s` | Show the selected agent's subagents as cards, or go back |
| `a` | In subagent cards: this agent's subagents or all agents' |
| `/` | Filter by name, task, workspace, status or tool |
| PgUp / PgDn or `[` / `]` | Change page; scroll subagents in expanded details |
| Click Hide completed/stale or `d` | Hide/show completed and idle agents and subagents |
| `r` | Refresh now |
| Escape / `q` | Exit details, clear a filter, leave subagent cards, or close |
| Ctrl+C | Close immediately |

In demo mode, Enter/click opens details. Cards paginate when the terminal
cannot fit every agent legibly. In expanded details with subagents,
PgUp/PgDn and `[`/`]` scroll the child list; left/right select another parent.

## Fast enough to stay out of your way

Inventory refreshes about every 750 ms on a background thread. Transcript
reads are incremental; terminal reads are skipped when a matched transcript
already supplies the tool call. Animation runs at most 10 fps and stops for
settled agents and compact cards. Unchanged snapshots, fleet totals, filtered
inventories, layouts and terminal rows are reused. Faster panes publish tool
updates immediately even while another pane is still being read.

The Rust benchmark harness measures rendering, navigation, transcript reads,
and full application startup and input response through a real terminal. All
workloads use synthetic sessions, with raw timing samples and source hashes.

[Measurements and methodology](benchmarks/README.md).

## Where the numbers come from

Herdr supplies agent lifecycle status. Claude and Codex metrics come from
local logs matched by the agent's **exact session ID or path**. Other harnesses
still get status cards; transcript-specific fields may be unavailable.

Estimated costs use bundled model rates and observed token usage. They are
API-equivalent token costs, not subscription charges or invoices. Reported
zero is a valid value. Unknown models and missing usage display `Unavailable`.

The overview deduplicates shared sessions and shows coverage. Expanded details
explain the source and partial coverage. Latest-message previews exclude
reasoning, user prompts, tool output and Claude sidechains.

Claude subagents come from the matched parent's subagent logs; Codex children
use explicit parent thread IDs. Child costs use the same `~`, `≥` and `—`
labels. Token-based estimates include discovered subagents in card and overview
costs, with an own/subagent/combined breakdown. Reported parent totals are kept
separate from child costs because their inclusion is unverified; these totals
are marked partial when children exist. Missing child effort shows `?`.
Completed child timers stop when completion is reported. Tiles use their available space for multiple
children; compact tiles show the visible range. Expanded details put children
first and scroll when needed, with a persistent row range and key hint.
Working children are orange and completed children green; unreported status
stays unknown. [See a nine-child synthetic example](docs/media/subagents.png).

[Read the full metrics and pricing notes](docs/metrics.md).

## Develop and verify

```sh
cargo fmt --all --check
cargo clippy --workspace --locked --all-targets -- -D warnings
cargo test --workspace --locked
cargo build --release --locked --workspace
target/release/herdr-agent-grid --demo --render --width 140 --height 38
target/release/herdr-agent-grid --doctor
target/release/herdr-agent-grid --list
```

Application code lives in `src/`; Rust development tools live in `tools/`.
The workspace requires Rust 1.88 or newer. Tests cover provider accounting,
streaming and lifecycle events, exact session discovery, file rotation, partial
reads, rendering fixtures, real terminal interaction and safe configuration updates.
CI runs on macOS, Linux and Windows, each on ARM64 and x86_64. Windows CI also
smoke-tests `install.ps1` and loads the plugin in Herdr. Real-terminal (PTY)
tests and benchmarks run on macOS and Linux.

```sh
cargo xtask package --target aarch64-apple-darwin
cargo run --release --locked -p grid-tools --bin xtask -- bench
cargo xtask media
```

Media export uses the production renderer and authored synthetic fixtures.
System fonts are needed for still images; ffmpeg encodes video and GIF files.
See [release instructions](docs/release.md) and [launch copy](docs/launch.md).

[MIT licensed](LICENSE) · Built for [Herdr](https://herdr.dev)
