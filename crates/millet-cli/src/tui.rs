use crate::session::Session;
use crate::syntax::{filter_commands, tokenize_input, MenuEntry, TokenKind};
use crate::theme::Theme;
use crate::ui;
use crossterm::event::{self, Event, KeyCode, KeyEventKind, KeyModifiers};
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
    let mut suggest_idx: usize = 0;
    let mut cursor_on = true;
    let mut last_blink = Instant::now();
    loop {
        if last_blink.elapsed() >= Duration::from_millis(530) {
            cursor_on = !cursor_on;
            last_blink = Instant::now();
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
            )
        })?;

        if !event::poll(Duration::from_millis(120))? {
            continue;
        }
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
                scrollback.push(ChatLine::system(ui::cleared(session.lang())));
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
                if !suggestions.is_empty() && input.starts_with('/') && !input.contains(' ') {
                    if let Some(entry) = suggestions.get(suggest_idx) {
                        input = if entry.flags.is_empty() {
                            entry.cmd.to_owned()
                        } else {
                            format!("{} ", entry.cmd)
                        };
                        if entry.flags.is_empty() {
                            // fall through to submit
                        } else {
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
                suggest_idx = 0;
            }
            KeyCode::Char(c) => {
                input.push(c);
                suggest_idx = 0;
            }
            _ => {}
        }
    }
    Ok(())
}

fn slash_suggestions(input: &str) -> Vec<&'static MenuEntry> {
    let trimmed = input.trim_end();
    if !trimmed.starts_with('/') || trimmed.contains(char::is_whitespace) {
        return Vec::new();
    }
    filter_commands(trimmed)
}

fn classify_agent_line(msg: &str) -> ChatLine {
    let planish = msg.starts_with("planned:")
        || msg.starts_with("origin=")
        || msg.starts_with("  [")
        || msg.starts_with("--y ")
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
        || msg.starts_with("onaylandı")
        || msg.starts_with("  /")
        || msg.starts_with("Describe a task")
        || msg.starts_with("Düz metinle")
        || msg.starts_with("Approve ")
        || msg.starts_with("Onay ");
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
                Constraint::Length(4),
                Constraint::Min(5),
                Constraint::Length(6),
                Constraint::Length(1),
                Constraint::Length(3),
                Constraint::Length(1),
            ]
            .as_slice()
        } else {
            [
                Constraint::Length(4),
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
        render_input(
            frame,
            chunks[3],
            theme,
            session,
            input,
            cursor_on,
        );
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
    } else {
        lines.push(
            Line::from(Span::styled(
                format!("  {}", ui::brand()),
                theme.title(),
            ))
            .alignment(Alignment::Left),
        );
    }
    lines.push(
        Line::from(Span::styled(
            format!("v{ver} · {}", ui::tagline(session.lang())),
            theme.subtitle(),
        ))
        .alignment(if home {
            Alignment::Center
        } else {
            Alignment::Left
        }),
    );
    lines.push(
        Line::from(Span::styled(
            format!("  {}", session.status_line()),
            theme.status(),
        ))
        .alignment(if home {
            Alignment::Center
        } else {
            Alignment::Left
        }),
    );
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
) {
    let mut spans = vec![Span::styled(session.input_prompt(), theme.prompt())];
    if input.is_empty() {
        if cursor_on {
            spans.push(Span::styled("█", theme.cursor()));
        } else {
            spans.push(Span::raw(" "));
        }
        // Placeholder after cursor — dim ghost, does not own the caret.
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
        if cursor_on {
            spans.push(Span::styled("█", theme.cursor()));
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
