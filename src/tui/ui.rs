use ratatui::{
    layout::{Constraint, Layout, Rect},
    style::{Modifier, Style},
    text::{Line, Span, Text},
    widgets::{Block, BorderType, Paragraph, Wrap},
    Frame,
};

use super::{
    app::{AppState, Entry},
    modals, theme,
};

const WORDMARK: [&str; 5] = [
    "   ▄█  ▄████       ▄███▄  ▄████  ▄████  █▄  █  █████",
    "    █  █           █   █  █      █      ██  █    █",
    "    █  █      ▀▀▀  █▀▀▀█  █  ▀█  █▀▀▀   █ █ █    █",
    " █  █  █           █   █  █   █  █      █  ██    █",
    " ▀██▀  ▀████       █   █  ▀████  ▀████  █  ▀█    █",
];

const SPINNER: [&str; 4] = ["⠋", "⠙", "⠹", "⠸"];

pub(super) fn regions(area: Rect) -> [Rect; 4] {
    Layout::vertical([
        Constraint::Length(1),
        Constraint::Min(1),
        Constraint::Length(1),
        Constraint::Length(3),
    ])
    .areas(area)
}

pub(super) fn draw(frame: &mut Frame<'_>, app: &mut AppState) {
    let area = frame.area();
    let [header, chat, status, input] = regions(area);
    frame.render_widget(Block::default().style(theme::background()), area);

    let title = Line::from(vec![
        Span::styled(" ◆ jc-agent ", theme::accent().add_modifier(Modifier::BOLD)),
        Span::styled(" / CONSOLE", Style::new().fg(theme::MUTED)),
    ]);
    frame.render_widget(
        Paragraph::new(title).style(Style::new().bg(theme::PANEL)),
        header,
    );

    let transcript = paragraph(transcript(app));
    let lines = transcript.line_count(chat.width);
    let show_startup = app.messages.is_empty()
        || (!app.ready
            && app
                .messages
                .iter()
                .all(|entry| matches!(entry, Entry::Error(_))));
    let transcript_area = if show_startup {
        let [banner, messages] = Layout::vertical([
            Constraint::Min(1),
            Constraint::Length((lines.min(3) as u16).min(chat.height / 2)),
        ])
        .areas(chat);
        draw_startup(frame, banner, app.ready);
        messages
    } else {
        chat
    };
    let offset = app.offset_for_viewport(lines, transcript_area.height);
    frame.render_widget(transcript.scroll((offset, 0)), transcript_area);
    app.update_scroll_bounds(lines, transcript_area.height);

    let muted = Style::new().fg(theme::MUTED);
    let status_line = Line::from(vec![
        Span::styled(
            if app.model_alias.is_empty() {
                "[No model]".into()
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
        Span::styled(
            "F2: Next  Ctrl+M: Models  Ctrl+T: Tools  Ctrl+S: Skill",
            muted,
        ),
    ]);
    frame.render_widget(
        Paragraph::new(status_line).style(Style::new().bg(theme::PANEL)),
        status,
    );

    let focused = matches!(app.modal, modals::ActiveModal::None);
    let border = if focused {
        theme::accent()
    } else {
        Style::new().fg(theme::RULE)
    };
    let title = if app.is_busy {
        let spinner = SPINNER[app.spinner % SPINNER.len()];
        match &app.running_tool {
            Some(name) => format!(" Running tool: {name}... {spinner} "),
            None => format!(" Thinking... {spinner} "),
        }
    } else {
        " Prompt ".into()
    };
    let block = Block::bordered()
        .border_type(BorderType::Rounded)
        .border_style(border)
        .title(title);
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

fn draw_startup(frame: &mut Frame<'_>, area: Rect, has_model: bool) {
    let accent = theme::accent().add_modifier(Modifier::BOLD);
    let mut lines: Vec<_> = if area.width >= 54 && area.height >= 9 {
        WORDMARK
            .into_iter()
            .map(|row| Line::styled(row, accent))
            .collect()
    } else {
        vec![Line::styled("jc-agent", accent)]
    };
    let hint = if has_model {
        "Type a prompt and press Enter"
    } else {
        "Setup: jc-agent model add"
    };
    lines.extend([
        Line::default(),
        Line::styled(hint, Style::new().fg(theme::MUTED)),
    ]);
    let inset = area.height.saturating_sub(lines.len() as u16) / 2;
    let centered = Rect::new(area.x, area.y + inset, area.width, area.height - inset);
    frame.render_widget(Paragraph::new(lines).centered(), centered);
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
