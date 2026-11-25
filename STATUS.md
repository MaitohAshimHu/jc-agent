# jc-agent Status

`jc-agent` is the canonical project, Cargo package, and CLI binary name. The repository naming audit updated `AGENTS.md` and verified the name in `Cargo.toml`, `Cargo.lock`, and `PLAN.md`.

## Phase 3 Progress

- Completed Step 15. Linux API key storage now uses the desktop Secret Service with an encrypted D-Bus session. Enter credentials saved by the former kernel-keyring backend again with `jc-agent model edit`. No reboot was performed.
- Added `jc-agent doctor` for SQLite integrity, Secret Service write/read/delete, Node.js version, Ghidra and Java paths, and configured MCP executable status. The MCP check inspects configuration without launching servers. The TUI approval response now uses `pending.take_if(...)`.
- Implemented the Step 18 installer and verified that the release binary runs via `PATH` from a separate directory using a temporary install destination.
- `cargo check --offline` and `cargo clippy --offline --all-targets` passed without warnings. All 17 tests passed. Doctor passed with an isolated database and the desktop Secret Service. It detected Node.js v26.12.0, Ghidra at `/opt/ghidra`, and Java at `/usr/bin/java`.
- Created `install.sh` and `src/cli/doctor.rs`. Modified `Cargo.toml`, `Cargo.lock`, `README.md`, `PLAN.md`, `STATUS.md`, `src/cli/mcp_wizard.rs`, `src/cli/mod.rs`, `src/main.rs`, `src/storage/db.rs`, `src/storage/secrets.rs`, and `src/tui/mod.rs`.

## Step 16 Complete — Skills and Custom System Prompts

- Added SQLite skill storage, interactive `skill add`, `edit`, `delete`, `list`, and `activate`, and templates for general coding and defensive security review.
- Plain and TUI chats load the nearest Git root's `AGENTS.md` unless `--no-project-context` is passed. Ctrl+S cycles the session skill between replies. Requests prepend the current instructions while conversation history remains intact.
- Rechecked Step 15 with the desktop Secret Service and an isolated database. SQLite and Secret Service passed, and doctor found Node.js, Ghidra, and Java. Reboot persistence and live provider acceptance remain unverified.
- Cargo check and Clippy passed without warnings, all 19 tests passed, and a pseudo-terminal test verified interactive skill creation and listing.
- Created `src/cli/skill_wizard.rs`. Modified `src/storage/db.rs`, `src/cli/mod.rs`, `src/main.rs`, `src/agent/mod.rs`, `src/agent/repl.rs`, `src/tui/mod.rs`, `src/tui/app.rs`, `README.md`, `PLAN.md`, and `STATUS.md`.

## Step 17 Complete — Session Persistence and Provider Failover

- Both chat modes save ordered messages in SQLite after completed replies and tool rounds. `chat --resume` opens a session picker, and `chat --resume=<ID>` opens a saved chat directly. Resume restores provider request history, including structured tool calls and matching results. Concurrent updates to a saved chat are detected before replacing its history.
- HTTP 429, HTTP 5xx, and request timeouts trigger retries in model alias order. The request deadline is 120 seconds. Failover retains the current MCP manager and conversation. The TUI removes any partial reply from the failed attempt and reports the model switch.
- `cargo check --offline` and `cargo clippy --offline --all-targets` passed without warnings. All 21 tests passed with loopback networking enabled. The mock 429 test verified the model switch and identical request history. A separate two-process plain CLI smoke test verified save and resume under the same SQLite session ID. Live provider failover and interactive TUI resume remain unverified.
- Modified `src/storage/db.rs`, `src/cli/mod.rs`, `src/main.rs`, `src/agent/mod.rs`, `src/agent/repl.rs`, `src/llm/client.rs`, `src/tui/mod.rs`, `src/tui/app.rs`, `README.md`, `PLAN.md`, and `STATUS.md`.

## Step 18 — Global Install Verified, Live Acceptance Pending

- Ran `install.sh` with its default destination. From `/tmp`, `jc-agent` resolved on `PATH` to `~/.local/bin/jc-agent` and reported version 0.1.0.
- The installed binary passed SQLite and desktop Secret Service diagnostics. The desktop database had no saved models or MCP servers.
- The installed binary discovered 263 tools with `jc-agent mcp test rea` against cached REA 6.10.1 and Node.js 26.13.1 in an isolated database. The desktop database remains available for the interactive setup.
- `cargo check --offline` and `cargo clippy --offline --all-targets` passed without warnings. All 21 tests passed with loopback networking enabled.
- Modified `PLAN.md` and `STATUS.md`. Steps 8 and 18 remain open while live acceptance is pending.

## Step 19 Complete — Phase 4 Beautification

- Added the red-and-black TUI wordmark, compact layout, console header, prompt border, and first-run setup hint. Bare `jc-agent` opens chat in an interactive terminal and prints CLI help when redirected.
- Reinstalled the release to `~/.local/bin/jc-agent`. Pseudo-terminal checks verified the installed startup view at 100 and 42 columns and alternate-screen restoration on exit. Cargo check and Clippy passed without warnings, and all 21 tests passed.
- Modified `src/cli/mod.rs`, `src/main.rs`, `src/tui/app.rs`, `src/tui/theme.rs`, `src/tui/ui.rs`, `README.md`, `PLAN.md`, and `STATUS.md`. Live Step 18 acceptance is still pending provider setup.

## Phase 1 Progress

- [x] Step 1 — Initialize Rust Project & Dependencies
- [x] Step 2 — Scaffold Module Architecture
- [x] Step 3 — Implement Storage Layer
- [x] Step 4 — Implement Provider Presets & LLM Client
- [x] Step 5 — Implement Interactive CLI Wizards
- [x] Step 6 — Implement stdio MCP Client
- [x] Step 7 — Implement Agent Loop & Basic REPL
- [ ] Step 8 — Wire CLI & Verify Phase 1 End to End

## Step 14 Complete — Usage Tracking, SSE Streaming, and Phase 2 Release Check

- The TUI renders SSE text as it arrives and assembles streamed tool calls before approval. It accepts complete JSON replies from providers that ignore streaming. The plain REPL continues to display complete replies.
- Session usage accumulates provider-reported prompt, completion, and total tokens across model requests, including tool-call rounds and model switches. The TUI status bar updates its total after each turn.
- `cargo check` passed with zero warnings, all 17 tests passed, and `cargo build --release` produced `target/release/jc-agent`. An offline release smoke test used two mock models and the locally cached REA 6.10.1 server under Node.js 26.13.1. It verified discovery of 263 REA tools, live text before stream completion, JSON fallback, token totals across turns, F2 and Ctrl+M model switching, Ctrl+T profiles, inline approval of a harmless fixture tool assembled from streamed fragments, and terminal restoration.

## Step 13 Complete — Tool Approval and Scoped Tool Profiles

- The TUI displays the tool name and scrollable, formatted JSON arguments. Y approves once, N or Esc denies, and A approves that tool for the current session. The plain REPL retains its confirmation prompt.
- Ctrl+T switches among All, RE / Ghidra, and ChatOnly. The status bar reflects the selected scope and tool count. Each model request uses the current profile, and execution checks the scope even for tools already approved for the session.
- `cargo check` passed with zero warnings and all 14 tests passed. Mock-provider and stdio fixture smoke tests verified all approval choices, matching tool-call IDs, ChatOnly filtering and enforcement, restored tool counts, the plain REPL prompt, and terminal restoration. The Step 12 model-switching smoke test passed again.

## Step 12 Complete — Single-Hotkey Model Switcher

- F2 cycles through models in SQLite alias order and wraps at the end. Ctrl+M opens a picker with alias, provider, and context window. Use Up/Down or j/k to navigate, Enter to switch, and Esc to close. Alt+M opens the picker on terminals that send the same code for Ctrl+M and Enter.
- The worker reloads the chosen model and its key, then updates the active session. Switches requested during a reply take effect when it finishes. The session retains conversation history and open MCP connections.
- `cargo check` passed with zero warnings and all twelve tests passed. A pseudo-terminal test with two mock models verified both shortcuts, the fallback and cancellation, in-flight switch queuing, status updates, history in subsequent provider requests, unchanged MCP tool count, a single MCP process start, and terminal restoration.

## Step 11 Complete — Core TUI Layout & Non-Blocking Chat Loop

- `jc-agent chat [--model <alias>]` opens the transcript, model and tool status bar, and input box. Enter submits one prompt at a time. Arrow and page keys scroll the wrapped transcript, Ctrl+L clears the transcript and agent history, and Ctrl+C exits.
- A Tokio worker owns the chat session and reports replies, activity, and errors through channels. Clearing or exiting cancels in-flight requests. The TUI reports and declines tool requests until Step 13 adds approval. The status bar shows the discovered tool count and reserves token reporting for Step 14.
- `cargo check` passed with zero warnings and all ten tests passed. A pseudo-terminal smoke test against a delayed local mock LLM verified the thinking spinner, response, all four scroll keys, clearing history during a request, and terminal restoration when quitting during another request.

## Step 10 Complete — Add TUI Dependencies & Scaffold `src/tui/`

- Added the five TUI modules and made the blank dark/coral frame the default for `jc-agent chat`. Use `jc-agent chat --plain [--model <alias>]` for the existing REPL. Model selection in the TUI awaits its connection to the chat session.
- Wired async crossterm events through a Tokio channel. The terminal guard restores raw mode, the alternate screen, and cursor visibility on exit and before panic reporting.
- `cargo check` passed with zero warnings and `cargo test` passed all seven tests. CLI help lists `--plain`. Pseudo-terminal runs verified the dark/coral frame, alternate-screen exit, visible cursor, and original terminal settings for both `Esc` and `Ctrl+C`.

## Step 9 Complete — Phase 1 Polish & Cleanup Gate

- Implemented `Database::set_default_model` and exposed it via `jc-agent model set-default <alias>`. The SQLite update replaces the prior default atomically and preserves it if the alias is missing. Verified that `chat` uses the selected default in an isolated CLI smoke test.
- Updated model CRUD coverage to verify the saved `base_url`. `list_mcps` now identifies the server and column when stored arguments or environment JSON cannot be decoded. Added regression coverage for both JSON fields and default selection.
- Restricted `open_in_memory` to tests and removed unused direct dependencies `thiserror` and `tracing-subscriber`. Retained the Linux kernel keyring to preserve access to existing credentials.
- `cargo check` passed with zero warnings. `cargo test` passed all seven tests, and `cargo test storage` passed all three storage tests. Steps 3 and 9 are checked off in `PLAN.md`.

## Step 8 — Release Verified Locally

- Confirmed `main.rs` dispatches `model`, `mcp`, and `chat`. `cargo build --release` produced `target/release/jc-agent`. `cargo check` and all five tests passed.
- Exercised the release binary with isolated SQLite data. Verified model and MCP wizard flows, REA path auto-detection, and a mock chat session that switched models, retained history, and routed an approved fixture tool call.
- The release binary discovered 263 REA tools with the local REA entrypoint and Node.js 26.13.1. The full acceptance test with two live providers and a REA call after switching models remains pending.
- Enter each provider key at the hidden `API key` prompt in `model add` or `model edit`. The app stores keys in the Linux kernel keyring. SQLite holds metadata in the XDG data directory. Kernel keys may need to be entered again after reboot.

## Step 7 Complete — Agent Loop and REPL

- Wired `jc-agent chat [--model <alias>]` to a terminal REPL with `/model`, `/tools`, `/clear`, and `/exit`. Model switching preserves conversation history and active MCP connections.
- The session allows up to 15 tool-call rounds per user message and asks for explicit approval of each tool call and its arguments. Tool results, declines, and errors are returned to the model with the matching tool-call ID.
- `cargo check` passed and all five tests passed. A local smoke test with a mock LLM and stdio fixture verified an approved tool round, history across a model switch, `/tools`, `/clear`, and graceful MCP shutdown on `/exit`. Live provider chat remains unverified.

## Step 6 Complete — stdio MCP Client

- Implemented JSON-RPC message framing, MCP initialization, paginated tool discovery, text tool results, and a manager that starts enabled servers from SQLite and routes tools by name. Duplicate tool names produce a startup error.
- Added `jc-agent mcp test [name]` for initialization and tool discovery. With a temporary database and the local REA 6.10.1 entrypoint under Node.js 26.13.1, `jc-agent mcp test` discovered 263 REA tools. The offline `npx` preset launch failed because npm lacked cached registry metadata. The system Node.js 26.12.0 also failed REA's version check.
- `cargo check` passed. All five tests passed, including a fixture server test covering initialization, unmatched messages, paginated discovery, disabled-server filtering, and a routed tool call.

## Step 5 Complete — Interactive CLI Wizards

- Added model and MCP commands and wired them into `main.rs`. Model add uses provider presets and model discovery with manual fallback. Model edit stages changes until Save & Exit. Both wizards support formatted lists and confirmed deletion or removal.
- The REA preset records the executable, arguments, and detected Ghidra and Java paths in SQLite. Step 5 added the `chat --model <alias>` command, which Step 7 wired to the REPL.
- Verified `cargo run -- model add`, `model edit`, `model list`, `model delete`, `mcp add`, `mcp list`, and `mcp remove` using a temporary XDG data directory. Checked the edited alias and the REA command, arguments, and environment in SQLite. Verified `chat --help`.
- The interactive model test used Ollama without a key and exercised manual model ID entry. Saving or replacing a nonempty key remains unverified.
- `cargo check` passed, and all four tests passed.

## Step 4 Complete — Provider Presets and LLM Client

- Completed Step 4 with eight provider presets, OpenAI-compatible chat and function tool types, and a `reqwest` client for model discovery and chat completions. The custom preset has no preset URL so the Step 5 wizard can prompt for one.
- `cargo check` passed and `cargo test` passed all four tests. The LLM tests verify URL cleanup, omission of empty `tools`, and serialization of function tool definitions, assistant calls, and tool results. Live provider requests were not exercised.

## Files Created or Modified

- Created and updated public-facing `README.md` (high-impact, startup/VC & developer presentation covering problem, solution, architecture, hotkeys, roadmap, founder portfolio at ashim.dev, GitHub profile, Fortified Developments at fortidev.site, and direct WhatsApp / email / LinkedIn / Instagram channels).
- Updated `.gitignore` with comprehensive rules for Rust artifacts, SQLite state/databases, secrets/tokens, OS dumps, and temporary files.
- Step 14 modified `src/llm/types.rs`, `src/llm/client.rs`, `src/agent/mod.rs`, `src/agent/repl.rs`, `src/tui/app.rs`, `src/tui/mod.rs`, `PLAN.md`, and `STATUS.md`.
- Step 13 modified `src/agent/mod.rs`, `src/agent/repl.rs`, `src/mcp/mod.rs`, `src/tui/app.rs`, `src/tui/mod.rs`, `src/tui/modals.rs`, `src/tui/ui.rs`, `PLAN.md`, and `STATUS.md`.
- Step 12 modified `src/tui/app.rs`, `src/tui/mod.rs`, `src/tui/modals.rs`, `src/tui/ui.rs`, `PLAN.md`, and `STATUS.md`.
- Step 11 modified `Cargo.toml`, `src/main.rs`, `src/agent/mod.rs`, `src/agent/repl.rs`, `src/mcp/mod.rs`, `src/tui/app.rs`, `src/tui/mod.rs`, `src/tui/theme.rs`, `src/tui/ui.rs`, `PLAN.md`, and `STATUS.md`.
- Step 10 created `src/tui/mod.rs`, `src/tui/app.rs`, `src/tui/theme.rs`, `src/tui/ui.rs`, and `src/tui/modals.rs`. It modified `Cargo.toml`, `Cargo.lock`, `src/main.rs`, `src/cli/mod.rs`, `PLAN.md`, and `STATUS.md`.
- Modified `Cargo.toml`, `Cargo.lock`, `src/storage/db.rs`, `src/cli/mod.rs`, `src/cli/model_wizard.rs`, `PLAN.md`, and `STATUS.md` for Step 9.

## Remaining Warnings and Issues

- Live two-provider acceptance, including model switching, profile changes, and session resume with live providers, remains pending.

## Exact Next Action — Phase 3 Step 18

- Configure two live providers with the interactive `jc-agent model add` wizard. Then finish the live acceptance in `PLAN.md` and update the Step 8 and Step 18 checkboxes after verification.
