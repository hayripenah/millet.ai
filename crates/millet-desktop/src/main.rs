#![forbid(unsafe_code)]

use eframe::egui;
use millet_core::{
    Access, Agent, AuditEntry, Domain, Execution, Feedback, Learned, MemoryDb, MicroSsmLm,
    NetworkPolicy, Origin, Plan, ReadOnlyCommand, Step, Thinking, Tokenizer,
};
use std::env;
use std::path::{Path, PathBuf};

fn main() -> eframe::Result<()> {
    let mut db = PathBuf::from("millet.db");
    let mut tok = None;
    let mut weights = None;
    let mut allow = Vec::new();
    let mut args = env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--db" => {
                if let Some(path) = args.next() {
                    db = PathBuf::from(path);
                }
            }
            "--tok" => {
                tok = args.next().map(PathBuf::from);
            }
            "--weights" => {
                weights = args.next().map(PathBuf::from);
            }
            "--allow" => {
                if let Some(host) = args.next() {
                    allow.push(host);
                }
            }
            "-h" | "--help" => {
                eprintln!(
                    "usage: millet-desktop [--db PATH] [--tok PATH --weights PATH] [--allow HOST]...\n\
                     if --tok/--weights omitted, loads tokenizer.mltk+model.mlnn next to --db"
                );
                return Ok(());
            }
            "-V" | "--version" => {
                println!("millet-desktop {}", env!("CARGO_PKG_VERSION"));
                return Ok(());
            }
            other => {
                eprintln!("unknown argument: {other}");
                return Ok(());
            }
        }
    }
    if tok.is_some() != weights.is_some() {
        eprintln!("--tok and --weights must be set together");
        std::process::exit(2);
    }

    let policy = if allow.is_empty() {
        NetworkPolicy::Disabled
    } else {
        let mut domains = Vec::new();
        for host in &allow {
            match Domain::new(host) {
                Some(domain) => domains.push(domain),
                None => {
                    eprintln!("invalid --allow domain: {host}");
                    std::process::exit(2);
                }
            }
        }
        NetworkPolicy::ExplicitAllow(domains)
    };

    let memory = match open_memory(&db) {
        Ok(db) => db,
        Err(e) => {
            eprintln!("memory: {e:?}");
            std::process::exit(1);
        }
    };
    let mut agent = Agent::new(policy).with_memory(memory);
    if let Some((tok, weights)) = resolve_slm(tok, weights, &db) {
        let tokenizer = Tokenizer::load(&tok).unwrap_or_else(|e| {
            eprintln!("tokenizer: {e:?}");
            std::process::exit(1);
        });
        let model = MicroSsmLm::load(&weights).unwrap_or_else(|e| {
            eprintln!("weights: {e:?}");
            std::process::exit(1);
        });
        agent = agent.with_model(tokenizer, model);
    }

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([720.0, 520.0])
            .with_min_inner_size([480.0, 360.0])
            .with_title("millet.ai"),
        ..Default::default()
    };
    eframe::run_native(
        "millet.ai",
        options,
        Box::new(move |_cc| Ok(Box::new(App::new(agent, db)))),
    )
}

fn resolve_slm(
    tok: Option<PathBuf>,
    weights: Option<PathBuf>,
    db: &Path,
) -> Option<(PathBuf, PathBuf)> {
    if let (Some(tok), Some(weights)) = (tok, weights) {
        return Some((tok, weights));
    }
    let dir = db.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or_else(|| Path::new("."));
    let tok = dir.join("tokenizer.mltk");
    let weights = dir.join("model.mlnn");
    (tok.is_file() && weights.is_file()).then_some((tok, weights))
}

fn open_memory(path: &Path) -> Result<MemoryDb, millet_core::MemoryError> {
    if path.exists() {
        MemoryDb::open(path)
    } else {
        MemoryDb::create(path)
    }
}

fn net_label(policy: &NetworkPolicy) -> String {
    match policy {
        NetworkPolicy::Disabled => "disabled".into(),
        NetworkPolicy::ExplicitAllow(domains) => format!(
            "allow:{}",
            domains
                .iter()
                .map(Domain::as_str)
                .collect::<Vec<_>>()
                .join(",")
        ),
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

struct App {
    state: Option<State>,
    db: PathBuf,
    net: String,
    slm: String,
    intent: String,
    command: String,
    fetch_url: String,
    allow_host: String,
    write_path: String,
    log: String,
}

impl App {
    fn new(agent: Agent<Thinking>, db: PathBuf) -> Self {
        let net = net_label(agent.policy());
        let slm = if agent.has_model() { "on" } else { "off" }.to_owned();
        Self {
            state: Some(State::Thinking {
                agent,
                draft: Vec::new(),
                pending: None,
            }),
            db,
            net,
            slm,
            intent: String::new(),
            command: String::new(),
            fetch_url: String::new(),
            allow_host: String::new(),
            write_path: String::new(),
            log: String::new(),
        }
    }

    fn push_log(&mut self, line: impl AsRef<str>) {
        if !self.log.is_empty() {
            self.log.push('\n');
        }
        self.log.push_str(line.as_ref());
    }

    fn with_thinking<R>(&mut self, f: impl FnOnce(&mut Agent<Thinking>, &mut Vec<Step>, &mut Option<Plan>, &mut String) -> R) -> Option<R> {
        match self.state.as_mut()? {
            State::Thinking {
                agent,
                draft,
                pending,
            } => Some(f(agent, draft, pending, &mut self.log)),
            State::Executing { .. } => None,
        }
    }
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        egui::TopBottomPanel::top("top").show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.heading("millet.ai");
                ui.label(format!("v{}", env!("CARGO_PKG_VERSION")));
                ui.separator();
                ui.label(format!("db={}", self.db.display()));
                ui.separator();
                ui.label(format!("net={}", self.net));
                ui.separator();
                ui.label(format!("slm={}", self.slm));
                ui.separator();
                match self.state.as_ref() {
                    Some(State::Thinking { agent, draft, pending }) => {
                        ui.label(format!(
                            "thinking  tokens={}  crystals={}  draft={}  pending={}",
                            agent.tokens_used(),
                            agent.memory().map(|m| m.crystals().len()).unwrap_or(0),
                            draft.len(),
                            pending.is_some()
                        ));
                    }
                    Some(State::Executing { agent }) => {
                        ui.label(format!(
                            "execution  steps={}  audit={}  tokens={}",
                            agent.plan().steps().len(),
                            agent.audit().entries().len(),
                            agent.tokens_used()
                        ));
                    }
                    None => {}
                }
            });
        });

        egui::TopBottomPanel::bottom("log")
            .resizable(true)
            .default_height(160.0)
            .show(ctx, |ui| {
                ui.label("log");
                egui::ScrollArea::vertical()
                    .stick_to_bottom(true)
                    .show(ui, |ui| {
                        ui.monospace(&self.log);
                    });
            });

        egui::CentralPanel::default().show(ctx, |ui| {
            match self.state.as_ref().map(|s| matches!(s, State::Thinking { .. })) {
                Some(true) => self.ui_thinking(ui),
                Some(false) => self.ui_executing(ui),
                None => {}
            }
        });
    }
}

impl App {
    fn ui_thinking(&mut self, ui: &mut egui::Ui) {
        ui.label("observe / draft / plan");
        ui.horizontal(|ui| {
            ui.label("command");
            ui.add(
                egui::TextEdit::singleline(&mut self.command)
                    .desired_width(f32::INFINITY)
                    .hint_text("whoami"),
            );
        });
        ui.horizontal(|ui| {
            ui.label("allow host");
            ui.add(
                egui::TextEdit::singleline(&mut self.allow_host)
                    .desired_width(180.0)
                    .hint_text("docs.rs"),
            );
            if ui.button("allow").clicked() {
                let host = self.allow_host.clone();
                if let Some(net) = self.with_thinking(|agent, _, _, log| {
                    if agent.allow_host(&host).is_ok() {
                        let net = net_label(agent.policy());
                        log.push_str(&format!("\nnet={net}"));
                        Some(net)
                    } else {
                        log.push_str(&format!("\ninvalid host: {host}"));
                        None
                    }
                }) {
                    if let Some(net) = net {
                        self.net = net;
                    }
                }
            }
            if ui.button("deny").clicked() {
                if let Some(net) = self.with_thinking(|agent, _, _, log| {
                    agent.disable_network();
                    let net = net_label(agent.policy());
                    log.push_str(&format!("\nnet={net}"));
                    net
                }) {
                    self.net = net;
                }
            }
        });
        ui.horizontal(|ui| {
            ui.label("fetch url");
            ui.add(
                egui::TextEdit::singleline(&mut self.fetch_url)
                    .desired_width(f32::INFINITY)
                    .hint_text("https://docs.rs/"),
            );
            if ui.button("fetch").clicked() {
                let url = self.fetch_url.clone();
                if let Some(()) = self.with_thinking(|agent, _, _, log| match agent.fetch(&url) {
                    Ok(resp) => {
                        log.push_str(&format!(
                            "\nfetch status={} type={:?} bytes={}",
                            resp.status,
                            resp.content_type,
                            resp.body.len()
                        ));
                        log.push('\n');
                        log.push_str(&String::from_utf8_lossy(&resp.body));
                    }
                    Err(e) => log.push_str(&format!("\nfetch error: {e:?}")),
                }) {}
            }
        });
        ui.horizontal(|ui| {
            if ui.button("observe").clicked() {
                let cmd = self.command.clone();
                if let Some(()) = self.with_thinking(|agent, _, _, log| {
                    match ReadOnlyCommand::parse(&cmd) {
                        Ok(ro) => match agent.observe(&ro) {
                            Ok(out) => append_output(log, out.exit_code, &out.stdout, &out.stderr, out.timed_out),
                            Err(e) => {
                                log.push_str(&format!("\nobserve error: {e:?}"));
                            }
                        },
                        Err(e) => log.push_str(&format!("\nnot read-only: {e:?}")),
                    }
                }) {}
            }
            if ui.button("add (ro)").clicked() {
                let cmd = self.command.clone();
                if cmd.trim().is_empty() {
                    self.push_log("add: empty command");
                } else if let Some(()) = self.with_thinking(|_, draft, _, log| {
                    draft.push(Step::new(cmd));
                    log.push_str(&format!("\ndraft +1 ({})", draft.len()));
                }) {}
            }
            if ui.button("add (raw)").clicked() {
                let cmd = self.command.clone();
                if cmd.trim().is_empty() {
                    self.push_log("raw: empty command");
                } else if let Some(()) = self.with_thinking(|_, draft, _, log| {
                    draft.push(Step::new(cmd).unconfined());
                    log.push_str(&format!("\ndraft +1 unconfined ({})", draft.len()));
                }) {}
            }
        });
        ui.horizontal(|ui| {
            ui.label("write path");
            ui.add(
                egui::TextEdit::singleline(&mut self.write_path)
                    .desired_width(180.0)
                    .hint_text("file"),
            );
            if ui.button("add (write)").clicked() {
                let path = self.write_path.clone();
                let cmd = self.command.clone();
                if path.trim().is_empty() || cmd.trim().is_empty() {
                    self.push_log("write: need path and command");
                } else if let Some(()) = self.with_thinking(|_, draft, _, log| {
                    draft.push(Step::new(cmd).writes(path));
                    log.push_str(&format!("\ndraft +1 write ({})", draft.len()));
                }) {}
            }
            if ui.button("clear").clicked() {
                if let Some(()) = self.with_thinking(|_, draft, pending, log| {
                    draft.clear();
                    *pending = None;
                    log.push_str("\ncleared");
                }) {}
            }
        });

        ui.separator();
        ui.horizontal(|ui| {
            ui.label("intent");
            ui.add(
                egui::TextEdit::singleline(&mut self.intent)
                    .desired_width(f32::INFINITY)
                    .hint_text("optional intent"),
            );
        });
        ui.horizontal(|ui| {
            if ui.button("propose").clicked() {
                let intent = self.intent.clone();
                if let Some(()) = self.with_thinking(|agent, draft, pending, log| {
                    if draft.is_empty() {
                        log.push_str("\ndraft empty");
                        return;
                    }
                    let steps = std::mem::take(draft);
                    *pending = Some(if intent.trim().is_empty() {
                        agent.propose(steps)
                    } else {
                        agent.propose_for(&intent, &[], steps)
                    });
                    log.push_str("\npending plan ready");
                    append_plan(log, pending.as_ref().unwrap());
                }) {}
            }
            if ui.button("plan (crystal/slm)").clicked() {
                let intent = self.intent.clone();
                if intent.trim().is_empty() {
                    self.push_log("plan: need intent");
                } else if let Some(()) = self.with_thinking(|agent, _, pending, log| {
                    match agent.plan(&intent, &[]) {
                        Ok(Some(plan)) => {
                            *pending = Some(plan);
                            append_plan(log, pending.as_ref().unwrap());
                        }
                        Ok(None) => log.push_str("\nno crystal/model match"),
                        Err(e) => log.push_str(&format!("\nplan error: {e:?}")),
                    }
                }) {}
            }
            if ui.button("approve").clicked() {
                self.approve();
            }
        });

        if let Some(State::Thinking { draft, pending, .. }) = self.state.as_ref() {
            ui.separator();
            if let Some(plan) = pending {
                ui.label("pending plan");
                show_plan(ui, plan);
            } else if !draft.is_empty() {
                ui.label("draft");
                for (i, step) in draft.iter().enumerate() {
                    ui.label(format!("  [{i}] ({}) {}", access_label(step), step.command()));
                }
            }
        }
    }

    fn ui_executing(&mut self, ui: &mut egui::Ui) {
        if let Some(State::Executing { agent }) = self.state.as_ref() {
            ui.label("approved plan");
            show_plan(ui, agent.plan());
        }
        ui.horizontal(|ui| {
            if ui.button("step").clicked() {
                if let Some(State::Executing { agent }) = self.state.as_mut() {
                    match agent.step() {
                        Some(entry) => {
                            let owned = entry.clone();
                            append_entry(&mut self.log, &owned);
                        }
                        None => self.push_log("no more steps"),
                    }
                }
            }
            if ui.button("run").clicked() {
                if let Some(State::Executing { agent }) = self.state.as_mut() {
                    let ok = agent.run();
                    for entry in agent.audit().entries() {
                        append_entry(&mut self.log, entry);
                    }
                    self.push_log(if ok { "ok" } else { "failed" });
                }
            }
            if ui.button("rollback").clicked() {
                if let Some(State::Executing { agent }) = self.state.as_mut() {
                    let report = agent.rollback();
                    self.push_log(format!(
                        "rollback restored={} failed={}",
                        report.restored, report.failed
                    ));
                }
            }
            if ui.button("done +").clicked() {
                self.conclude(Feedback::Positive);
            }
            if ui.button("done -").clicked() {
                self.conclude(Feedback::Negative);
            }
            if ui.button("done").clicked() {
                self.conclude(Feedback::None);
            }
        });
    }

    fn approve(&mut self) {
        let Some(State::Thinking {
            agent,
            mut draft,
            pending,
        }) = self.state.take()
        else {
            return;
        };
        match pending {
            Some(plan) => {
                draft.clear();
                self.state = Some(State::Executing {
                    agent: agent.into_execution(plan.approve()),
                });
                self.push_log("approved");
            }
            None => {
                self.push_log("no pending plan");
                self.state = Some(State::Thinking {
                    agent,
                    draft,
                    pending: None,
                });
            }
        }
    }

    fn conclude(&mut self, feedback: Feedback) {
        let Some(State::Executing { agent }) = self.state.take() else {
            return;
        };
        let done = agent.conclude(feedback);
        self.push_log(format!("learned={}", format_learned(&done.learned)));
        self.state = Some(State::Thinking {
            agent: done.agent,
            draft: Vec::new(),
            pending: None,
        });
    }
}

fn show_plan(ui: &mut egui::Ui, plan: &Plan) {
    let origin = match plan.origin() {
        Origin::Manual => "manual".to_owned(),
        Origin::Crystal(id) => format!("crystal:{id}"),
        Origin::Model => "model".to_owned(),
    };
    ui.label(format!(
        "origin={origin} tokens={} intent={:?}",
        plan.tokens(),
        plan.intent()
    ));
    for (i, step) in plan.steps().iter().enumerate() {
        ui.label(format!("  [{i}] ({}) {}", access_label(step), step.command()));
    }
}

fn access_label(step: &Step) -> String {
    match step.access() {
        Access::ReadOnly => "ro".into(),
        Access::Writes(paths) => format!(
            "rw:{}",
            paths
                .iter()
                .map(|p| p.display().to_string())
                .collect::<Vec<_>>()
                .join(",")
        ),
        Access::Unconfined => "raw".into(),
    }
}

fn append_plan(log: &mut String, plan: &Plan) {
    let origin = match plan.origin() {
        Origin::Manual => "manual".to_owned(),
        Origin::Crystal(id) => format!("crystal:{id}"),
        Origin::Model => "model".to_owned(),
    };
    log.push_str(&format!(
        "\norigin={origin} tokens={} intent={:?}",
        plan.tokens(),
        plan.intent()
    ));
    for (i, step) in plan.steps().iter().enumerate() {
        log.push_str(&format!(
            "\n  [{i}] ({}) {}",
            access_label(step),
            step.command()
        ));
    }
}

fn append_entry(log: &mut String, entry: &AuditEntry) {
    append_output(
        log,
        entry.exit_code,
        &entry.stdout,
        &entry.stderr,
        entry.timed_out,
    );
    log.push_str(&format!("\n$ {}", entry.command));
}

fn append_output(log: &mut String, exit: Option<i32>, stdout: &[u8], stderr: &[u8], timed_out: bool) {
    if !stdout.is_empty() {
        log.push('\n');
        log.push_str(&String::from_utf8_lossy(stdout));
    }
    if !stderr.is_empty() {
        log.push('\n');
        log.push_str(&String::from_utf8_lossy(stderr));
    }
    match exit {
        Some(code) => log.push_str(&format!(
            "\nexit={code}{}",
            if timed_out { " timeout" } else { "" }
        )),
        None => log.push_str(&format!(
            "\nexit=none{}",
            if timed_out { " timeout" } else { "" }
        )),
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
