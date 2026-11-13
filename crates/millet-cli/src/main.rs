#![forbid(unsafe_code)]

mod args;

use args::{Command, InitSlmArgs, ReplArgs};
use millet_core::{
    train_bpe, Access, Agent, AuditEntry, Domain, Execution, Feedback, Learned, MemoryDb,
    MicroSsmLm, ModelConfig, NetworkPolicy, Origin, Plan, ReadOnlyCommand, Step, Thinking,
    Tokenizer,
};
use std::env;
use std::fs;
use std::io::{self, BufRead, Write};
use std::path::Path;
use std::process::ExitCode;

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(code) => code,
    }
}

fn run() -> Result<(), ExitCode> {
    let cmd = Command::parse(env::args().skip(1)).map_err(|msg| {
        eprintln!("{msg}");
        ExitCode::from(2)
    })?;
    match cmd {
        Command::InitSlm(args) => init_slm(args),
        Command::Repl(args) => run_repl(args),
    }
}

fn run_repl(args: ReplArgs) -> Result<(), ExitCode> {
    if args.help {
        println!(
            "usage: millet [--db PATH] [--tok PATH --weights PATH] [--allow HOST]... [-h|--help] [-V|--version]\n\
             millet init-slm [--out DIR] [--vocab N] [--d-model N] [--n-layer N]\n\
             REPL; network disabled unless --allow"
        );
        return Ok(());
    }
    if args.version {
        println!("millet {}", env!("CARGO_PKG_VERSION"));
        return Ok(());
    }

    let policy = if args.allow.is_empty() {
        NetworkPolicy::Disabled
    } else {
        let mut domains = Vec::new();
        for host in &args.allow {
            let domain = Domain::new(host).ok_or_else(|| {
                eprintln!("invalid --allow domain: {host}");
                ExitCode::from(2)
            })?;
            domains.push(domain);
        }
        NetworkPolicy::ExplicitAllow(domains)
    };
    let net = match &policy {
        NetworkPolicy::Disabled => "disabled".to_owned(),
        NetworkPolicy::ExplicitAllow(domains) => format!(
            "allow:{}",
            domains
                .iter()
                .map(Domain::as_str)
                .collect::<Vec<_>>()
                .join(",")
        ),
    };

    let memory = open_memory(&args.db).map_err(|e| {
        eprintln!("memory: {e:?}");
        ExitCode::from(1)
    })?;
    let mut agent = Agent::new(policy).with_memory(memory);
    let mut slm = "off";
    if let (Some(tok), Some(weights)) = (&args.tok, &args.weights) {
        let tokenizer = Tokenizer::load(tok).map_err(|e| {
            eprintln!("tokenizer: {e:?}");
            ExitCode::from(1)
        })?;
        let model = MicroSsmLm::load(weights).map_err(|e| {
            eprintln!("weights: {e:?}");
            ExitCode::from(1)
        })?;
        if model.config().vocab_size < tokenizer.model().vocab.len() {
            eprintln!("weights vocab_size smaller than tokenizer");
            return Err(ExitCode::from(1));
        }
        agent = agent.with_model(tokenizer, model);
        slm = "on";
    }
    println!(
        "millet {}  db={}  net={net}  slm={slm}",
        env!("CARGO_PKG_VERSION"),
        args.db.display()
    );
    println!("type help");
    Repl::new(agent).run().map_err(|e| {
        eprintln!("{e}");
        ExitCode::from(1)
    })
}

fn init_slm(args: InitSlmArgs) -> Result<(), ExitCode> {
    fs::create_dir_all(&args.out_dir).map_err(|e| {
        eprintln!("out dir: {e}");
        ExitCode::from(1)
    })?;
    let corpus = [
        "ls -la /tmp",
        "cat /etc/hosts",
        "uname -a",
        "df -h",
        "ps aux",
        "whoami",
        "pwd",
        "echo hello",
        "cargo test --workspace",
        "Türkçe teknik terim dosya yolu",
    ];
    let model = train_bpe(corpus.iter().copied(), args.vocab).map_err(|e| {
        eprintln!("train: {e:?}");
        ExitCode::from(1)
    })?;
    let tokenizer = Tokenizer::new(model);
    let tok_path = args.out_dir.join("tokenizer.mltk");
    let weights_path = args.out_dir.join("model.mlnn");
    tokenizer.save(&tok_path).map_err(|e| {
        eprintln!("save tok: {e:?}");
        ExitCode::from(1)
    })?;
    let slm = MicroSsmLm::stub(ModelConfig {
        d_model: args.d_model.max(1),
        n_layer: args.n_layer.max(1),
        vocab_size: tokenizer.model().vocab.capacity(),
    })
    .map_err(|e| {
        eprintln!("stub: {e:?}");
        ExitCode::from(1)
    })?;
    slm.save(&weights_path).map_err(|e| {
        eprintln!("save weights: {e:?}");
        ExitCode::from(1)
    })?;
    println!(
        "wrote {} and {} (vocab={} d_model={} n_layer={})",
        tok_path.display(),
        weights_path.display(),
        tokenizer.model().vocab.capacity(),
        args.d_model.max(1),
        args.n_layer.max(1)
    );
    Ok(())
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
                    "thinking: status observe fetch add write raw clear show propose plan approve quit\n\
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
                        let net = match agent.policy() {
                            NetworkPolicy::Disabled => "disabled".to_owned(),
                            NetworkPolicy::ExplicitAllow(domains) => format!(
                                "allow:{}",
                                domains
                                    .iter()
                                    .map(Domain::as_str)
                                    .collect::<Vec<_>>()
                                    .join(",")
                            ),
                        };
                        println!(
                            "mode=thinking  net={net}  tokens={}  crystals={}  draft={}  pending={}",
                            agent.tokens_used(),
                            agent.memory().map(|m| m.crystals().len()).unwrap_or(0),
                            draft.len(),
                            pending.is_some()
                        );
                    }
                    "fetch" => {
                        if rest.is_empty() {
                            println!("usage: fetch <url>");
                        } else {
                            match agent.fetch(rest) {
                                Ok(resp) => {
                                    println!(
                                        "status={} type={:?} bytes={}",
                                        resp.status,
                                        resp.content_type,
                                        resp.body.len()
                                    );
                                    print!("{}", String::from_utf8_lossy(&resp.body));
                                    if !resp.body.ends_with(b"\n") {
                                        println!();
                                    }
                                }
                                Err(e) => println!("fetch error: {e:?}"),
                            }
                        }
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
