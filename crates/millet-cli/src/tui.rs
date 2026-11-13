use crate::session::Session;
use crossterm::event::{self, Event, KeyCode, KeyEventKind, KeyModifiers};
use crossterm::terminal::{disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen};
use crossterm::ExecutableCommand;
use millet_core::{Agent, Thinking};
use ratatui::layout::{Constraint, Direction, Layout};
use ratatui::style::{Modifier, Style};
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
    let mut scrollback: Vec<String> = vec![
        "millet tui — same commands as REPL; Enter submits, Esc/Ctrl+C quits".into(),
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
            KeyCode::Enter => {
                let line = input.trim().to_owned();
                input.clear();
                if line.is_empty() {
                    continue;
                }
                scrollback.push(format!(
                    "{} {}",
                    if session.is_thinking() {
                        "millet>"
                    } else {
                        "exec>"
                    },
                    line
                ));
                let quit = session.dispatch(&line);
                scrollback.extend(session.take_log());
                if scrollback.len() > 500 {
                    let drop_n = scrollback.len() - 500;
                    scrollback.drain(0..drop_n);
                }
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

fn draw(frame: &mut Frame, session: &Session, input: &str, scrollback: &[String]) {
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(3),
            Constraint::Percentage(35),
            Constraint::Min(5),
            Constraint::Length(3),
        ])
        .split(frame.area());

    let status = Paragraph::new(session.status_line())
        .block(Block::default().borders(Borders::ALL).title("millet.ai"));
    frame.render_widget(status, chunks[0]);

    let steps: Vec<ListItem> = session
        .panel_steps()
        .into_iter()
        .map(|line| ListItem::new(line))
        .collect();
    let plan = List::new(steps).block(Block::default().borders(Borders::ALL).title("plan / draft"));
    frame.render_widget(plan, chunks[1]);

    let log_items: Vec<ListItem> = scrollback
        .iter()
        .rev()
        .take(chunks[2].height.saturating_sub(2) as usize)
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .map(|line| ListItem::new(line.as_str()))
        .collect();
    let log = List::new(log_items).block(Block::default().borders(Borders::ALL).title("log"));
    frame.render_widget(log, chunks[2]);

    let prompt = if session.is_thinking() {
        "millet> "
    } else {
        "exec> "
    };
    let input_line = Paragraph::new(Line::from(vec![
        Span::styled(prompt, Style::default().add_modifier(Modifier::BOLD)),
        Span::raw(input),
    ]))
    .wrap(Wrap { trim: false })
    .block(
        Block::default()
            .borders(Borders::ALL)
            .title("input (Enter | Esc)"),
    );
    frame.render_widget(input_line, chunks[3]);
}
