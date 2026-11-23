# AGENTS.md — jc-agent

## Project Goal
Build `jc-agent`, a fast, provider-agnostic Rust CLI/TUI AI agent platform on Linux (Omarchy/Arch) that serves as a complete terminal daily driver for software engineering and offensive cybersecurity[cite: 6]:
1. Manages multiple LLM providers (Venice AI, NVIDIA NIM, OpenRouter, DeepSeek, UncensoredLLM, OpenAI, Ollama) via interactive zero-JSON wizards (`add`, `edit`, `delete`, `list`)[cite: 6].
2. Stores API keys persistently in the Linux OS keyring (`libsecret` / Secret Service) and metadata/sessions in local SQLite (`~/.local/share/jc-agent/state.db`)[cite: 6].
3. Runs a persistent `stdio` MCP hub so tools like `rea-agents` + Ghidra are configured once and stay live when switching models mid-session[cite: 6].
4. Provides a minimalist, high-contrast dark/coral `ratatui` TUI with single-hotkey model switching (`F2` / `Ctrl+M`), scoped tool profiles (`Ctrl+T`), live SSE streaming, token tracking, and inline tool-approval modals[cite: 6, 8].
5. Supports custom system prompts/skills, session persistence (save/resume), automatic rate-limit failover, and uncensored pass-through for uncensored endpoints[cite: 6].
6. *(Future / Pending)* Local Unix socket daemon, thin VS Code extension, and standalone Desktop GUI.

## Mandatory Agent Protocol
Every AI agent (Codex CLI, Gemini CLI, Antigravity, etc.) MUST follow this lifecycle[cite: 6]:

### Before Writing Any Code
1. Read `AGENTS.md`, `PLAN.md`, and `STATUS.md`[cite: 6].
2. State the current status, any known leftovers/issues, and the exact next task you are executing[cite: 6].
3. Do NOT rewrite completed Phase 1 or Phase 2 modules unless fixing a documented bug or explicitly asked[cite: 6].

### During Work
1. Keep module boundaries strict (see Canonical Directory Structure below)[cite: 6].
2. Run `cargo check`, `cargo clippy --all-targets`, and `cargo test` after every meaningful change[cite: 6].
3. Never hardcode API keys or write plaintext secrets to disk or git[cite: 6].
4. For TUI work: always restore terminal state cleanly on exit or panic (`crossterm` raw mode + alternate screen cleanup)[cite: 6].

### After Finishing Any Task or Step (Mandatory Handoff)
1. Run `cargo check`, `cargo clippy --all-targets`, and `cargo test`[cite: 6].
2. Update `STATUS.md` with:
   - What was completed in this session[cite: 6].
   - Exact files created or modified[cite: 6].
   - Any remaining warnings, bugs, or leftovers[cite: 6].
   - The exact next step from `PLAN.md` for the next agent/session[cite: 6].
3. Update checkboxes in `PLAN.md` for any step that is fully verified[cite: 6].

## Canonical Directory Structure
```text
src/
├── main.rs               # Entrypoint, Tokio runtime, CLI dispatch (model, mcp, skill, chat)
├── cli/
│   ├── mod.rs            # Clap subcommand definitions
│   ├── model_wizard.rs   # Interactive add / edit / delete / list / set-default for models
│   ├── mcp_wizard.rs     # Interactive add / remove / list / test for MCPs + REA auto-detect
│   └── skill_wizard.rs   # Phase 3: Interactive add / edit / delete / list for system prompts & skills
├── storage/
│   ├── mod.rs            # Module exports
│   ├── db.rs             # SQLite schema & CRUD (models, mcp_servers, skills, chat_sessions)
│   └── secrets.rs        # Persistent Linux keyring wrapper (libsecret / Secret Service)
├── llm/
│   ├── mod.rs            # Provider presets (Venice, NVIDIA NIM, OpenRouter, etc.)
│   ├── types.rs          # OpenAI-compatible Message, ToolCall, ToolDefinition, Usage
│   └── client.rs         # HTTP client (/v1/models, /v1/chat/completions, SSE streaming, failover)
├── mcp/
│   ├── mod.rs            # MCP manager, tool router, and scoped tool profile filtering
│   ├── jsonrpc.rs        # JSON-RPC 2.0 request/response structs
│   └── stdio_client.rs   # Child process stdio transport (initialize, tools/list, tools/call)
├── agent/
│   ├── mod.rs            # Conversation state, tool-execution loop, model switching, session save/load
│   └── repl.rs           # Plain terminal REPL fallback (`jc-agent chat --plain`)
└── tui/                  # Minimalist ratatui TUI
    ├── mod.rs            # Terminal init/restore, event loop, async channel wiring
    ├── app.rs            # TUI state (scrollback, input buffer, active modal, token usage)
    ├── theme.rs          # High-contrast dark/coral palette (no visual clutter)
    ├── ui.rs             # Layout renderer (chat pane, status bar, input box)
    └── modals.rs         # Overlays (Ctrl+M model switcher, Ctrl+T tool profiles, Ctrl+S sessions/skills, tool approval)
```