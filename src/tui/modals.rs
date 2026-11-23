use crossterm::event::{KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
use ratatui::{
    layout::{Constraint, Flex, Layout, Rect},
    style::{Modifier, Style},
    text::Line,
    widgets::{Block, Clear, Paragraph, Wrap},
    Frame,
};

use crate::{agent::ApprovalDecision, mcp::ToolProfile, storage::db::ModelConfig};

use super::{app::UiToAgent, theme};

#[derive(Default)]
pub(super) enum ActiveModal {
    #[default]
    None,
    ModelPicker {
        selected: usize,
        models: Vec<ModelConfig>,
    },
    ToolProfilePicker {
        selected: usize,
    },
    ToolApproval {
        call_id: String,
        name: String,
        args_pretty: String,
        scroll: u16,
    },
}

impl ActiveModal {
    pub(super) fn model_picker_key(&mut self, key: KeyEvent) -> Option<String> {
        let Self::ModelPicker { selected, models } = self else {
            return None;
        };
        match key.code {
            KeyCode::Up | KeyCode::Char('k') if key.modifiers.is_empty() => {
                *selected = selected.saturating_sub(1);
            }
            KeyCode::Down | KeyCode::Char('j') if key.modifiers.is_empty() => {
                *selected = (*selected + 1).min(models.len().saturating_sub(1));
            }
            KeyCode::Enter if key.modifiers.is_empty() => {
                let alias = models.get(*selected).map(|model| model.alias.clone());
                *self = Self::None;
                return alias;
            }
            KeyCode::Esc => *self = Self::None,
            _ => {}
        }
        None
    }

    pub(super) fn tool_modal_key(&mut self, key: KeyEvent) -> Option<UiToAgent> {
        if !key.modifiers.difference(KeyModifiers::SHIFT).is_empty() {
            return None;
        }
        let command = match self {
            Self::ToolProfilePicker { selected } => match key.code {
                KeyCode::Up | KeyCode::Char('k') => {
                    *selected = selected.saturating_sub(1);
                    return None;
                }
                KeyCode::Down | KeyCode::Char('j') => {
                    *selected = (*selected + 1).min(ToolProfile::OPTIONS.len() - 1);
                    return None;
                }
                KeyCode::Enter => Some(UiToAgent::SetToolProfile(ToolProfile::OPTIONS[*selected])),
                KeyCode::Esc => None,
                _ => return None,
            },
            Self::ToolApproval {
                call_id, scroll, ..
            } => {
                let decision = match key.code {
                    KeyCode::Char('y' | 'Y') => ApprovalDecision::Approve,
                    KeyCode::Char('n' | 'N') | KeyCode::Esc => ApprovalDecision::Deny,
                    KeyCode::Char('a' | 'A') => ApprovalDecision::AlwaysAllow,
                    KeyCode::Up => {
                        *scroll = scroll.saturating_sub(1);
                        return None;
                    }
                    KeyCode::Down => {
                        *scroll = scroll.saturating_add(1);
                        return None;
                    }
                    _ => return None,
                };
                if key.kind != KeyEventKind::Press {
                    return None;
                }
                Some(UiToAgent::ToolApprovalResponse {
                    call_id: call_id.clone(),
                    decision,
                })
            }
            _ => return None,
        };
        *self = Self::None;
        command
    }
}

pub(super) fn draw(
    frame: &mut Frame<'_>,
    modal: &mut ActiveModal,
    active_alias: &str,
    profile: ToolProfile,
) {
    let title = match modal {
        ActiveModal::None => return,
        ActiveModal::ModelPicker { .. } => " Choose a model ",
        ActiveModal::ToolProfilePicker { .. } => " Tool profile ",
        ActiveModal::ToolApproval { .. } => " Approve tool call ",
    };

    let approval = matches!(modal, ActiveModal::ToolApproval { .. });
    let (width, height) = if approval { (90, 80) } else { (60, 50) };
    let [area] = Layout::vertical([Constraint::Percentage(height)])
        .flex(Flex::Center)
        .areas(frame.area());
    let [area] = Layout::horizontal([Constraint::Percentage(width)])
        .flex(Flex::Center)
        .areas(area);

    let block = Block::bordered()
        .title(title)
        .style(theme::background())
        .border_style(theme::accent())
        .title_style(theme::accent());
    let inner = block.inner(area);
    frame.render_widget(Clear, area);
    frame.render_widget(block, area);

    match modal {
        ActiveModal::ToolProfilePicker { selected } => {
            let first = (*selected + 1).saturating_sub(usize::from(inner.height));
            for (index, option) in ToolProfile::OPTIONS
                .into_iter()
                .enumerate()
                .skip(first)
                .take(inner.height.into())
            {
                draw_choice(
                    frame,
                    inner,
                    index - first,
                    option.label(),
                    index == *selected,
                    option == profile,
                );
            }
        }
        ActiveModal::ToolApproval {
            name,
            args_pretty,
            scroll,
            ..
        } => {
            let shortcut =
                Paragraph::new("[Y] Approve once  [N] Deny  [A] Always allow for session")
                    .wrap(Wrap { trim: true });
            let shortcut_height = shortcut
                .line_count(inner.width)
                .min(usize::from(inner.height)) as u16;
            let [tool, header, body] = Layout::vertical([
                Constraint::Length(1),
                Constraint::Length(shortcut_height),
                Constraint::Min(1),
            ])
            .areas(inner);
            frame.render_widget(shortcut, header);
            let arguments = Paragraph::new(args_pretty.as_str()).wrap(Wrap { trim: false });
            let maximum = arguments
                .line_count(body.width)
                .saturating_sub(usize::from(body.height));
            *scroll = (*scroll).min(maximum.min(u16::MAX.into()) as u16);
            frame.render_widget(arguments.scroll((*scroll, 0)), body);
            frame.render_widget(Line::styled(name.as_str(), theme::accent()), tool);
        }
        ActiveModal::ModelPicker { selected, models } => {
            let height = usize::from(inner.height);
            let first = (*selected + 1).saturating_sub(height);
            for (index, model) in models.iter().enumerate().skip(first).take(height) {
                draw_choice(
                    frame,
                    inner,
                    index - first,
                    &format!(
                        "{} | {} | {}",
                        model.alias, model.provider, model.context_window
                    ),
                    index == *selected,
                    model.alias == active_alias,
                );
            }
        }
        ActiveModal::None => {}
    }
}

fn draw_choice(
    frame: &mut Frame<'_>,
    mut row: Rect,
    offset: usize,
    label: &str,
    selected: bool,
    active: bool,
) {
    row.y += offset as u16;
    row.height = 1;
    let cursor = if selected { "> " } else { "  " };
    let mut style = if active {
        theme::accent()
    } else {
        Style::new()
    };
    if selected {
        style = style.add_modifier(Modifier::BOLD | Modifier::UNDERLINED);
    }
    frame.render_widget(Line::styled(format!("{cursor}{label}"), style), row);
}
