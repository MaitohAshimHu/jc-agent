use ratatui::style::{Color, Modifier, Style};

pub(super) const BG: Color = Color::Rgb(15, 15, 18);
pub(super) const FG: Color = Color::Rgb(240, 240, 245);
pub(super) const MUTED: Color = Color::Rgb(130, 135, 145);
pub(super) const CORAL: Color = Color::Rgb(255, 107, 107);

pub(super) const USER_TAG: Style = Style::new().fg(CORAL).add_modifier(Modifier::BOLD);
pub(super) const ASSISTANT_TAG: Style = Style::new().fg(FG).add_modifier(Modifier::BOLD);
pub(super) const TOOL_TAG: Style = Style::new().fg(MUTED).add_modifier(Modifier::BOLD);

pub(super) fn background() -> Style {
    Style::new().bg(BG).fg(FG)
}

pub(super) fn accent() -> Style {
    Style::new().fg(CORAL)
}
