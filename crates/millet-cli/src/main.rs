#![forbid(unsafe_code)]

use millet_core::{
    Access, Agent, AuditEntry, Execution, Feedback, Learned, MemoryDb, NetworkPolicy, Origin, Plan,
    ReadOnlyCommand, Step, Thinking,
};
use std::env;
use std::io::{self, BufRead, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(code) => code,
    }
}

fn run() -> Result<(), ExitCode> {
    let args = Args::parse(env::args().skip(1)).map_err(|msg| {
        eprintln!("{msg}");
        ExitCode::from(2)
    })?;
    if args.help {
        println!(
            "usage: millet [--db PATH] [-h|--help] [-V|--version]\n\
             interactive REPL; network disabled by default"
        );
        return Ok(());
    }
    if args.version {
        println!("millet {}", env!("CARGO_PKG_VERSION"));
        return Ok(());
    }

    let memory = open_memory(&args.db).map_err(|e| {
        eprintln!("memory: {e:?}");
        ExitCode::from(1)
    })?;
    let agent = Agent::new(NetworkPolicy::Disabled).with_memory(memory);
    println!(
        "millet {}  db={}  net=disabled",
        env!("CARGO_PKG_VERSION"),
        args.db.display()
    );
    println!("type help");
    Repl::new(agent).run().map_err(|e| {
        eprintln!("{e}");
        ExitCode::from(1)
    })
}

struct Args {
    db: PathBuf,
    help: bool,
    version: bool,
}

impl Args {
    fn parse(args: impl IntoIterator<Item = String>) -> Result<Self, String> {
        let mut db = PathBuf::from("millet.db");
        let mut help = false;
        let mut version = false;
        let mut it = args.into_iter();
        while let Some(arg) = it.next() {
            match arg.as_str() {
                "-h" | "--help" => help = true,
                "-V" | "--version" => version = true,
                "--db" => {
                    db = PathBuf::from(it.next().ok_or_else(|| "missing --db path".to_owned())?);
                }
                other if other.starts_with('-') => return Err(format!("unknown flag: {other}")),
                other => return Err(format!("unexpected argument: {other}")),
            }
        }
        Ok(Self { db, help, version })
    }
}

fn open_memory(path: &Path) -> Result<MemoryDb, millet_core::MemoryError> {
    if path.exists() {
        MemoryDb::open(path)
    } else {
        MemoryDb::create(path)
    }
}

enum State {
    Thinking {
        agent: Agent<Thinking>,
        draft: Vec<Step>,
        pending: Option<Plan>,
    },
    Executing {
        agent: Agent<Execution>,
    },
}

struct Repl {
    state: Option<State>,
}

impl Repl {
    fn new(agent: Agent<Thinking>) -> Self {
        Self {
            state: Some(State::Thinking {
                agent,
                draft: Vec::new(),
                pending: None,
            }),
        }
    }

    fn run(&mut self) -> io::Result<()> {
        let stdin = io::stdin();
        let mut stdout = io::stdout();
        let mut lines = stdin.lock().lines();
        loop {
            let prompt = match self.state.as_ref() {
                Some(State::Thinking { .. }) => "millet> ",
                Some(State::Executing { .. }) => "exec> ",
                None => "millet> ",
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
            if self.dispatch(line) {
                break;
            }
        }
        Ok(())
    }

    fn dispatch(&mut self, line: &str) -> bool {
        let (cmd, rest) = split_cmd(line);
        match cmd {
            "q" | "quit" | "exit" => return true,
            "help" | "?" => {
                println!(
                    "thinking: status observe add write raw clear show propose plan approve quit\n\
                     execution: status show step run rollback done[+|-|0] quit"
                );
                return false;
            }
            _ => {}
        }

        match self.state.take() {
            Some(State::Thinking {
                mut agent,
                mut draft,
                mut pending,
            }) => {
                match cmd {
                    "status" => {
                        println!(
                            "mode=thinking  tokens={}  crystals={}  draft={}  pending={}",
                            agent.tokens_used(),
                            agent.memory().map(|m| m.crystals().len()).unwrap_or(0),
                            draft.len(),
                            pending.is_some()
                        );
                    }
                    "observe" => {
                        if rest.is_empty() {
                            println!("usage: observe <read-only-command>");
                        } else {
                            match ReadOnlyCommand::parse(rest) {
                                Ok(ro) => match agent.observe(&ro) {
                                    Ok(out) => print_output(
                                        out.exit_code,
                                        &out.stdout,
                                        &out.stderr,
                                        out.timed_out,
                                    ),
                                    Err(e) => println!("observe error: {e:?}"),
                                },
                                Err(e) => println!("not read-only: {e:?}"),
                            }
                        }
                    }
                    "add" => {
                        if rest.is_empty() {
                            println!("usage: add <command>");
                        } else {
                            draft.push(Step::new(rest));
                            println!("draft +1 ({})", draft.len());
                        }
                    }
                    "write" => match split_once(rest) {
                        Some((path, command)) if !command.is_empty() => {
                            draft.push(Step::new(command).writes(path));
                            println!("draft +1 write ({})", draft.len());
                        }
                        _ => println!("usage: write <path> <command>"),
                    },
                    "raw" => {
                        if rest.is_empty() {
                            println!("usage: raw <command>");
                        } else {
                            draft.push(Step::new(rest).unconfined());
                            println!("draft +1 unconfined ({})", draft.len());
                        }
                    }
                    "clear" => {
                        draft.clear();
                        pending = None;
                        println!("cleared");
                    }
                    "show" => {
                        if let Some(plan) = pending.as_ref() {
                            print_plan(plan);
                        } else if draft.is_empty() {
                            println!("(empty)");
                        } else {
                            println!("draft origin=manual tokens=0");
                            for (i, step) in draft.iter().enumerate() {
                                print_step(i, step);
                            }
                        }
                    }
                    "propose" => {
                        if draft.is_empty() {
                            println!("draft empty; use add/write/raw first");
                        } else {
                            let steps = std::mem::take(&mut draft);
                            pending = Some(if rest.is_empty() {
                                agent.propose(steps)
                            } else {
                                agent.propose_for(rest, &[], steps)
                            });
                            println!("pending plan ready");
                            print_plan(pending.as_ref().unwrap());
                        }
                    }
                    "plan" => {
                        if rest.is_empty() {
                            println!("usage: plan <intent>");
                        } else {
                            match agent.plan(rest, &[]) {
                                Ok(Some(plan)) => {
                                    pending = Some(plan);
                                    print_plan(pending.as_ref().unwrap());
                                }
                                Ok(None) => println!("no crystal/model match"),
                                Err(e) => println!("plan error: {e:?}"),
                            }
                        }
                    }
                    "approve" => {
                        match pending.take() {
                            Some(plan) => {
                                draft.clear();
                                self.state = Some(State::Executing {
                                    agent: agent.into_execution(plan.approve()),
                                });
                                println!("approved; use run / step / done");
                                return false;
                            }
                            None => println!("no pending plan"),
                        }
                    }
                    other => println!("unknown / wrong mode: {other} (try help)"),
                }
                if self.state.is_none() {
                    self.state = Some(State::Thinking {
                        agent,
                        draft,
                        pending,
                    });
                }
                false
            }
            Some(State::Executing { mut agent }) => {
                match cmd {
                    "status" => {
                        println!(
                            "mode=execution  steps={}  audit={}  tokens={}",
                            agent.plan().steps().len(),
                            agent.audit().entries().len(),
                            agent.tokens_used()
                        );
                    }
                    "show" => print_plan(agent.plan()),
                    "step" => match agent.step() {
                        Some(entry) => {
                            let owned = entry.clone();
                            print_entry(&owned);
                        }
                        None => println!("no more steps"),
                    },
                    "run" => {
                        let ok = agent.run();
                        for entry in agent.audit().entries() {
                            print_entry(entry);
                        }
                        println!("{}", if ok { "ok" } else { "failed" });
                    }
                    "rollback" => {
                        let report = agent.rollback();
                        println!(
                            "rollback restored={} failed={}",
                            report.restored, report.failed
                        );
                    }
                    "done" => {
                        let feedback = match rest {
                            "+" | "pos" | "good" => Feedback::Positive,
                            "-" | "neg" | "bad" => Feedback::Negative,
                            "" | "0" | "none" => Feedback::None,
                            _ => {
                                println!("usage: done [+|-|0]");
                                self.state = Some(State::Executing { agent });
                                return false;
                            }
                        };
                        let done = agent.conclude(feedback);
                        println!("learned={}", format_learned(&done.learned));
                        self.state = Some(State::Thinking {
                            agent: done.agent,
                            draft: Vec::new(),
                            pending: None,
                        });
                        return false;
                    }
                    other => println!("unknown / wrong mode: {other} (try help)"),
                }
                self.state = Some(State::Executing { agent });
                false
            }
            None => false,
        }
    }
}

fn split_cmd(line: &str) -> (&str, &str) {
    match line.split_once(char::is_whitespace) {
        Some((cmd, rest)) => (cmd, rest.trim_start()),
        None => (line, ""),
    }
}

fn split_once(rest: &str) -> Option<(&str, &str)> {
    rest.split_once(char::is_whitespace)
        .map(|(a, b)| (a, b.trim_start()))
}

fn print_plan(plan: &Plan) {
    let origin = match plan.origin() {
        Origin::Manual => "manual",
        Origin::Crystal(id) => {
            println!(
                "origin=crystal:{id} tokens={} intent={:?}",
                plan.tokens(),
                plan.intent()
            );
            for (i, step) in plan.steps().iter().enumerate() {
                print_step(i, step);
            }
            return;
        }
        Origin::Model => "model",
    };
    println!(
        "origin={origin} tokens={} intent={:?}",
        plan.tokens(),
        plan.intent()
    );
    for (i, step) in plan.steps().iter().enumerate() {
        print_step(i, step);
    }
}

fn print_step(i: usize, step: &Step) {
    let access = match step.access() {
        Access::ReadOnly => "ro".to_owned(),
        Access::Writes(paths) => format!(
            "rw:{}",
            paths
                .iter()
                .map(|p| p.display().to_string())
                .collect::<Vec<_>>()
                .join(",")
        ),
        Access::Unconfined => "raw".to_owned(),
    };
    println!("  [{i}] ({access}) {}", step.command());
}

fn print_entry(entry: &AuditEntry) {
    print_output(
        entry.exit_code,
        &entry.stdout,
        &entry.stderr,
        entry.timed_out,
    );
    println!("$ {}", entry.command);
}

fn print_output(exit: Option<i32>, stdout: &[u8], stderr: &[u8], timed_out: bool) {
    if !stdout.is_empty() {
        print!("{}", String::from_utf8_lossy(stdout));
        if !stdout.ends_with(b"\n") {
            println!();
        }
    }
    if !stderr.is_empty() {
        eprint!("{}", String::from_utf8_lossy(stderr));
        if !stderr.ends_with(b"\n") {
            eprintln!();
        }
    }
    match exit {
        Some(code) => println!("exit={code}{}", if timed_out { " timeout" } else { "" }),
        None => println!("exit=none{}", if timed_out { " timeout" } else { "" }),
    }
}

fn format_learned(learned: &Result<Learned, millet_core::MemoryError>) -> String {
    match learned {
        Ok(Learned::Nothing) => "nothing".into(),
        Ok(Learned::Crystallized(id)) => format!("crystallized:{id}"),
        Ok(Learned::Reinforced(id)) => format!("reinforced:{id}"),
        Ok(Learned::Penalized(id)) => format!("penalized:{id}"),
        Err(e) => format!("error:{e:?}"),
    }
}
