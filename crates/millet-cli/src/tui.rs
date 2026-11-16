use crate::session::Session;
use crossterm::event::{self, Event, KeyCode, KeyEventKind, KeyModifiers};
use crossterm::terminal::{disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen};
use crossterm::ExecutableCommand;
use millet_core::{Agent, Thinking};
use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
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
    let mut input = String::new();
    let mut last_input = String::new();
    let mut scrollback: Vec<ChatLine> = vec![
        ChatLine::system("millet — describe a task, or /help for commands"),
        ChatLine::system("y confirms a plan · n cancels · Esc / Ctrl+C quits"),
    ];
    loop {
        terminal.draw(|frame| draw(frame, &session, &input, &scrollback))?;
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
                    scrollback.push(ChatLine::agent(msg));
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
    System(String),
}

impl ChatLine {
    fn user(s: impl Into<String>) -> Self {
        Self::User(s.into())
    }
    fn agent(s: impl Into<String>) -> Self {
        Self::Agent(s.into())
    }
    fn system(s: impl Into<String>) -> Self {
        Self::System(s.into())
    }

    fn as_list_item(&self) -> ListItem<'_> {
        match self {
            Self::User(s) => ListItem::new(Line::from(vec![
                Span::styled("you  ", Style::default().fg(Color::Cyan).add_modifier(Modifier::BOLD)),
                Span::raw(s.as_str()),
            ])),
            Self::Agent(s) => ListItem::new(Line::from(vec![
                Span::styled("  ·  ", Style::default().fg(Color::DarkGray)),
                Span::raw(s.as_str()),
            ])),
            Self::System(s) => ListItem::new(Line::from(Span::styled(
                s.as_str(),
                Style::default().fg(Color::DarkGray).add_modifier(Modifier::ITALIC),
            ))),
        }
    }
}

fn draw(frame: &mut Frame, session: &Session, input: &str, scrollback: &[ChatLine]) {
    let show_plan = session.has_pending() || !session.is_thinking();
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints(if show_plan {
            [
                Constraint::Length(3),
                Constraint::Min(6),
                Constraint::Length(7),
                Constraint::Length(1),
                Constraint::Length(3),
            ]
            .as_slice()
        } else {
            [
                Constraint::Length(3),
                Constraint::Min(8),
                Constraint::Length(1),
                Constraint::Length(3),
            ]
            .as_slice()
        })
        .split(frame.area());

    let status = Paragraph::new(Line::from(vec![
        Span::styled(
            " millet.ai ",
            Style::default()
                .fg(Color::Black)
                .bg(Color::Green)
                .add_modifier(Modifier::BOLD),
        ),
        Span::raw(" "),
        Span::raw(session.status_line()),
    ]))
    .block(Block::default().borders(Borders::ALL));
    frame.render_widget(status, chunks[0]);

    let chat_area = chunks[1];
    let visible = chat_area.height.saturating_sub(2) as usize;
    let chat_items: Vec<ListItem> = scrollback
        .iter()
        .rev()
        .take(visible)
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .map(ChatLine::as_list_item)
        .collect();
    let chat = List::new(chat_items).block(
        Block::default()
            .borders(Borders::ALL)
            .title("chat"),
    );
    frame.render_widget(chat, chat_area);

    let (hint_idx, input_idx) = if show_plan {
        let steps: Vec<ListItem> = session
            .panel_steps()
            .into_iter()
            .map(ListItem::new)
            .collect();
        let title = if session.is_thinking() {
            "plan (y / n)"
        } else {
            "plan · executing"
        };
        let plan = List::new(steps).block(Block::default().borders(Borders::ALL).title(title));
        frame.render_widget(plan, chunks[2]);
        (3usize, 4usize)
    } else {
        (2usize, 3usize)
    };

    render_hint(frame, chunks[hint_idx], session.hint_line());
    render_input(frame, chunks[input_idx], session.input_prompt(), input);
}

fn render_hint(frame: &mut Frame, area: Rect, hint: &str) {
    let hint = Paragraph::new(Line::from(Span::styled(
        format!(" {hint}"),
        Style::default().fg(Color::DarkGray),
    )));
    frame.render_widget(hint, area);
}

fn render_input(frame: &mut Frame, area: Rect, prompt: &str, input: &str) {
    let input_line = Paragraph::new(Line::from(vec![
        Span::styled(prompt, Style::default().fg(Color::Green).add_modifier(Modifier::BOLD)),
        Span::raw(input),
        Span::styled("█", Style::default().fg(Color::Gray)),
    ]))
    .wrap(Wrap { trim: false })
    .block(Block::default().borders(Borders::ALL).title("input"));
    frame.render_widget(input_line, area);
}
