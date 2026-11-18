#![forbid(unsafe_code)]

mod args;
mod orchestrator;
mod repl;
mod router;
mod session;
mod syntax;
mod theme;
mod tui;
mod ui;

use args::{Command, InitSlmArgs, ReplArgs, UiMode};
use millet_core::{
    train_bpe, Agent, Domain, MemoryDb, MicroSsmLm, ModelConfig, NetworkPolicy, Tokenizer,
};
use std::env;
use std::fs;
use std::io::{self, IsTerminal};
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
        Command::Repl(args) => run_ui(args),
    }
}

fn run_ui(args: ReplArgs) -> Result<(), ExitCode> {
    if args.help {
        println!(
            "usage: millet [--db PATH] [--tok PATH --weights PATH] [--allow HOST]... [--tui|--repl]\n\
             millet init-slm [--out DIR] [--vocab N] [--d-model N] [--n-layer N]\n\
             default UI: TUI on TTY, else REPL; network disabled unless --allow\n\
             if --tok/--weights omitted, loads tokenizer.mltk+model.mlnn next to --db\n\
             in-session: /commands with --flags (example: /observe --cmd whoami); free-form tasks plan"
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
    if let Some((tok, weights)) = resolve_slm(args.tok.clone(), args.weights.clone(), &args.db) {
        let tokenizer = Tokenizer::load(&tok).map_err(|e| {
            eprintln!("tokenizer: {e:?}");
            ExitCode::from(1)
        })?;
        let model = MicroSsmLm::load(&weights).map_err(|e| {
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

    let use_tui = match args.ui {
        UiMode::Tui => true,
        UiMode::Repl => false,
        UiMode::Auto => io::stdout().is_terminal(),
    };

    if use_tui {
        tui::run(agent).map_err(|e| {
            eprintln!("tui: {e}");
            ExitCode::from(1)
        })
    } else {
        println!(
            "millet {}  db={}  net={net}  slm={slm}",
            env!("CARGO_PKG_VERSION"),
            args.db.display()
        );
        println!(
            "millet.ai — type a task, or /help  (/cmd --flag · --y/--n · /lang · /module)"
        );
        repl::run(agent).map_err(|e| {
            eprintln!("{e}");
            ExitCode::from(1)
        })
    }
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

fn resolve_slm(
    tok: Option<std::path::PathBuf>,
    weights: Option<std::path::PathBuf>,
    db: &Path,
) -> Option<(std::path::PathBuf, std::path::PathBuf)> {
    if let (Some(tok), Some(weights)) = (tok, weights) {
        return Some((tok, weights));
    }
    let dir = db.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or_else(|| Path::new("."));
    let tok = dir.join("tokenizer.mltk");
    let weights = dir.join("model.mlnn");
    (tok.is_file() && weights.is_file()).then_some((tok, weights))
}
