use crate::{
    agent::ApprovalDecision, llm::types::Message, mcp::ToolProfile, storage::db::ModelConfig,
};

use super::modals::ActiveModal;

pub enum UiToAgent {
    SendPrompt(String),
    SwitchModel {
        alias: String,
    },
    SetToolProfile(ToolProfile),
    CycleSkill,
    ToolApprovalResponse {
        call_id: String,
        decision: ApprovalDecision,
    },
    ClearHistory,
    Shutdown,
}

pub enum AgentToUi {
    AssistantText(String),
    StreamDelta(String),
    ToolStatus {
        name: String,
        state: String,
    },
    RequestToolApproval {
        call_id: String,
        name: String,
        args_pretty: String,
    },
    ModelsLoaded(Vec<ModelConfig>),
    SkillChanged(String),
    ModelSwitchFailed(String),
    ModelSwitched {
        alias: String,
        provider: String,
        context_window: i64,
    },
    ToolProfileUpdated {
        profile: ToolProfile,
        active_count: usize,
    },
    UsageUpdated {
        prompt: u64,
        completion: u64,
        total: u64,
    },
    Error(String),
    HistoryCleared,
    HistoryLoaded(Vec<Message>),
    ProviderFailover(ModelConfig),
    Done,
}

#[derive(Debug, PartialEq, Eq)]
pub(super) enum Entry {
    User(String),
    Assistant(String),
    Tool(String),
    Error(String),
}

#[derive(Default)]
pub(super) struct AppState {
    pub(super) messages: Vec<Entry>,
    streamed_entry: Option<usize>,
    pub(super) scroll_offset: u16,
    scroll_max: u16,
    viewport_height: u16,
    follow_tail: bool,
    pub(super) input: String,
    pub(super) modal: ActiveModal,
    models: Vec<ModelConfig>,
    switching_model: bool,
    pub(super) model_alias: String,
    pub(super) provider: String,
    pub(super) context_window: i64,
    pub(super) profile: ToolProfile,
    pub(super) active_count: usize,
    pub(super) prompt_tokens: u64,
    pub(super) completion_tokens: u64,
    pub(super) total_tokens: u64,
    pub(super) is_busy: bool,
    pub(super) spinner: usize,
    pub(super) running_tool: Option<String>,
    pub(super) ready: bool,
    clearing: bool,
}

impl AppState {
    pub(super) fn insert(&mut self, ch: char) {
        self.input.push(ch);
    }

    pub(super) fn backspace(&mut self) {
        self.input.pop();
    }

    pub(super) fn submit(&mut self) -> Option<String> {
        if !self.ready || self.is_busy || self.switching_model || self.input.trim().is_empty() {
            return None;
        }
        let prompt = std::mem::take(&mut self.input);
        self.messages.push(Entry::User(prompt.clone()));
        self.follow_tail = true;
        self.is_busy = true;
        self.spinner = 0;
        Some(prompt)
    }

    pub(super) fn open_model_picker(&mut self) {
        if self.ready && !self.models.is_empty() {
            self.modal = ActiveModal::ModelPicker {
                selected: self.active_model_index().unwrap_or_default(),
                models: self.models.clone(),
            };
        }
    }

    pub(super) fn open_tool_profile_picker(&mut self) {
        if self.ready && !self.clearing {
            self.modal = ActiveModal::ToolProfilePicker {
                selected: self.profile.index(),
            };
        }
    }

    pub(super) fn cycle_model(&mut self) -> Option<UiToAgent> {
        let len = self.models.len();
        if len < 2 {
            return None;
        }
        let next = self
            .active_model_index()
            .map_or(0, |index| (index + 1) % len);
        self.request_model_switch(self.models[next].alias.clone())
    }

    pub(super) fn request_model_switch(&mut self, alias: String) -> Option<UiToAgent> {
        if !self.ready || self.switching_model || alias == self.model_alias {
            return None;
        }
        self.switching_model = true;
        Some(UiToAgent::SwitchModel { alias })
    }

    fn active_model_index(&self) -> Option<usize> {
        self.models
            .iter()
            .position(|model| model.alias == self.model_alias)
    }

    pub(super) fn scroll(&mut self, lines: i32) {
        self.scroll_offset =
            (i32::from(self.scroll_offset) + lines).clamp(0, i32::from(self.scroll_max)) as u16;
        self.follow_tail = self.scroll_offset == self.scroll_max;
    }

    pub(super) fn scroll_page(&mut self, direction: i32) {
        self.scroll(direction * i32::from(self.viewport_height.max(1)));
    }

    pub(super) fn offset_for_viewport(&self, lines: usize, height: u16) -> u16 {
        let maximum = max_scroll(lines, height);
        if self.follow_tail {
            maximum
        } else {
            self.scroll_offset.min(maximum)
        }
    }

    pub(super) fn update_scroll_bounds(&mut self, lines: usize, height: u16) {
        self.scroll_offset = self.offset_for_viewport(lines, height);
        self.viewport_height = height;
        self.scroll_max = max_scroll(lines, height);
    }

    pub(super) fn clear(&mut self) -> bool {
        if !self.ready || self.clearing {
            return false;
        }
        self.modal = ActiveModal::None;
        self.messages.clear();
        self.streamed_entry = None;
        self.scroll_offset = 0;
        self.follow_tail = true;
        self.clearing = true;
        self.is_busy = true;
        self.running_tool = None;
        true
    }

    pub(super) fn apply(&mut self, event: AgentToUi) {
        if self.clearing
            && matches!(
                event,
                AgentToUi::AssistantText(_)
                    | AgentToUi::StreamDelta(_)
                    | AgentToUi::ToolStatus { .. }
                    | AgentToUi::RequestToolApproval { .. }
                    | AgentToUi::Error(_)
                    | AgentToUi::Done
            )
        {
            return;
        }
        match event {
            AgentToUi::SkillChanged(name) => {
                self.messages.push(Entry::Tool(format!("Skill: {name}")))
            }
            AgentToUi::AssistantText(text) => match self.streamed_entry.take() {
                Some(index) => self.messages[index] = Entry::Assistant(text),
                None if !text.is_empty() => self.messages.push(Entry::Assistant(text)),
                None => {}
            },
            AgentToUi::StreamDelta(text) => {
                if let Some(Entry::Assistant(reply)) = self
                    .streamed_entry
                    .and_then(|index| self.messages.get_mut(index))
                {
                    reply.push_str(&text);
                } else if !text.is_empty() {
                    self.streamed_entry = Some(self.messages.len());
                    self.messages.push(Entry::Assistant(text));
                }
            }
            AgentToUi::ToolStatus { name, state } => {
                self.running_tool = (state == "running").then(|| name.clone());
                self.messages.push(Entry::Tool(format!("{name} · {state}")));
            }
            AgentToUi::RequestToolApproval {
                call_id,
                name,
                args_pretty,
            } => {
                self.modal = ActiveModal::ToolApproval {
                    call_id,
                    name,
                    args_pretty,
                    scroll: 0,
                };
            }
            AgentToUi::ModelsLoaded(models) => self.models = models,
            AgentToUi::ModelSwitchFailed(error) => {
                self.switching_model = false;
                self.messages.push(Entry::Error(error));
            }
            AgentToUi::ModelSwitched {
                alias,
                provider,
                context_window,
            } => {
                self.model_alias = alias;
                self.provider = provider;
                self.context_window = context_window;
                self.ready = true;
                self.switching_model = false;
            }
            AgentToUi::ToolProfileUpdated {
                profile,
                active_count,
            } => {
                self.profile = profile;
                self.active_count = active_count;
            }
            AgentToUi::UsageUpdated {
                prompt,
                completion,
                total,
            } => {
                self.prompt_tokens = prompt;
                self.completion_tokens = completion;
                self.total_tokens = total;
            }
            AgentToUi::Error(error) => self.messages.push(Entry::Error(error)),
            AgentToUi::HistoryCleared => self.history_cleared(),
            AgentToUi::HistoryLoaded(history) => {
                self.messages
                    .extend(history.into_iter().filter_map(|message| {
                        let content = message.content?;
                        match message.role.as_str() {
                            "user" => Some(Entry::User(content)),
                            "assistant" => Some(Entry::Assistant(content)),
                            "tool" => Some(Entry::Tool(content)),
                            _ => None,
                        }
                    }));
            }
            AgentToUi::ProviderFailover(model) => {
                if let Some(index) = self.streamed_entry.take() {
                    self.messages.remove(index);
                }
                self.messages.push(Entry::Tool(format!(
                    "Provider unavailable. Switching to {}.",
                    model.alias
                )));
                self.model_alias = model.alias;
                self.provider = model.provider;
                self.context_window = model.context_window;
            }
            AgentToUi::Done => {
                self.streamed_entry = None;
                if matches!(self.modal, ActiveModal::ToolApproval { .. }) {
                    self.modal = ActiveModal::None;
                }
                self.is_busy = false;
                self.running_tool = None;
            }
        }
    }

    pub(super) fn history_cleared(&mut self) {
        self.clearing = false;
        self.apply(AgentToUi::Done);
    }

    pub(super) fn disconnected(&mut self) {
        self.history_cleared();
        self.ready = false;
        if self.model_alias.is_empty() {
            self.model_alias = "Unavailable".into();
        }
    }
}

fn max_scroll(lines: usize, height: u16) -> u16 {
    lines
        .saturating_sub(usize::from(height))
        .min(u16::MAX.into()) as u16
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ready_app() -> AppState {
        let mut app = AppState::default();
        app.apply(AgentToUi::ModelSwitched {
            alias: "mock".into(),
            provider: "local".into(),
            context_window: 4096,
        });
        app
    }

    fn test_model(alias: &str) -> ModelConfig {
        ModelConfig {
            id: alias.into(),
            alias: alias.into(),
            provider: "local".into(),
            base_url: String::new(),
            model_id: alias.into(),
            context_window: 4096,
            tool_mode: "native".into(),
            is_default: false,
        }
    }

    #[test]
    fn f2_cycles_and_wraps_after_worker_acknowledgment() {
        let mut app = ready_app();
        app.apply(AgentToUi::ModelsLoaded(vec![
            test_model("mock"),
            test_model("next"),
        ]));
        assert!(
            matches!(app.cycle_model(), Some(UiToAgent::SwitchModel { alias }) if alias == "next")
        );
        assert!(app.cycle_model().is_none());
        app.apply(AgentToUi::ModelSwitched {
            alias: "next".into(),
            provider: "local".into(),
            context_window: 4096,
        });
        assert!(
            matches!(app.cycle_model(), Some(UiToAgent::SwitchModel { alias }) if alias == "mock")
        );
        app.apply(AgentToUi::ModelSwitchFailed("missing model".into()));
        assert_eq!(app.model_alias, "next");
        assert!(app.cycle_model().is_some());
    }

    #[test]
    fn model_picker_navigates_and_can_confirm_or_cancel() {
        use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

        let key = |code| KeyEvent::new(code, KeyModifiers::NONE);
        let mut app = ready_app();
        app.apply(AgentToUi::ModelsLoaded(vec![
            test_model("first"),
            test_model("mock"),
            test_model("last"),
        ]));
        app.open_model_picker();
        assert!(matches!(
            app.modal,
            ActiveModal::ModelPicker { selected: 1, .. }
        ));
        for code in [KeyCode::Up, KeyCode::Char('k')] {
            assert_eq!(app.modal.model_picker_key(key(code)), None);
        }
        assert!(matches!(
            app.modal,
            ActiveModal::ModelPicker { selected: 0, .. }
        ));
        for code in [KeyCode::Char('j'), KeyCode::Down, KeyCode::Down] {
            app.modal.model_picker_key(key(code));
        }
        assert_eq!(
            app.modal.model_picker_key(key(KeyCode::Enter)).as_deref(),
            Some("last")
        );
        assert!(matches!(app.modal, ActiveModal::None));
        app.open_model_picker();
        assert_eq!(app.modal.model_picker_key(key(KeyCode::Esc)), None);
        assert!(matches!(app.modal, ActiveModal::None));
        assert_eq!(app.model_alias, "mock");
    }

    #[test]
    fn edits_input_and_submits_one_prompt_at_a_time() {
        let mut app = ready_app();
        app.insert(' ');
        assert_eq!(app.submit(), None);
        app.backspace();

        for ch in "helloé".chars() {
            app.insert(ch);
        }
        app.backspace();
        assert_eq!(app.submit().as_deref(), Some("hello"));
        assert!(app.input.is_empty());
        assert!(app.is_busy);
        app.insert('x');
        assert_eq!(app.submit(), None);
        assert_eq!(app.input, "x");
        assert_eq!(app.messages, vec![Entry::User("hello".into())]);

        app.apply(AgentToUi::Done);
        assert_eq!(app.submit().as_deref(), Some("x"));
    }

    #[test]
    fn scrolling_clamps_to_viewport_and_follows_tail_at_bottom() {
        let mut app = ready_app();
        app.insert('x');
        app.submit();
        app.update_scroll_bounds(20, 5);
        assert_eq!(app.scroll_offset, 15);
        app.scroll_page(-1);
        assert_eq!(app.scroll_offset, 10);
        app.update_scroll_bounds(24, 5);
        assert_eq!(app.scroll_offset, 10);
        app.scroll(-50);
        assert_eq!(app.scroll_offset, 0);
        app.scroll(50);
        assert_eq!(app.scroll_offset, 19);
        app.update_scroll_bounds(3, 5);
        assert_eq!(app.scroll_offset, 0);
    }

    #[test]
    fn streamed_rounds_are_finalized_without_duplicate_text() {
        let mut app = ready_app();
        app.apply(AgentToUi::AssistantText("previous".into()));
        app.apply(AgentToUi::StreamDelta("hel".into()));
        app.apply(AgentToUi::StreamDelta("lo".into()));
        app.apply(AgentToUi::AssistantText("hello".into()));
        app.apply(AgentToUi::StreamDelta("next".into()));
        app.apply(AgentToUi::AssistantText("next".into()));
        app.apply(AgentToUi::AssistantText("JSON fallback".into()));
        assert_eq!(
            app.messages,
            ["previous", "hello", "next", "JSON fallback"]
                .map(|text| Entry::Assistant(text.into()))
        );
    }

    #[test]
    fn applies_worker_updates_and_filters_results_during_clear() {
        let mut app = ready_app();
        assert_eq!(
            (&*app.model_alias, &*app.provider, app.context_window),
            ("mock", "local", 4096)
        );
        app.apply(AgentToUi::ToolProfileUpdated {
            profile: ToolProfile::All,
            active_count: 2,
        });
        assert_eq!(app.active_count, 2);
        app.apply(AgentToUi::UsageUpdated {
            prompt: 3,
            completion: 5,
            total: 8,
        });
        assert_eq!(
            (app.prompt_tokens, app.completion_tokens, app.total_tokens),
            (3, 5, 8)
        );
        app.apply(AgentToUi::ToolStatus {
            name: "sample".into(),
            state: "running".into(),
        });
        assert_eq!(app.running_tool.as_deref(), Some("sample"));
        app.apply(AgentToUi::AssistantText("reply".into()));
        assert_eq!(
            app.messages,
            vec![
                Entry::Tool("sample · running".into()),
                Entry::Assistant("reply".into())
            ]
        );
        assert!(app.clear());
        app.apply(AgentToUi::AssistantText("stale".into()));
        app.apply(AgentToUi::Done);
        assert!(app.is_busy);
        assert!(app.messages.is_empty());
        app.apply(AgentToUi::HistoryCleared);
        assert!(!app.is_busy);
        assert_eq!(app.running_tool, None);
        app.apply(AgentToUi::Error("failed".into()));
        assert_eq!(app.messages, vec![Entry::Error("failed".into())]);
    }
}
