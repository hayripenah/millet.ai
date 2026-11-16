use crate::session::Session;
use crate::theme::Theme;
use crossterm::event::{self, Event, KeyCode, KeyEventKind, KeyModifiers};
use crossterm::terminal::{disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen};
use crossterm::ExecutableCommand;
use millet_chat::Lang;
use millet_core::{Agent, Thinking};
use ratatui::layout::{Constraint, Direction, Layout, Rect};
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
    let welcome = match session.lang() {
        Lang::Tr => "millet — bir görev yaz, veya /help",
        Lang::En => "millet — describe a task, or /help",
    };
    let keys = match session.lang() {
        Lang::Tr => "y onaylar · n iptal · Esc / Ctrl+C çıkar",
        Lang::En => "y confirms · n cancels · Esc / Ctrl+C quits",
    };
    let mut scrollback: Vec<ChatLine> = vec![
        ChatLine::system(welcome),
        ChatLine::system(keys),
    ];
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
                scrollback.push(ChatLine::system(match session.lang() {
                    Lang::Tr => "temizlendi",
                    Lang::En => "cleared",
                }));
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
        || msg.starts_with("ask:")
        || msg.starts_with("cmds:")
        || msg.starts_with("exec:");
    if planish {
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
                Span::raw(s.as_str()),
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
        Span::styled(" millet.ai ", theme.brand()),
        Span::raw(" "),
        Span::raw(session.status_line()),
    ]))
    .block(Block::default().borders(Borders::ALL).border_style(theme.border()));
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
        .map(|line| line.as_list_item(theme))
        .collect();
    let chat_title = match session.lang() {
        Lang::Tr => "sohbet",
        Lang::En => "chat",
    };
    let chat = List::new(chat_items).block(
        Block::default()
            .borders(Borders::ALL)
            .border_style(theme.border())
            .title(chat_title),
    );
    frame.render_widget(chat, chat_area);

    let (hint_idx, input_idx) = if show_plan {
        let steps: Vec<ListItem> = session
            .panel_steps()
            .into_iter()
            .map(ListItem::new)
            .collect();
        let executing = !session.is_thinking();
        let pending = session.has_pending();
        let title = if executing {
            match session.lang() {
                Lang::Tr => "plan · çalışıyor",
                Lang::En => "plan · executing",
            }
        } else {
            match session.lang() {
                Lang::Tr => "plan (y / n)",
                Lang::En => "plan (y / n)",
            }
        };
        let plan = List::new(steps).block(
            Block::default()
                .borders(Borders::ALL)
                .border_style(theme.plan_title(pending, executing))
                .title(Span::styled(title, theme.plan_title(pending, executing))),
        );
        frame.render_widget(plan, chunks[2]);
        (3usize, 4usize)
    } else {
        (2usize, 3usize)
    };

    render_hint(frame, chunks[hint_idx], theme, &session.hint_line());
    render_input(frame, chunks[input_idx], theme, session.input_prompt(), input, session.lang());
}

fn render_hint(frame: &mut Frame, area: Rect, theme: &Theme, hint: &str) {
    let hint = Paragraph::new(Line::from(Span::styled(format!(" {hint}"), theme.hint())));
    frame.render_widget(hint, area);
}

fn render_input(
    frame: &mut Frame,
    area: Rect,
    theme: &Theme,
    prompt: &str,
    input: &str,
    lang: Lang,
) {
    let title = match lang {
        Lang::Tr => "girdi",
        Lang::En => "input",
    };
    let input_line = Paragraph::new(Line::from(vec![
        Span::styled(prompt, theme.prompt()),
        Span::raw(input),
        Span::styled("█", theme.cursor()),
    ]))
    .wrap(Wrap { trim: false })
    .block(
        Block::default()
            .borders(Borders::ALL)
            .border_style(theme.border())
            .title(title),
    );
    frame.render_widget(input_line, area);
}
