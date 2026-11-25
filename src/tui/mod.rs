mod app;
mod modals;
mod theme;
mod ui;

use std::{
    io, panic,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
    time::Duration,
};

use crossterm::{
    cursor::Show,
    event::{
        Event, EventStream, KeyCode, KeyEventKind, KeyModifiers, KeyboardEnhancementFlags,
        PopKeyboardEnhancementFlags, PushKeyboardEnhancementFlags,
    },
    execute,
    terminal::{disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen},
};
use futures_util::StreamExt;
use ratatui::{backend::CrosstermBackend, Terminal};
use serde_json::Value;
use tokio::sync::{mpsc, oneshot, watch};

use crate::{
    agent::{
        load_key, select_startup_model, AgentSession, ApprovalDecision, ReplyEvent, ToolApprover,
    },
    mcp::{McpManager, ToolProfile},
    storage::db::{Database, ModelConfig, SavedChat},
};

use app::{AgentToUi, AppState, UiToAgent};
use modals::ActiveModal;

type PanicHook = dyn Fn(&panic::PanicHookInfo<'_>) + Send + Sync + 'static;

struct TerminalGuard {
    previous_hook: Arc<PanicHook>,
    keyboard_flags: Arc<AtomicBool>,
}

impl TerminalGuard {
    fn new() -> io::Result<Self> {
        enable_raw_mode()?;

        let previous_hook: Arc<PanicHook> = panic::take_hook().into();
        let guard = Self {
            previous_hook,
            keyboard_flags: Arc::new(AtomicBool::new(false)),
        };
        let keyboard_flags = Arc::clone(&guard.keyboard_flags);
        let report_panic = Arc::clone(&guard.previous_hook);
        panic::set_hook(Box::new(move |info| {
            Self::restore(&keyboard_flags);
            report_panic(info);
        }));

        execute!(io::stdout(), EnterAlternateScreen)?;
        // Compatible terminals report Ctrl+M separately from Enter.
        guard.keyboard_flags.store(true, Ordering::Relaxed);
        execute!(
            io::stdout(),
            PushKeyboardEnhancementFlags(KeyboardEnhancementFlags::DISAMBIGUATE_ESCAPE_CODES)
        )?;
        Ok(guard)
    }

    fn restore(keyboard_flags: &AtomicBool) {
        if keyboard_flags.swap(false, Ordering::Relaxed) {
            let _ = execute!(io::stdout(), PopKeyboardEnhancementFlags);
        }
        let _ = disable_raw_mode();
        let _ = execute!(io::stdout(), LeaveAlternateScreen);
        let _ = execute!(io::stdout(), Show);
    }
}

impl Drop for TerminalGuard {
    fn drop(&mut self) {
        Self::restore(&self.keyboard_flags);
        if !std::thread::panicking() {
            let previous_hook = Arc::clone(&self.previous_hook);
            panic::set_hook(Box::new(move |info| previous_hook(info)));
        }
    }
}

pub(crate) async fn run(
    alias: Option<String>,
    project: Option<String>,
    saved: Option<SavedChat>,
) -> anyhow::Result<()> {
    let guard = TerminalGuard::new()?;
    let mut terminal = Terminal::new(CrosstermBackend::new(io::stdout()))?;
    let (command_tx, command_rx) = mpsc::unbounded_channel();
    let (agent_tx, mut agent_rx) = mpsc::unbounded_channel();
    let mut worker = tokio::spawn(run_agent(alias, project, saved, command_rx, agent_tx));

    let result = event_loop(&mut terminal, &command_tx, &mut agent_rx).await;
    let _ = command_tx.send(UiToAgent::Shutdown);
    drop(terminal);
    drop(guard);

    let cleanup = match tokio::time::timeout(Duration::from_secs(2), &mut worker).await {
        Ok(joined) => joined?,
        Err(_) => {
            worker.abort();
            let _ = worker.await;
            Ok(())
        }
    };
    result.and(cleanup)
}

async fn event_loop(
    terminal: &mut Terminal<CrosstermBackend<io::Stdout>>,
    command_tx: &mpsc::UnboundedSender<UiToAgent>,
    agent_rx: &mut mpsc::UnboundedReceiver<AgentToUi>,
) -> anyhow::Result<()> {
    let mut app = AppState::default();
    let mut events = EventStream::new();
    let mut agent_connected = true;
    let mut tick = tokio::time::interval(Duration::from_millis(120));
    tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    let interrupt = tokio::signal::ctrl_c();
    tokio::pin!(interrupt);

    loop {
        terminal.draw(|frame| ui::draw(frame, &mut app))?;
        tokio::select! {
            event = events.next() => match event.transpose()? {
                Some(Event::Key(key)) if key.kind != KeyEventKind::Release => {
                    let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
                    if key.code == KeyCode::Char('c') && ctrl {
                        return Ok(());
                    }
                    let command = if key.code == KeyCode::Char('l') && ctrl && app.clear() {
                        Some(UiToAgent::ClearHistory)
                    } else if matches!(app.modal, ActiveModal::ModelPicker { .. }) {
                        app.modal.model_picker_key(key).and_then(|alias| app.request_model_switch(alias))
                    } else if !matches!(app.modal, ActiveModal::None) {
                        app.modal.tool_modal_key(key)
                    } else {
                        match key.code {
                            KeyCode::Esc => return Ok(()),
                            KeyCode::Char('m') if ctrl || key.modifiers.contains(KeyModifiers::ALT) => {
                                app.open_model_picker();
                                None
                            }
                            KeyCode::F(2) if key.kind == KeyEventKind::Press => app.cycle_model(),
                            KeyCode::Char('s') if ctrl && !app.is_busy && key.kind == KeyEventKind::Press => {
                                Some(UiToAgent::CycleSkill)
                            }
                            KeyCode::Char('t') if ctrl => {
                                app.open_tool_profile_picker();
                                None
                            }
                            KeyCode::Enter if key.modifiers.contains(KeyModifiers::SHIFT) => {
                                app.insert('\n');
                                None
                            }
                            KeyCode::Enter => app.submit().map(UiToAgent::SendPrompt),
                            KeyCode::Up => { app.scroll(-1); None }
                            KeyCode::Down => { app.scroll(1); None }
                            KeyCode::PageUp => { app.scroll_page(-1); None }
                            KeyCode::PageDown => { app.scroll_page(1); None }
                            KeyCode::Backspace => { app.backspace(); None }
                            KeyCode::Char(ch) if !key.modifiers.intersects(KeyModifiers::CONTROL | KeyModifiers::ALT) => {
                                app.insert(ch);
                                None
                            }
                            _ => None,
                        }
                    };
                    if let Some(command) = command {
                        if command_tx.send(command).is_err() {
                            app.disconnected();
                        }
                    }
                }
                Some(Event::Resize(..)) => {}
                Some(_) => continue,
                None => return Ok(()),
            },
            update = agent_rx.recv(), if agent_connected => match update {
                Some(update) => app.apply(update),
                None => {
                    agent_connected = false;
                    app.disconnected();
                }
            },
            _ = tick.tick(), if app.is_busy => app.spinner = app.spinner.wrapping_add(1),
            result = &mut interrupt => return Ok(result?),
        }
    }
}

async fn run_agent(
    alias: Option<String>,
    project: Option<String>,
    saved: Option<SavedChat>,
    mut commands: mpsc::UnboundedReceiver<UiToAgent>,
    updates: mpsc::UnboundedSender<AgentToUi>,
) -> anyhow::Result<()> {
    let session = tokio::select! {
        session = start_session(alias) => session,
        // The UI cannot submit commands before startup completes.
        _ = commands.recv() => return Ok(()),
    };
    let (mut session, models, skills) = match session {
        Ok(session) => session,
        Err(error) => {
            let _ = updates.send(AgentToUi::Error(format!("{error:#}")));
            return Ok(());
        }
    };

    session.configure_chat(saved, models.clone());
    let _ = updates.send(AgentToUi::HistoryLoaded(session.history().to_vec()));
    session.project_prompt = project;
    let mut active_skill = skills.iter().position(|skill| skill.is_active);
    if let Some(index) = active_skill {
        session.skill_prompt = Some(skills[index].system_prompt.clone());
        let _ = updates.send(AgentToUi::SkillChanged(skills[index].name.clone()));
    }
    let _ = updates.send(AgentToUi::ModelsLoaded(models));
    publish_model(&session, &updates);
    let counts = session.tool_counts();
    let (profile_tx, profile_rx) = watch::channel(ToolProfile::All);
    publish_profile(ToolProfile::All, &counts, &updates);

    let mut queued_switch = None;
    loop {
        let command = match queued_switch.take() {
            Some(command) => command,
            None => commands.recv().await.unwrap_or(UiToAgent::Shutdown),
        };
        let command = match command {
            UiToAgent::SendPrompt(prompt) => {
                let (request_tx, mut requests) = mpsc::unbounded_channel();
                let mut approver = TuiApprover {
                    requests: request_tx,
                    updates: &updates,
                };
                let mut pending: Option<(String, oneshot::Sender<ApprovalDecision>)> = None;
                let mut observer = |event: ReplyEvent<'_>| {
                    let update = match event {
                        ReplyEvent::Delta(text) => AgentToUi::StreamDelta(text.into()),
                        ReplyEvent::Finished(text) => AgentToUi::AssistantText(text.into()),
                        ReplyEvent::Failover(model) => AgentToUi::ProviderFailover(model.clone()),
                    };
                    let _ = updates.send(update);
                };
                let command = {
                    let reply = session.send_user_message(
                        &prompt,
                        &mut approver,
                        || *profile_rx.borrow(),
                        Some(&mut observer),
                    );
                    tokio::pin!(reply);
                    loop {
                        tokio::select! {
                            command = commands.recv() => match command.unwrap_or(UiToAgent::Shutdown) {
                                command @ UiToAgent::SwitchModel { .. } => queued_switch = Some(command),
                                UiToAgent::SetToolProfile(profile) => {
                                    profile_tx.send_replace(profile);
                                    publish_profile(profile, &counts, &updates);
                                }
                                UiToAgent::ToolApprovalResponse { call_id, decision } => {
                                    if let Some((_, response)) = pending.take_if(|(id, _)| *id == call_id) {
                                        let _ = response.send(decision);
                                    }
                                }
                                command @ (UiToAgent::ClearHistory | UiToAgent::Shutdown) => break Some(command),
                                _ => {}
                            },
                            Some(ApprovalRequest { call_id, name, args_pretty, response }) = requests.recv() => {
                                pending = Some((call_id.clone(), response));
                                let _ = updates.send(AgentToUi::RequestToolApproval { call_id, name, args_pretty });
                            }
                            result = &mut reply => {
                                if let Err(error) = result {
                                    let _ = updates.send(AgentToUi::Error(format!("{error:#}")));
                                }
                                break None;
                            }
                        }
                    }
                };
                let usage = session.usage();
                let _ = updates.send(AgentToUi::UsageUpdated {
                    prompt: usage.prompt_tokens,
                    completion: usage.completion_tokens,
                    total: usage.total_tokens,
                });
                if command.is_none() {
                    let _ = updates.send(AgentToUi::Done);
                }
                command
            }
            command => Some(command),
        };
        let Some(command) = command else { continue };

        match command {
            UiToAgent::ClearHistory => {
                let result = session.clear_history();
                let _ = updates.send(AgentToUi::HistoryCleared);
                if let Err(error) = result {
                    let _ = updates.send(AgentToUi::HistoryLoaded(session.history().to_vec()));
                    let _ = updates.send(AgentToUi::Error(format!("{error:#}")));
                }
            }
            UiToAgent::Shutdown => break,
            UiToAgent::CycleSkill => {
                active_skill = match active_skill {
                    Some(index) => (index + 1 < skills.len()).then_some(index + 1),
                    None => (!skills.is_empty()).then_some(0),
                };
                let skill = active_skill.map(|index| &skills[index]);
                session.skill_prompt = skill.map(|skill| skill.system_prompt.clone());
                let name = skill.map_or("Off", |skill| skill.name.as_str());
                let _ = updates.send(AgentToUi::SkillChanged(name.into()));
            }
            UiToAgent::SwitchModel { alias } => match load_model(alias).await {
                Ok((model, key)) => {
                    session.switch_model(model, key);
                    publish_model(&session, &updates);
                }
                Err(error) => {
                    let _ = updates.send(AgentToUi::ModelSwitchFailed(format!("{error:#}")));
                }
            },
            UiToAgent::SetToolProfile(profile) => {
                profile_tx.send_replace(profile);
                publish_profile(profile, &counts, &updates);
            }
            UiToAgent::ToolApprovalResponse { .. } | UiToAgent::SendPrompt(_) => {}
        }
    }

    session.shutdown().await
}

struct ApprovalRequest {
    call_id: String,
    name: String,
    args_pretty: String,
    response: oneshot::Sender<ApprovalDecision>,
}

struct TuiApprover<'a> {
    requests: mpsc::UnboundedSender<ApprovalRequest>,
    updates: &'a mpsc::UnboundedSender<AgentToUi>,
}

impl ToolApprover for TuiApprover<'_> {
    async fn approve(
        &mut self,
        call_id: &str,
        name: &str,
        args: &Value,
    ) -> anyhow::Result<ApprovalDecision> {
        let (response, decision) = oneshot::channel();
        self.requests
            .send(ApprovalRequest {
                call_id: call_id.into(),
                name: name.into(),
                args_pretty: serde_json::to_string_pretty(args)?,
                response,
            })
            .map_err(|_| anyhow::anyhow!("Tool approval channel closed"))?;
        Ok(decision.await?)
    }

    fn tool_status(&mut self, name: &str, state: &'static str) {
        let _ = self.updates.send(AgentToUi::ToolStatus {
            name: name.into(),
            state: state.into(),
        });
    }
}

fn publish_profile(
    profile: ToolProfile,
    counts: &[usize; 3],
    updates: &mpsc::UnboundedSender<AgentToUi>,
) {
    let _ = updates.send(AgentToUi::ToolProfileUpdated {
        profile,
        active_count: counts[profile.index()],
    });
}

fn publish_model(session: &AgentSession, updates: &mpsc::UnboundedSender<AgentToUi>) {
    let model = session.active_model();
    let _ = updates.send(AgentToUi::ModelSwitched {
        alias: model.alias.clone(),
        provider: model.provider.clone(),
        context_window: model.context_window,
    });
}

async fn load_model(alias: String) -> anyhow::Result<(ModelConfig, String)> {
    tokio::task::spawn_blocking(move || {
        let db = Database::open_default()?;
        let model = select_startup_model(&db, Some(&alias))?;
        let key = load_key(&model)?;
        Ok((model, key))
    })
    .await?
}

async fn start_session(
    alias: Option<String>,
) -> anyhow::Result<(
    AgentSession,
    Vec<ModelConfig>,
    Vec<crate::storage::db::Skill>,
)> {
    let (model, key, configs, models, skills) = tokio::task::spawn_blocking(move || {
        let db = Database::open_default()?;
        let model = select_startup_model(&db, alias.as_deref())?;
        let key = load_key(&model)?;
        Ok::<_, anyhow::Error>((
            model,
            key,
            db.list_mcps()?,
            db.list_models()?,
            db.list_skills()?,
        ))
    })
    .await??;
    let mcp = McpManager::start_configs(configs).await?;
    Ok((AgentSession::new(model, key, mcp), models, skills))
}
