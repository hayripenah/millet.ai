#![forbid(unsafe_code)]

mod args;
mod session;
mod syntax;

use args::Action;
use millet_core::{Agent, SkillRegistry};
use session::Session;
use std::env;
use std::io::{self, Write};
use std::process::ExitCode;

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(code) => code,
    }
}

fn run() -> Result<(), ExitCode> {
    let action = args::parse(env::args().skip(1)).map_err(|message| {
        eprintln!("{message}");
        ExitCode::from(2)
    })?;
    match action {
        Action::Help => {
            println!(
                "usage: millet [--skills DIR]\n\
                 default skills directory: skills\n\
                 in-session: /skills, /skill --<name>, /observe, /plan, /approve, /step, /run, /rollback, /done"
            );
            Ok(())
        }
        Action::Version => {
            println!("millet {}", env!("CARGO_PKG_VERSION"));
            Ok(())
        }
        Action::Repl(args) => repl(args.skills),
    }
}

fn repl(skills: std::path::PathBuf) -> Result<(), ExitCode> {
    let registry = SkillRegistry::load(skills);
    let mut session = Session::new(Agent::new(), registry);
    println!(
        "millet {}  skills={}  root={}",
        env!("CARGO_PKG_VERSION"),
        session.skill_count(),
        session.root_display()
    );
    println!("skill-only; type /help or /skills");

    let stdin = io::stdin();
    loop {
        print!("{}", session.prompt());
        io::stdout().flush().map_err(|error| {
            eprintln!("{error}");
            ExitCode::from(1)
        })?;
        let mut input = String::new();
        let read = stdin.read_line(&mut input).map_err(|error| {
            eprintln!("{error}");
            ExitCode::from(1)
        })?;
        if read == 0 {
            break;
        }
        let outcome = session.dispatch(&input);
        for line in outcome.lines {
            println!("{line}");
        }
        if outcome.quit {
            break;
        }
    }
    Ok(())
}
