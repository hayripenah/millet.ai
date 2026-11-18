use crate::session::Session;
use crate::syntax::{filter_commands, tokenize_input, MenuEntry, TokenKind};
use crate::theme::Theme;
use crate::ui;
use crossterm::event::{
    self, DisableFocusChange, EnableFocusChange, Event, KeyCode, KeyEventKind, KeyModifiers,
};
use crossterm::terminal::{disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen};
use crossterm::ExecutableCommand;
use millet_core::{Agent, Thinking};
use ratatui::layout::{Alignment, Constraint, Direction, Layout, Rect};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, Clear, List, ListItem, Paragraph, Wrap};
use ratatui::{DefaultTerminal, Frame};
use std::io::{self, stdout};
use std::time::{Duration, Instant};

pub fn run(agent: Agent<Thinking>) -> io::Result<()> {
    enable_raw_mode()?;
    stdout().execute(EnterAlternateScreen)?;
    let _ = stdout().execute(EnableFocusChange);
    let mut terminal = ratatui::init();
    let result = run_app(&mut terminal, Session::new(agent));
    ratatui::restore();
    let _ = stdout().execute(DisableFocusChange);
    stdout().execute(LeaveAlternateScreen)?;
    disable_raw_mode()?;
    result
}

fn run_app(terminal: &mut DefaultTerminal, mut session: Session) -> io::Result<()> {
    let theme = Theme::default_theme();
    let mut input = String::new();
    let mut last_input = String::new();
    let mut scrollback: Vec<ChatLine> = Vec::new();
    let mut suggest_idx: usize = 0;
    let mut focused = true;
    let mut cursor_on = true;
    let mut last_blink = Instant::now();
    loop {
        if focused {
            if last_blink.elapsed() >= Duration::from_millis(530) {
                cursor_on = !cursor_on;
                last_blink = Instant::now();
            }
        } else {
            cursor_on = true; // static dim caret while blurred
        }
        let suggestions = slash_suggestions(&input);
        if suggest_idx >= suggestions.len() && !suggestions.is_empty() {
            suggest_idx = suggestions.len() - 1;
        }
        if suggestions.is_empty() {
            suggest_idx = 0;
        }

        terminal.draw(|frame| {
            draw(
                frame,
                &theme,
                &session,
                &input,
                &scrollback,
                &suggestions,
                suggest_idx,
                cursor_on,
                focused,
            )
        })?;

        if !event::poll(Duration::from_millis(120))? {
            continue;
        }
        match event::read()? {
            Event::FocusGained => {
                focused = true;
                cursor_on = true;
                last_blink = Instant::now();
                continue;
            }
            Event::FocusLost => {
                focused = false;
                cursor_on = true;
                continue;
            }
            Event::Key(key) => {
                if key.kind != KeyEventKind::Press && key.kind != KeyEventKind::Repeat {
                    continue;
                }
                match key.code {
                    KeyCode::Esc => break,
                    KeyCode::Char('c') if key.modifiers.contains(KeyModifiers::CONTROL) => break,
                    KeyCode::Char('l') if key.modifiers.contains(KeyModifiers::CONTROL) => {
                        scrollback.clear();
                        scrollback.push(ChatLine::system(ui::cleared(session.lang())));
                    }
                    KeyCode::Left if input.is_empty() => {
                        toggle_last_section(&mut scrollback, false);
                    }
                    KeyCode::Right if input.is_empty() => {
                        toggle_last_section(&mut scrollback, true);
                    }
                    KeyCode::Up => {
                        if !suggestions.is_empty() {
                            suggest_idx = suggest_idx.saturating_sub(1);
                        } else if input.is_empty() && !last_input.is_empty() {
                            input = last_input.clone();
                        }
                    }
                    KeyCode::Down => {
                        if !suggestions.is_empty() && suggest_idx + 1 < suggestions.len() {
                            suggest_idx += 1;
                        }
                    }
                    KeyCode::Tab => {
                        if let Some(entry) = suggestions.get(suggest_idx) {
                            input = format!("{} ", entry.cmd);
                            suggest_idx = 0;
                        }
                    }
                    KeyCode::Enter => {
                        if !suggestions.is_empty() && input.starts_with('/') && !input.contains(' ')
                        {
                            if let Some(entry) = suggestions.get(suggest_idx) {
                                input = if entry.flags.is_empty() {
                                    entry.cmd.to_owned()
                                } else {
                                    format!("{} ", entry.cmd)
                                };
                                if !entry.flags.is_empty() {
                                    suggest_idx = 0;
                                    continue;
                                }
                            }
                        }
                        let line = input.trim().to_owned();
                        input.clear();
                        suggest_idx = 0;
                        if line.is_empty() {
                            continue;
                        }
                        last_input = line.clone();
                        scrollback.push(ChatLine::user(line.clone()));
                        let quit = session.dispatch(&line);
                        push_agent_logs(&mut scrollback, session.take_log(), session.lang());
                        trim_scrollback(&mut scrollback, 400);
                        if quit {
                            break;
                        }
                    }
                    KeyCode::Backspace => {
                        input.pop();
                        suggest_idx = 0;
                    }
                    KeyCode::Char(c) => {
                        // Explicitly accept space and all printable chars (Press + Repeat).
                        input.push(c);
                        suggest_idx = 0;
                    }
                    _ => {}
                }
            }
            _ => {}
        }
    }
    Ok(())
}

fn slash_suggestions(input: &str) -> Vec<&'static MenuEntry> {
    // Do not trim: a typed space must dismiss the popup and remain visible in the buffer.
    if !input.starts_with('/') || input.chars().any(|c| c.is_whitespace()) {
        return Vec::new();
    }
    filter_commands(input)
}

fn is_activity_detail(msg: &str) -> bool {
    msg.starts_with("planned:")
        || msg.starts_with("origin=")
        || msg.starts_with("  [")
        || msg.starts_with("code crystal")
        || msg.starts_with("learned=")
        || msg.starts_with("taught=")
        || msg.starts_with("mode=")
        || msg.starts_with('$')
        || msg.starts_with("exit=")
        || msg.starts_with("ok")
        || msg.starts_with("failed")
        || msg.starts_with("draft ")
        || msg.starts_with("pending ")
        || msg.starts_with("approved")
        || msg.starts_with("onaylandı")
        || msg.starts_with("beyin:")
        || msg.starts_with("brain:")
        || msg.starts_with("yetki:")
        || msg.starts_with("privilege:")
        || msg.starts_with("modül ")
        || msg.starts_with("module ")
        || msg.starts_with("modüller:")
        || msg.starts_with("modules:")
        || msg.starts_with("--y ")
}

fn activity_title(lang: millet_chat::Lang, first: &str) -> String {
    let kind = if first.starts_with("planned:") || first.starts_with("code crystal") {
        match lang {
            millet_chat::Lang::Tr => "planlama",
            millet_chat::Lang::En => "planning",
        }
    } else if first.starts_with("learned=") || first.starts_with("taught=") {
        match lang {
            millet_chat::Lang::Tr => "öğrenme",
            millet_chat::Lang::En => "learning",
        }
    } else if first.starts_with('$') || first.starts_with("exit=") {
        match lang {
            millet_chat::Lang::Tr => "çalıştırma",
            millet_chat::Lang::En => "execution",
        }
    } else {
        match lang {
            millet_chat::Lang::Tr => "düşünme",
            millet_chat::Lang::En => "thinking",
        }
    };
    format!("{kind} · {first}")
}

fn push_agent_logs(scrollback: &mut Vec<ChatLine>, logs: Vec<String>, lang: millet_chat::Lang) {
    let mut i = 0;
    while i < logs.len() {
        if is_activity_detail(&logs[i]) {
            let title = activity_title(lang, &logs[i]);
            let mut body = vec![logs[i].clone()];
            i += 1;
            while i < logs.len() && is_activity_detail(&logs[i]) {
                body.push(logs[i].clone());
                i += 1;
            }
            let open = body.len() <= 3;
            scrollback.push(ChatLine::Section { title, body, open });
        } else {
            let msg = &logs[i];
            let planish = msg.starts_with("  /")
                || msg.starts_with("Describe a task")
                || msg.starts_with("Düz metinle")
                || msg.starts_with("Approve ")
                || msg.starts_with("Onay ")
                || msg.starts_with("cancelled")
                || msg.starts_with("arayüz dili")
                || msg.starts_with("UI language");
            if planish {
                scrollback.push(ChatLine::agent(msg.clone()));
            } else {
                scrollback.push(ChatLine::reply(msg.clone()));
            }
            i += 1;
        }
    }
}

fn toggle_last_section(scrollback: &mut [ChatLine], open: bool) {
    for line in scrollback.iter_mut().rev() {
        if let ChatLine::Section { open: o, .. } = line {
            *o = open;
            break;
        }
    }
}

fn trim_scrollback(scrollback: &mut Vec<ChatLine>, max: usize) {
    if scrollback.len() > max {
        let drop_n = scrollback.len() - max;
        scrollback.drain(0..drop_n);
    }
}

#[derive(Clone)]
enum ChatLine {
    User(String),
    Agent(String),
    Reply(String),
    System(String),
    Section {
        title: String,
        body: Vec<String>,
        open: bool,
    },
}

impl ChatLine {
    fn user(s: impl Into<String>) -> Self {
        Self::User(s.into())
    }
    fn agent(s: impl Into<String>) -> Self {
        Self::Agent(s.into())
    }
    fn reply(s: impl Into<String>) -> Self {
        Self::Reply(s.into())
    }
    fn system(s: impl Into<String>) -> Self {
        Self::System(s.into())
    }

    fn flat_items<'a>(&'a self, theme: &Theme) -> Vec<ListItem<'a>> {
        match self {
            // Dim boxed prompt (opencode-style left bar); no "you" prefix.
            Self::User(s) => {
                let width = s.chars().count().clamp(12, 56);
                let rule: String = "─".repeat(width);
                vec![
                    ListItem::new(Line::from(Span::styled(
                        format!("┌{rule}"),
                        theme.user_box(),
                    ))),
                    ListItem::new(Line::from(vec![
                        Span::styled("│ ", theme.user_box()),
                        Span::styled(s.as_str(), theme.user()),
                    ])),
                    ListItem::new(Line::from(Span::styled(
                        format!("└{rule}"),
                        theme.user_box(),
                    ))),
                ]
            }
            Self::Agent(s) => vec![ListItem::new(Line::from(vec![
                Span::styled("  ·  ", theme.agent()),
                Span::styled(s.as_str(), theme.agent()),
            ]))],
            Self::Reply(s) => vec![ListItem::new(Line::from(vec![
                Span::styled("  ", theme.reply()),
                Span::styled(s.as_str(), theme.reply()),
            ]))],
            Self::System(s) => {
                vec![ListItem::new(Line::from(Span::styled(s.as_str(), theme.system())))]
            }
            Self::Section { title, body, open } => {
                let chevron = if *open { "▼ " } else { "▶ " };
                let mut items = vec![ListItem::new(Line::from(vec![
                    Span::styled(chevron, theme.section()),
                    Span::styled(title.as_str(), theme.section()),
                ]))];
                if *open {
                    for line in body {
                        items.push(ListItem::new(Line::from(vec![
                            Span::styled("    ", theme.agent()),
                            Span::styled(line.as_str(), theme.agent()),
                        ])));
                    }
                }
                items
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn draw(
    frame: &mut Frame,
    theme: &Theme,
    session: &Session,
    input: &str,
    scrollback: &[ChatLine],
    suggestions: &[&MenuEntry],
    suggest_idx: usize,
    cursor_on: bool,
    focused: bool,
) {
    let home = session.show_home() && scrollback.is_empty();
    let show_plan = session.has_pending() || !session.is_thinking();

    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints(if home {
            [
                Constraint::Length(10),
                Constraint::Min(3),
                Constraint::Length(1),
                Constraint::Length(3),
                Constraint::Length(1),
            ]
            .as_slice()
        } else if show_plan {
            [
                Constraint::Length(3),
                Constraint::Min(5),
                Constraint::Length(6),
                Constraint::Length(1),
                Constraint::Length(3),
                Constraint::Length(1),
            ]
            .as_slice()
        } else {
            [
                Constraint::Length(3),
                Constraint::Min(6),
                Constraint::Length(1),
                Constraint::Length(3),
                Constraint::Length(1),
            ]
            .as_slice()
        })
        .split(frame.area());

    render_brand(frame, chunks[0], theme, session, home);

    if home {
        let tip = Paragraph::new(Line::from(Span::styled(
            format!("  {}", ui::splash_tip(session.lang())),
            theme.system(),
        )));
        frame.render_widget(tip, chunks[1]);
        render_hint(frame, chunks[2], theme, &session.hint_line());
        render_input(frame, chunks[3], theme, session, input, cursor_on, focused);
        render_footer(frame, chunks[4], theme, session);
        render_suggest_popup(
            frame,
            chunks[3],
            theme,
            session,
            suggestions,
            suggest_idx,
        );
        return;
    }

    let chat_area = chunks[1];
    let visible = chat_area.height.saturating_sub(2) as usize;
    let mut flat: Vec<ListItem> = Vec::new();
    for line in scrollback {
        flat.extend(line.flat_items(theme));
    }
    let chat_items: Vec<ListItem> = flat
        .into_iter()
        .rev()
        .take(visible)
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect();
    let chat = List::new(chat_items).block(
        Block::default()
            .borders(Borders::ALL)
            .border_style(theme.border())
            .title(Span::styled(ui::chat_title(session.lang()), theme.subtitle())),
    );
    frame.render_widget(chat, chat_area);

    let (hint_i, input_i, foot_i) = if show_plan {
        let steps: Vec<ListItem> = session
            .panel_steps()
            .into_iter()
            .map(ListItem::new)
            .collect();
        let executing = !session.is_thinking();
        let pending = session.has_pending();
        let title = if executing { " plan " } else { " plan (--y / --n) " };
        let plan = List::new(steps).block(
            Block::default()
                .borders(Borders::ALL)
                .border_style(theme.plan_title(pending, executing))
                .title(Span::styled(title, theme.plan_title(pending, executing))),
        );
        frame.render_widget(plan, chunks[2]);
        (3usize, 4usize, 5usize)
    } else {
        (2usize, 3usize, 4usize)
    };

    render_hint(frame, chunks[hint_i], theme, &session.hint_line());
    render_input(
        frame,
        chunks[input_i],
        theme,
        session,
        input,
        cursor_on,
        focused,
    );
    render_footer(frame, chunks[foot_i], theme, session);
    render_suggest_popup(
        frame,
        chunks[input_i],
        theme,
        session,
        suggestions,
        suggest_idx,
    );
}

fn render_brand(frame: &mut Frame, area: Rect, theme: &Theme, session: &Session, home: bool) {
    let ver = env!("CARGO_PKG_VERSION");
    let mut lines = Vec::new();
    if home {
        for row in ui::ascii_logo() {
            lines.push(
                Line::from(Span::styled(*row, theme.title())).alignment(Alignment::Center),
            );
        }
        lines.push(Line::from(""));
        lines.push(
            Line::from(Span::styled(
                format!("v{ver} · {}", ui::tagline(session.lang())),
                theme.subtitle(),
            ))
            .alignment(Alignment::Center),
        );
    } else {
        lines.push(
            Line::from(Span::styled(ui::brand(), theme.title())).alignment(Alignment::Center),
        );
        let badges = session.status_line();
        if !badges.is_empty() {
            lines.push(
                Line::from(Span::styled(badges, theme.module())).alignment(Alignment::Center),
            );
        }
    }
    let block = Block::default()
        .borders(Borders::BOTTOM)
        .border_style(theme.border());
    frame.render_widget(Paragraph::new(lines).block(block), area);
}

fn render_hint(frame: &mut Frame, area: Rect, theme: &Theme, hint: &str) {
    frame.render_widget(
        Paragraph::new(Line::from(Span::styled(format!(" {hint}"), theme.hint()))),
        area,
    );
}

fn render_footer(frame: &mut Frame, area: Rect, theme: &Theme, session: &Session) {
    frame.render_widget(
        Paragraph::new(Line::from(Span::styled(
            ui::footer(session.lang()),
            theme.hint(),
        ))),
        area,
    );
}

fn render_input(
    frame: &mut Frame,
    area: Rect,
    theme: &Theme,
    session: &Session,
    input: &str,
    cursor_on: bool,
    focused: bool,
) {
    let caret_style = if focused {
        theme.cursor()
    } else {
        theme.cursor_blur()
    };
    let show_caret = if focused { cursor_on } else { true };
    let badges = session.module_badges();
    let mut spans = Vec::new();
    if !badges.is_empty() {
        spans.push(Span::styled(format!("{badges} "), theme.module()));
    }
    spans.push(Span::styled(session.input_prompt(), theme.prompt()));
    if input.is_empty() {
        if show_caret {
            spans.push(Span::styled("█", caret_style));
        } else {
            spans.push(Span::raw(" "));
        }
        // Placeholder after caret — ghost only; caret stays at insert point.
        spans.push(Span::styled(
            format!(" {}", ui::placeholder(session.lang())),
            theme.system(),
        ));
    } else {
        for tok in tokenize_input(input) {
            let style = match tok.kind {
                TokenKind::Command => theme.command(),
                TokenKind::Flag => theme.flag(),
                TokenKind::Value => theme.value(),
                TokenKind::Text => theme.text(),
            };
            spans.push(Span::styled(tok.text, style));
        }
        if show_caret {
            spans.push(Span::styled("█", caret_style));
        }
    }
    let input_line = Paragraph::new(Line::from(spans))
        .wrap(Wrap { trim: false })
        .block(
            Block::default()
                .borders(Borders::ALL)
                .border_style(theme.input_border())
                .title(Span::styled(
                    ui::prompt_title(session.lang()),
                    theme.subtitle(),
                )),
        );
    frame.render_widget(input_line, area);
}

fn render_suggest_popup(
    frame: &mut Frame,
    input_area: Rect,
    theme: &Theme,
    session: &Session,
    suggestions: &[&MenuEntry],
    suggest_idx: usize,
) {
    if suggestions.is_empty() {
        return;
    }
    let height = (suggestions.len() as u16).saturating_add(2).min(10);
    let width = input_area.width.min(56).max(24);
    let y = input_area.y.saturating_sub(height);
    let area = Rect {
        x: input_area.x,
        y,
        width,
        height,
    };
    frame.render_widget(Clear, area);
    let items: Vec<ListItem> = suggestions
        .iter()
        .enumerate()
        .map(|(i, e)| {
            let mark = if i == suggest_idx { "› " } else { "  " };
            let line = if e.flags.is_empty() {
                Line::from(vec![
                    Span::styled(mark, theme.prompt()),
                    Span::styled(e.cmd, theme.command()),
                    Span::raw("  "),
                    Span::styled(e.desc(session.lang()), theme.menu_desc()),
                ])
            } else {
                Line::from(vec![
                    Span::styled(mark, theme.prompt()),
                    Span::styled(e.cmd, theme.command()),
                    Span::raw("  "),
                    Span::styled(e.desc(session.lang()), theme.menu_desc()),
                    Span::raw("  "),
                    Span::styled(e.flags, theme.flag()),
                ])
            };
            ListItem::new(line)
        })
        .collect();
    let list = List::new(items).block(
        Block::default()
            .borders(Borders::ALL)
            .border_style(theme.input_border())
            .title(Span::styled(
                ui::commands_title(session.lang()),
                theme.subtitle(),
            )),
    );
    frame.render_widget(list, area);
}
