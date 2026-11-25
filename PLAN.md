# PLAN.md — Roadmap & Execution Plan

## High-Level Phases
- **Phase 1 (Complete — Live Test Pending):** Core Rust engine — SQLite/keyring storage, OpenAI-compatible LLM client, interactive `model`/`mcp` CLI wizards, `stdio` MCP client (REA + Ghidra), and plain REPL[cite: 8].
- **Phase 2 (Complete):** Minimalist `ratatui` TUI with single-hotkey model switching (`F2`/`Ctrl+M`), non-blocking SSE streaming, scoped tool profiles (`Ctrl+T`), live token counter, and inline tool-approval modals[cite: 8].
- **Phase 3 (Next — Production Linux CLI/TUI):** Reboot-proof keyring persistence, skills/system prompts, chat session save/resume, rate-limit auto-failover, global Linux installation, and live 2-provider + REA acceptance.
- **Future Phases (Pending / Parked):**
  - *Future A:* Local Unix socket daemon (`~/.run/jc-agent.sock`) + thin TypeScript VS Code extension[cite: 8].
  - *Future B:* Standalone Desktop GUI frontend powered by the same Rust core.

---

## Phase 1 & Phase 2 Checklist (Completed)
- [x] **Steps 1–7:** Core Engine, Storage, LLM Client, CLI Wizards, stdio MCP Client (263 REA tools), Agent Loop & Plain REPL[cite: 8].
- [ ] **Step 8:** Live 2-Provider + REA Acceptance Test *(Deferred to Step 18 once ready to enter live API keys)*[cite: 8].
- [x] **Steps 9–14:** Phase 1 Polish Gate, `ratatui` TUI, Async Chat Loop, `F2`/`Ctrl+M` Model Switcher, `Ctrl+T` Tool Profiles, Inline Tool Approval, Token Tracking & SSE Streaming[cite: 8].

---

## Phase 3 Detailed Steps (Production-Ready Linux CLI/TUI)

- [x] **Step 15: Clippy Cleanup & Reboot-Proof Keyring Persistence**
  - Fix the `cargo clippy` collapsible-`if` warning in `src/tui/mod.rs:258` using `pending.take_if(...)`.
  - Upgrade `keyring` in `Cargo.toml` to support persistent Linux Secret Service (`sync-secret-service` / `libsecret`) so API keys survive system reboots on Omarchy, with clear error messaging if no Secret Service daemon is unlocked.
  - Add a `jc-agent doctor` command that checks: SQLite DB health, keyring backend availability, Node.js version, Ghidra/Java paths, and configured MCP server status.
  - Verification: `cargo clippy --all-targets` emits 0 warnings, `cargo test` passes 100%, and `jc-agent doctor` prints a clean environment diagnostic.

- [x] **Step 16: Skills & Custom System Prompts (`jc-agent skill`)**
  - Add a `skills` table to `src/storage/db.rs` (`id`, `name`, `description`, `system_prompt`, `is_active`).
  - Create `src/cli/skill_wizard.rs` with zero-JSON interactive commands: `jc-agent skill add | edit | delete | list` (plus built-in presets like *Defensive Binary Analysis*, *Web and Mobile Security Review*, and *General Coding*).
  - Support loading a project-local `AGENTS.md` automatically when launching `jc-agent chat` inside a repo (use `--no-project-context` to disable).
  - Allow toggling the active skill/system prompt inside the TUI without restarting the session.
  - Verification: Unit tests for `skills` CRUD and system prompt injection; `jc-agent skill add` and `list` work end-to-end.

- [x] **Step 17: Session Persistence (Save/Resume) & Rate-Limit Auto-Failover**
  - Add `chat_sessions` and `chat_messages` tables to `src/storage/db.rs` so conversations persist across terminal closes.
  - Add `jc-agent chat --resume` (or `/sessions` / TUI picker) to list and resume previous sessions with full history intact.
  - Add automatic failover in `AgentSession`: if the active model returns HTTP `429` (rate limit) or `5xx`/timeout, automatically prompt or fail over to the next configured fallback model without losing conversation history or MCP state, and display a brief status notice in the TUI.
  - Verification: Unit tests for session save/load and mock `429` failover to a secondary model.

- [ ] **Step 18: Global Linux Install & Final Live Acceptance (Completes Step 8)**
  - [x] Add `install.sh` to build the release binary and install it under `~/.local/bin` by default. Verified the default installation at `~/.local/bin/jc-agent` via `PATH` from `/tmp`.
  - Run the live 2-provider + REA MCP acceptance test (checking off Step 8):
    1. `jc-agent model add` with two real providers (e.g., Venice AI / NVIDIA NIM + UncensoredLLM 70B).
    2. `jc-agent mcp add` for REA and verify with `jc-agent mcp test`.
    3. Launch `jc-agent chat`, run a REA analysis, switch models mid-session with `F2`/`Ctrl+M`, toggle `Ctrl+T` profiles, and verify session resume.
  - Verification: `jc-agent` runs globally from any directory, `cargo clippy --all-targets` and `cargo test` pass with 0 warnings, and Step 8 + Step 18 are checked off.

---

## Phase 4 — Beautification

- [x] **Step 19: Red-and-black terminal startup**. Open the TUI when running `jc-agent` in an interactive terminal. Render a red block wordmark, a compact title for narrow terminals, a first-run setup hint, and coordinated console chrome. Verify both layouts and terminal cleanup with the installed release.

---

## Future Phases (Parked — Do Not Implement Yet)
- **Future Phase A (VS Code Extension):** Expose `jc-agent` core as a local Unix socket daemon (`~/.run/jc-agent.sock`) and build a thin TypeScript VS Code extension sharing the exact same models, keyring, skills, and MCP hub[cite: 8].
- **Future Phase B (Standalone Desktop GUI):** Build a lightweight native/web GUI frontend (e.g., Tauri or iced) powered by the same Rust core for users who prefer a desktop app over the terminal.