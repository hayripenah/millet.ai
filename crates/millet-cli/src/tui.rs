use crate::session::Session;
use crate::syntax::{command_menu, tokenize_input, TokenKind};
use crate::theme::Theme;
use crossterm::event::{self, Event, KeyCode, KeyEventKind, KeyModifiers};
use crossterm::terminal::{disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen};
use crossterm::ExecutableCommand;
use millet_core::{Agent, Thinking};
use ratatui::layout::{Alignment, Constraint, Direction, Layout, Rect};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, List, ListItem, Paragraph, Wrap};
use ratatui::{DefaultTerminal, Frame};
use std::io::{self, stdout};

pub fn run(agent: Agent<Thinking>) -> io::Result<()> {
    enable_raw_mode()?;
    stdout().execute(EnterAlternateScreen)?;
    let mut terminal = ratatui::init();
    let result = run_app(&mut terminal, Session::new(agent));
    ratatui::restore();
    stdout().execute(LeaveAlternateScreen)?;
    disable_raw_mode()?;
    result
}

fn run_app(terminal: &mut DefaultTerminal, mut session: Session) -> io::Result<()> {
    let theme = Theme::default_theme();
    let mut input = String::new();
    let mut last_input = String::new();
    let mut scrollback: Vec<ChatLine> = Vec::new();
    loop {
        terminal.draw(|frame| draw(frame, &theme, &session, &input, &scrollback))?;
        let Event::Key(key) = event::read()? else {
            continue;
        };
        if key.kind != KeyEventKind::Press {
            continue;
        }
        match key.code {
            KeyCode::Esc => break,
            KeyCode::Char('c') if key.modifiers.contains(KeyModifiers::CONTROL) => break,
            KeyCode::Char('l') if key.modifiers.contains(KeyModifiers::CONTROL) => {
                scrollback.clear();
                scrollback.push(ChatLine::system("cleared"));
            }
            KeyCode::Up => {
                if input.is_empty() && !last_input.is_empty() {
                    input = last_input.clone();
                }
            }
            KeyCode::Enter => {
                let line = input.trim().to_owned();
                input.clear();
                if line.is_empty() {
                    continue;
                }
                last_input = line.clone();
                scrollback.push(ChatLine::user(line.clone()));
                let quit = session.dispatch(&line);
                for msg in session.take_log() {
                    scrollback.push(classify_agent_line(&msg));
                }
                trim_scrollback(&mut scrollback, 400);
                if quit {
                    break;
                }
            }
            KeyCode::Backspace => {
                input.pop();
            }
            KeyCode::Char(c) => input.push(c),
            _ => {}
        }
    }
    Ok(())
}

fn classify_agent_line(msg: &str) -> ChatLine {
    let planish = msg.starts_with("planned:")
        || msg.starts_with("origin=")
        || msg.starts_with("  [")
        || msg.starts_with("y = ")
        || msg.starts_with("learned=")
        || msg.starts_with("mode=")
        || msg.starts_with('$')
        || msg.starts_with("exit=")
        || msg.starts_with("ok")
        || msg.starts_with("failed")
        || msg.starts_with("draft ")
        || msg.starts_with("pending ")
        || msg.starts_with("approved")
        || msg.starts_with("cancelled")
        || msg.starts_with("  /")
        || msg.starts_with("Describe a task")
        || msg.starts_with("Approve shortcuts");
    if planish || msg.starts_with("code crystal") || msg.starts_with("taught=") {
        ChatLine::agent(msg.to_owned())
    } else {
        ChatLine::reply(msg.to_owned())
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

    fn as_list_item<'a>(&'a self, theme: &Theme) -> ListItem<'a> {
        match self {
            Self::User(s) => ListItem::new(Line::from(vec![
                Span::styled("you  ", theme.user()),
                Span::styled(s.as_str(), theme.text()),
            ])),
            Self::Agent(s) => ListItem::new(Line::from(vec![
                Span::styled("  ·  ", theme.agent()),
                Span::styled(s.as_str(), theme.agent()),
            ])),
            Self::Reply(s) => ListItem::new(Line::from(vec![
                Span::styled("mil  ", theme.prompt()),
                Span::styled(s.as_str(), theme.reply()),
            ])),
            Self::System(s) => ListItem::new(Line::from(Span::styled(s.as_str(), theme.system()))),
        }
    }
}

fn draw(
    frame: &mut Frame,
    theme: &Theme,
    session: &Session,
    input: &str,
    scrollback: &[ChatLine],
) {
    let home = session.show_home_menu() && scrollback.is_empty();
    let show_plan = session.has_pending() || !session.is_thinking();

    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints(if home {
            [
                Constraint::Length(6),
                Constraint::Min(8),
                Constraint::Length(1),
                Constraint::Length(3),
                Constraint::Length(1),
            ]
            .as_slice()
        } else if show_plan {
            [
                Constraint::Length(5),
                Constraint::Min(5),
                Constraint::Length(6),
                Constraint::Length(1),
                Constraint::Length(3),
                Constraint::Length(1),
            ]
            .as_slice()
        } else {
            [
                Constraint::Length(5),
                Constraint::Min(6),
                Constraint::Length(1),
                Constraint::Length(3),
                Constraint::Length(1),
            ]
            .as_slice()
        })
        .split(frame.area());

    render_brand(frame, chunks[0], theme, session);

    if home {
        render_menu(frame, chunks[1], theme);
        render_hint(frame, chunks[2], theme, &session.hint_line());
        render_input(frame, chunks[3], theme, session.input_prompt(), input);
        render_footer(frame, chunks[4], theme);
        return;
    }

    let chat_idx = 1usize;
    let chat_area = chunks[chat_idx];
    let visible = chat_area.height.saturating_sub(2) as usize;
    let chat_items: Vec<ListItem> = scrollback
        .iter()
        .rev()
        .take(visible)
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .map(|line| line.as_list_item(theme))
        .collect();
    let chat = List::new(chat_items).block(
        Block::default()
            .borders(Borders::ALL)
            .border_style(theme.border())
            .title(Span::styled(" chat ", theme.subtitle())),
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
        let title = if executing {
            " plan · running "
        } else {
            " plan (y / n) "
        };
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
    render_input(frame, chunks[input_i], theme, session.input_prompt(), input);
    render_footer(frame, chunks[foot_i], theme);
}

fn render_brand(frame: &mut Frame, area: Rect, theme: &Theme, session: &Session) {
    let ver = env!("CARGO_PKG_VERSION");
    let lines = vec![
        Line::from(Span::styled("  M I L L E T", theme.title())).alignment(Alignment::Center),
        Line::from(Span::styled(
            format!("v{ver} · local edge agent"),
            theme.subtitle(),
        ))
        .alignment(Alignment::Center),
        Line::from(Span::styled(
            format!("  {}", session.status_line()),
            theme.status(),
        ))
        .alignment(Alignment::Center),
    ];
    let block = Block::default()
        .borders(Borders::BOTTOM)
        .border_style(theme.border());
    frame.render_widget(Paragraph::new(lines).block(block), area);
}

fn render_menu(frame: &mut Frame, area: Rect, theme: &Theme) {
    let mut lines: Vec<Line> = vec![
        Line::from(Span::styled(
            "  Describe a task to get started, or use /commands with --flags",
            theme.system(),
        )),
        Line::from(""),
    ];
    for entry in command_menu().iter().take(12) {
        let mut spans = vec![
            Span::raw("  "),
            Span::styled(format!("{:<12}", entry.cmd), theme.command()),
            Span::styled(entry.desc, theme.menu_desc()),
        ];
        if !entry.flags.is_empty() {
            spans.push(Span::raw("  "));
            for flag in entry.flags.split_whitespace() {
                spans.push(Span::styled(format!("{flag} "), theme.flag()));
            }
        }
        lines.push(Line::from(spans));
    }
    lines.push(Line::from(""));
    lines.push(Line::from(vec![
        Span::raw("  "),
        Span::styled("/help", theme.command()),
        Span::styled(" for the full list", theme.system()),
    ]));
    let menu = Paragraph::new(lines).block(
        Block::default()
            .borders(Borders::ALL)
            .border_style(theme.border())
            .title(Span::styled(" commands ", theme.subtitle())),
    );
    frame.render_widget(menu, area);
}

fn render_hint(frame: &mut Frame, area: Rect, theme: &Theme, hint: &str) {
    frame.render_widget(
        Paragraph::new(Line::from(Span::styled(format!(" {hint}"), theme.hint()))),
        area,
    );
}

fn render_footer(frame: &mut Frame, area: Rect, theme: &Theme) {
    frame.render_widget(
        Paragraph::new(Line::from(Span::styled(
            " enter send · ctrl+c exit · ctrl+l clear ",
            theme.hint(),
        ))),
        area,
    );
}

fn render_input(frame: &mut Frame, area: Rect, theme: &Theme, prompt: &str, input: &str) {
    let mut spans = vec![Span::styled(prompt, theme.prompt())];
    if input.is_empty() {
        spans.push(Span::styled(
            "type a task or /command --flag value",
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
    }
    spans.push(Span::styled("█", theme.cursor()));
    let input_line = Paragraph::new(Line::from(spans))
        .wrap(Wrap { trim: false })
        .block(
            Block::default()
                .borders(Borders::ALL)
                .border_style(theme.input_border())
                .title(Span::styled(" prompt ", theme.subtitle())),
        );
    frame.render_widget(input_line, area);
}
