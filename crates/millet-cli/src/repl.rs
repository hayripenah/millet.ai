use crate::session::Session;
use millet_core::Agent;
use millet_core::Thinking;
use std::io::{self, BufRead, Write};

pub fn run(agent: Agent<Thinking>) -> io::Result<()> {
    let mut session = Session::new(agent);
    let stdin = io::stdin();
    let mut stdout = io::stdout();
    let mut lines = stdin.lock().lines();
    loop {
        let prompt = if session.is_thinking() {
            "millet> "
        } else {
            "exec> "
        };
        write!(stdout, "{prompt}")?;
        stdout.flush()?;
        let Some(line) = lines.next() else {
            break;
        };
        let line = line?;
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let quit = session.dispatch(line);
        for msg in session.take_log() {
            println!("{msg}");
        }
        if quit {
            break;
        }
    }
    Ok(())
}
