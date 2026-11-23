use ratatui::{
    layout::{Constraint, Layout, Rect},
    style::{Modifier, Style},
    text::{Line, Span, Text},
    widgets::{Block, Paragraph, Wrap},
    Frame,
};

use super::{
    app::{AppState, Entry},
    modals, theme,
};

const SPINNER: [&str; 4] = ["⠋", "⠙", "⠹", "⠸"];

pub(super) fn regions(area: Rect) -> [Rect; 3] {
    Layout::vertical([
        Constraint::Min(5),
        Constraint::Length(1),
        Constraint::Length(3),
    ])
    .areas(area)
}

pub(super) fn draw(frame: &mut Frame<'_>, app: &mut AppState) {
    let area = frame.area();
    let [chat, status, input] = regions(area);
    frame.render_widget(Block::default().style(theme::background()), area);

    let transcript = paragraph(transcript(app));
    let lines = transcript.line_count(chat.width);
    let offset = app.offset_for_viewport(lines, chat.height);
    frame.render_widget(transcript.scroll((offset, 0)), chat);
    app.update_scroll_bounds(lines, chat.height);

    let muted = Style::new().fg(theme::MUTED);
    let status_line = Line::from(vec![
        Span::styled(
            if app.model_alias.is_empty() {
                "[Loading]".into()
            } else {
                format!("[{}]", app.model_alias)
            },
            theme::accent().add_modifier(Modifier::BOLD),
        ),
        Span::raw(format!(
            " | {} | Tools: {} ({}) | Tokens: {} | ",
            app.provider,
            app.active_count,
            app.profile.label(),
            app.total_tokens,
        )),
        Span::styled("F2: Next  Ctrl+M/Alt+M: Models  Ctrl+T: Tools", muted),
    ]);
    frame.render_widget(status_line, status);

    let focused = matches!(app.modal, modals::ActiveModal::None);
    let border = if focused { theme::accent() } else { muted };
    let title = if app.is_busy {
        let spinner = SPINNER[app.spinner % SPINNER.len()];
        match &app.running_tool {
            Some(name) => format!(" Running tool: {name}... {spinner} "),
            None => format!(" Thinking... {spinner} "),
        }
    } else {
        " Input ".into()
    };
    let block = Block::bordered().border_style(border).title(title);
    let inner = block.inner(input);
    let mut text = Text::from(app.input.split('\n').map(Line::raw).collect::<Vec<_>>());
    if focused {
        let cursor = Span::styled(" ", theme::accent().add_modifier(Modifier::REVERSED));
        if let Some(line) = text.lines.last_mut() {
            line.spans.push(cursor);
        } else {
            text.lines.push(Line::from(cursor));
        }
    }
    let prompt = paragraph(text);
    let offset = prompt
        .line_count(inner.width)
        .saturating_sub(usize::from(inner.height));
    frame.render_widget(block, input);
    frame.render_widget(
        prompt.scroll((offset.min(u16::MAX.into()) as u16, 0)),
        inner,
    );
    modals::draw(frame, &mut app.modal, &app.model_alias, app.profile);
}

fn paragraph(text: Text<'_>) -> Paragraph<'_> {
    Paragraph::new(text).wrap(Wrap { trim: false })
}

fn transcript(app: &AppState) -> Text<'_> {
    let mut lines = Vec::new();
    for entry in &app.messages {
        let (tag, style, text) = match entry {
            Entry::User(text) => ("User: ", theme::USER_TAG, text),
            Entry::Assistant(text) => ("Assistant: ", theme::ASSISTANT_TAG, text),
            Entry::Tool(text) => ("[tool] ", theme::TOOL_TAG, text),
            Entry::Error(text) => ("Error: ", theme::USER_TAG, text),
        };
        let mut parts = text.split('\n');
        lines.push(Line::from(vec![
            Span::styled(tag, style),
            Span::raw(parts.next().unwrap_or_default()),
        ]));
        lines.extend(parts.map(Line::raw));
    }
    Text::from(lines)
}
