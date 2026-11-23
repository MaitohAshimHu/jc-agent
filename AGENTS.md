# AGENTS.md — jc-agent

## Project Goal
Build `jc-agent`, a fast, provider-agnostic Rust CLI/TUI AI agent platform on Linux (Omarchy/Arch) that:
1. Manages multiple LLM providers (Venice AI, NVIDIA NIM, OpenRouter, DeepSeek, UncensoredLLM, OpenAI, Ollama) via interactive zero-JSON wizards (`add`, `edit`, `delete`, `list`).
2. Stores API keys securely in the Linux OS keyring and metadata in local SQLite (`~/.local/share/jc-agent/state.db`).
3. Runs a persistent `stdio` MCP hub so tools like `rea-agents` + Ghidra are configured once and stay live when switching models mid-session.
4. Provides a minimalist, high-contrast dark/coral `ratatui` TUI with single-hotkey model switching (`F2` / `Ctrl+M`), scoped tool profiles (`re` vs `dev`), and live token/context tracking.
5. Remains uncensored/pass-through when connected to uncensored endpoints.
6. (Phase 3) Exposes a local Unix socket daemon for a thin VS Code extension.

## Mandatory Agent Protocol
Every AI agent (Codex CLI, Gemini CLI, Antigravity, etc.) MUST follow this lifecycle:

### Before Writing Any Code
1. Read `AGENTS.md`, `PLAN.md`, and `STATUS.md`.
2. State the current status, any known leftovers/issues, and the exact next task you are executing.
3. Do NOT rewrite completed Phase 1 modules unless fixing a documented bug or explicitly asked.

### During Work
1. Keep module boundaries strict (see Canonical Directory Structure below).
2. Run `cargo check` and `cargo test` after every meaningful change.
3. Never hardcode API keys or write plaintext secrets to disk or git.
4. For Phase 2 TUI work: always restore terminal state cleanly on exit or panic (`crossterm` raw mode + alternate screen cleanup).

### After Finishing Any Task or Step (Mandatory Handoff)
1. Run `cargo check` and `cargo test`.
2. Update `STATUS.md` with:
   - What was completed in this session.
   - Exact files created or modified.
   - Any remaining warnings, bugs, or leftovers.
   - The exact next step from `PLAN.md` for the next agent/session.
3. Update checkboxes in `PLAN.md` for any step that is fully verified.

## Canonical Directory Structure
```text
src/
├── main.rs               # Entrypoint, Tokio runtime, CLI dispatch (model, mcp, chat, tui)
├── cli/
│   ├── mod.rs            # Clap subcommand definitions
│   ├── model_wizard.rs   # Interactive add / edit / delete / list for models
│   └── mcp_wizard.rs     # Interactive add / remove / list / test for MCPs + REA auto-detect
├── storage/
│   ├── mod.rs            # Module exports
│   ├── db.rs             # SQLite schema & CRUD (models, mcp_servers, profiles)
│   └── secrets.rs        # Linux keyring wrapper for API keys
├── llm/
│   ├── mod.rs            # Provider presets (Venice, NVIDIA NIM, OpenRouter, etc.)
│   ├── types.rs          # OpenAI-compatible Message, ToolCall, ToolDefinition, Usage
│   └── client.rs         # HTTP client (/v1/models fetcher, /v1/chat/completions, streaming)
├── mcp/
│   ├── mod.rs            # MCP manager, tool router, and scoped tool profile filtering
│   ├── jsonrpc.rs        # JSON-RPC 2.0 request/response structs
│   └── stdio_client.rs   # Child process stdio transport (initialize, tools/list, tools/call)
├── agent/
│   ├── mod.rs            # Conversation state, tool-execution loop, model switching
│   └── repl.rs           # Phase 1 plain terminal REPL (kept as fallback: `jc-agent chat --plain`)
└── tui/                  # Phase 2: Minimalist ratatui TUI
    ├── mod.rs            # Terminal init/restore, event loop, async channel wiring
    ├── app.rs            # TUI state (scrollback, input buffer, active modal, token usage)
    ├── theme.rs          # High-contrast dark/coral palette (no visual clutter)
    ├── ui.rs             # Layout renderer (chat pane, status bar, input box)
    └── modals.rs         # Quick-picker modals (Ctrl+M model switcher, Ctrl+T tool profiles, tool approval)
```