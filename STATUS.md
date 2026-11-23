# jc-agent Status

`jc-agent` is the canonical project, Cargo package, and CLI binary name. The repository naming audit updated `AGENTS.md` and verified the name in `Cargo.toml`, `Cargo.lock`, and `PLAN.md`.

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

- Created and updated public-facing `README.md` (high-impact, startup/VC & developer presentation covering problem, solution, architecture, hotkeys, roadmap, founder portfolio at ashim.dev, GitHub profile, and direct WhatsApp / email / LinkedIn / Instagram channels).
- Updated `.gitignore` with comprehensive rules for Rust artifacts, SQLite state/databases, secrets/tokens, OS dumps, and temporary files.
- Step 14 modified `src/llm/types.rs`, `src/llm/client.rs`, `src/agent/mod.rs`, `src/agent/repl.rs`, `src/tui/app.rs`, `src/tui/mod.rs`, `PLAN.md`, and `STATUS.md`.
- Step 13 modified `src/agent/mod.rs`, `src/agent/repl.rs`, `src/mcp/mod.rs`, `src/tui/app.rs`, `src/tui/mod.rs`, `src/tui/modals.rs`, `src/tui/ui.rs`, `PLAN.md`, and `STATUS.md`.
- Step 12 modified `src/tui/app.rs`, `src/tui/mod.rs`, `src/tui/modals.rs`, `src/tui/ui.rs`, `PLAN.md`, and `STATUS.md`.
- Step 11 modified `Cargo.toml`, `src/main.rs`, `src/agent/mod.rs`, `src/agent/repl.rs`, `src/mcp/mod.rs`, `src/tui/app.rs`, `src/tui/mod.rs`, `src/tui/theme.rs`, `src/tui/ui.rs`, `PLAN.md`, and `STATUS.md`.
- Step 10 created `src/tui/mod.rs`, `src/tui/app.rs`, `src/tui/theme.rs`, `src/tui/ui.rs`, and `src/tui/modals.rs`. It modified `Cargo.toml`, `Cargo.lock`, `src/main.rs`, `src/cli/mod.rs`, `PLAN.md`, and `STATUS.md`.
- Modified `Cargo.toml`, `Cargo.lock`, `src/storage/db.rs`, `src/cli/mod.rs`, `src/cli/model_wizard.rs`, `PLAN.md`, and `STATUS.md` for Step 9.

## Remaining Warnings and Issues

- Step 8 live acceptance is mapped into Step 18 of Phase 3 once live API keys and production endpoints are ready.
- Clippy warning in `src/tui/mod.rs:258` queued for Step 15 refactoring.
- The Linux kernel keyring session lifetime will be upgraded to persistent Secret Service (`sync-secret-service` / `libsecret`) in Step 15.

## Exact Next Action — Phase 3 Step 15

- Implement Step 15 from `PLAN.md`: Clippy cleanup in `src/tui/mod.rs:258`, reboot-proof keyring persistence (`libsecret` / Secret Service), and `jc-agent doctor` environment diagnostic command.
