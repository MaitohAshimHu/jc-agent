# PLAN.md — Roadmap & Execution Plan

## High-Level Phases
- **Phase 1 (Near Complete):** Core Rust engine — SQLite/keyring storage, OpenAI-compatible LLM client, interactive `model`/`mcp` CLI wizards, `stdio` MCP client (REA + Ghidra), and basic REPL with `/model` live-switching.
- **Phase 2 (Next):** Minimalist `ratatui` TUI with single-hotkey model switching (`F2`/`Ctrl+M`), non-blocking async streaming, scoped tool profiles (`re` vs `dev`), live token/context counter, and inline tool-approval modals.
- **Phase 3 (Future):** Local Unix socket daemon (`~/.run/jc-agent.sock`) + lightweight TypeScript VS Code extension.

---

## Phase 1 Checklist (Current State)
- [x] **Step 1:** Initialize Rust Project & Dependencies.
- [x] **Step 2:** Scaffold Module Architecture.
- [x] **Step 3:** Implement Storage Layer.
- [x] **Step 4:** Implement Provider Presets & LLM Client.
- [x] **Step 5:** Implement Interactive CLI Wizards.
- [x] **Step 6:** Implement `stdio` MCP Client (263 REA tools discovered).
- [x] **Step 7:** Implement Agent Loop & Basic REPL.
- [ ] **Step 8:** Wire CLI & Verify Phase 1 End to End *(Release binary verified locally; live 2-provider + REA switch acceptance test pending)*.

---

## Phase 2 Detailed Steps (Minimalist `ratatui` TUI)

- [x] **Step 9: Phase 1 Polish & Cleanup Gate**
  - Implement `Database::set_default_model` in `src/storage/db.rs` and update `test_model_crud` to verify `base_url` updates via `list_models`.
  - Clean up compiler warnings (`#[cfg(test)]` on `open_in_memory`, remove or use unused `thiserror` / `tracing-subscriber` dependencies, surface JSON decode errors in `list_mcps`).
  - Optional: Switch `keyring` feature from `linux-native` (kernel keyring, clears on reboot) to `sync-secret-service` if persistent `libsecret` storage is available on Omarchy.
  - Verification: `cargo check` produces 0 warnings, `cargo test` passes 100%.

- [x] **Step 10: Add TUI Dependencies & Scaffold `src/tui/`**
  - Add `ratatui`, `crossterm` with async event streaming, and `futures-util` to `Cargo.toml`.
  - Create `src/tui/{mod.rs, app.rs, theme.rs, ui.rs, modals.rs}` and register `mod tui;` in `src/main.rs`.
  - Add `--plain` flag to `jc-agent chat` (defaulting to TUI, falling back to Phase 1 REPL with `--plain`).
  - Implement panic-safe terminal setup/teardown (raw mode + alternate screen).
  - Verified that `cargo check` emits zero warnings, `cargo run -- chat --help` lists `--plain`, and `cargo run -- chat` opens the themed frame and restores the terminal on `Ctrl+C` or `Esc`.

- [x] **Step 11: Build Core TUI Layout & Non-Blocking Chat Loop**
  - `theme.rs`: High-contrast minimalist dark background, crisp white text, coral accent (`#FF6B6B` / `Rgb(255, 107, 107)`) for active model & borders.
  - `ui.rs`: Three-region layout — scrollable chat transcript (top), compact 1-line status bar (active model, provider, active tool profile, token count), multi-line input box (bottom).
  - `mod.rs` / `app.rs`: Run `AgentSession` on a background Tokio task communicating with the TUI over `tokio::sync::mpsc` channels so the UI stays responsive while waiting on LLM/MCP calls.
  - Verified prompt submission, the thinking spinner, and scrolling with `Up`/`Down`/`PgUp`/`PgDn` against a delayed local mock LLM. Unit tests cover input editing, scroll bounds, and worker updates, including tool status. Actual TUI tool execution follows Step 13 approval wiring.

- [x] **Step 12: Single-Hotkey Model Switcher (`F2` / `Ctrl+M`)**
  - `modals.rs`: Centered overlay modal listing all saved models from SQLite (showing alias, provider, context window).
  - Pressing `Ctrl+M` opens the picker; `Enter` calls `AgentSession::switch_model()` without clearing history or restarting MCP servers.
  - Pressing `F2` immediately cycles to the next saved model in one keypress.
  - Verified both shortcuts with two mock models and one persistent stdio MCP fixture. The status bar updates when the worker switches, and a switch requested during a reply takes effect after the reply finishes. Unit tests cover cycling, picker navigation, and cancellation.

- [x] **Step 13: Tool-Approval Modal & Scoped Tool Profiles (`Ctrl+T`)**
  - Replace CLI stdin tool-approval prompts with a non-blocking TUI confirmation modal (`[Y] Approve  [N] Deny  [A] Always allow for session`) displaying tool name and formatted JSON arguments.
  - Add `Ctrl+T` modal to toggle MCP tool profiles (e.g., `All`, `RE / Ghidra Only`, `None / Chat Only`) so 263 REA tools don't burn context tokens during normal coding or quick lookups.
  - Verified approval, denial, session caching, and ChatOnly tool filtering against a mock provider and stdio fixture. Ctrl+T updated the status count from one to zero and back. The plain REPL approval prompt also passed its fixture test.

- [x] **Step 14: Live Token Counter, Streaming & Phase 2 Release Check**
  - Parse `usage` (`prompt_tokens`, `completion_tokens`, `total_tokens`) from OpenAI-compatible responses in `src/llm/types.rs` and display session totals in the status bar.
  - Add SSE token streaming (`stream: true`) to `LlmClient` so responses render live in the TUI.
  - Verified the release build offline with two mock models, the local REA stdio server, and a fixture tool. The smoke test covered incremental text, JSON fallback, accumulated usage, F2 and Ctrl+M switching, Ctrl+T profiles, and inline approval. The separate live-provider acceptance run remains open under Step 8.
