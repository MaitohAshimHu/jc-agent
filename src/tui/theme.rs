use ratatui::style::{Color, Modifier, Style};

pub(super) const BG: Color = Color::Rgb(9, 8, 10);
pub(super) const FG: Color = Color::Rgb(240, 240, 245);
pub(super) const MUTED: Color = Color::Rgb(130, 135, 145);
pub(super) const RED: Color = Color::Rgb(255, 78, 90);

pub(super) const USER_TAG: Style = Style::new().fg(RED).add_modifier(Modifier::BOLD);
pub(super) const ASSISTANT_TAG: Style = Style::new().fg(FG).add_modifier(Modifier::BOLD);
pub(super) const TOOL_TAG: Style = Style::new().fg(MUTED).add_modifier(Modifier::BOLD);

pub(super) fn background() -> Style {
    Style::new().bg(BG).fg(FG)
}

pub(super) fn accent() -> Style {
    Style::new().fg(RED)
}

pub(super) const PANEL: Color = Color::Rgb(27, 13, 17);
pub(super) const RULE: Color = Color::Rgb(116, 45, 53);
