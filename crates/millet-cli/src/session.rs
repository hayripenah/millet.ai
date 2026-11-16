use millet_brain::{
    candidate_from_episodes, format_miss_hint, format_teach_prompt, rank_near, TeachOffer,
};
use millet_chat::{clarify_message, interpret, resolve_lang, ChatTurn, Lang};
use millet_code;
use millet_core::{
    Access, Agent, AuditEntry, Domain, Execution, Feedback, Learned, NetworkPolicy, Origin, Plan,
    ReadOnlyCommand, Step, Thinking,
};

pub enum State {
    Thinking {
        agent: Agent<Thinking>,
        draft: Vec<Step>,
        pending: Option<Plan>,
    },
    Executing {
        agent: Agent<Execution>,
    },
}

pub struct Session {
    state: Option<State>,
    log: Vec<String>,
    lang: Lang,
    teach_offer: Option<TeachOffer>,
}

impl Session {
    pub fn new(agent: Agent<Thinking>) -> Self {
        Self {
            state: Some(State::Thinking {
                agent,
                draft: Vec::new(),
                pending: None,
            }),
            log: Vec::new(),
            lang: resolve_lang(),
            teach_offer: None,
        }
    }

    pub fn lang(&self) -> Lang {
        self.lang
    }

    pub fn take_log(&mut self) -> Vec<String> {
        std::mem::take(&mut self.log)
    }

    pub fn status_line(&self) -> String {
        match self.state.as_ref() {
            Some(State::Thinking {
                agent,
                draft,
                pending,
            }) => {
                let phase = if pending.is_some() {
                    "plan ready"
                } else if !draft.is_empty() {
                    "drafting"
                } else {
                    "ready"
                };
                format!(
                    "{phase} · net={} · slm={} · tok={} · crystals={} · draft={}",
                    net_label(agent.policy()),
                    slm_label(agent),
                    agent.tokens_used(),
                    agent.memory().map(|m| m.crystals().len()).unwrap_or(0),
                    draft.len(),
                )
            }
            Some(State::Executing { agent }) => format!(
                "running · net={} · slm={} · steps={} · audit={} · tok={}",
                net_label(agent.policy()),
                slm_label(agent),
                agent.plan().steps().len(),
                agent.audit().entries().len(),
                agent.tokens_used()
            ),
            None => "idle".into(),
        }
    }

    pub fn hint_line(&self) -> String {
        match self.state.as_ref() {
            Some(State::Thinking { pending: Some(_), .. }) => match self.lang {
                Lang::Tr => "y çalıştır+öğren · n iptal · approve adım · /help · Esc çık".into(),
                Lang::En => "y run+learn · n cancel · approve step-mode · /help · Esc quit".into(),
            },
            Some(State::Thinking { .. }) => millet_chat::hint_line(self.lang),
            Some(State::Executing { .. }) => match self.lang {
                Lang::Tr => "y çalıştır+öğren · n abort · step · done[+|-] · /help · Esc çık".into(),
                Lang::En => "y run+learn · n abort · step · done[+|-] · /help · Esc quit".into(),
            },
            None => "Esc quit".into(),
        }
    }

    pub fn has_pending(&self) -> bool {
        matches!(
            self.state,
            Some(State::Thinking {
                pending: Some(_),
                ..
            })
        )
    }

    pub fn input_prompt(&self) -> &'static str {
        match self.state.as_ref() {
            Some(State::Thinking { pending: Some(_), .. }) => "approve › ",
            Some(State::Thinking { .. }) => "› ",
            Some(State::Executing { .. }) => "exec › ",
            None => "› ",
        }
    }

    pub fn panel_steps(&self) -> Vec<String> {
        match self.state.as_ref() {
            Some(State::Thinking {
                draft, pending, ..
            }) => {
                if let Some(plan) = pending {
                    let mut lines = vec![format_plan_header(plan)];
                    for (i, step) in plan.steps().iter().enumerate() {
                        lines.push(format_step(i, step));
                    }
                    lines
                } else if draft.is_empty() {
                    vec!["(empty draft)".into()]
                } else {
                    let mut lines = vec!["draft origin=manual".into()];
                    for (i, step) in draft.iter().enumerate() {
                        lines.push(format_step(i, step));
                    }
                    lines
                }
            }
            Some(State::Executing { agent }) => {
                let mut lines = vec![format_plan_header(agent.plan())];
                for (i, step) in agent.plan().steps().iter().enumerate() {
                    lines.push(format_step(i, step));
                }
                lines
            }
            None => Vec::new(),
        }
    }

    pub fn is_thinking(&self) -> bool {
        matches!(self.state, Some(State::Thinking { .. }))
    }

    fn emit(&mut self, line: impl Into<String>) {
        self.log.push(line.into());
    }

    // Returns true when the session should exit.
    pub fn dispatch(&mut self, line: &str) -> bool {
        let line = line.strip_prefix('/').unwrap_or(line).trim();
        if line.is_empty() {
            return false;
        }
        let (cmd, rest) = split_cmd(line);
        match cmd {
            "q" | "quit" | "exit" => return true,
            "help" | "?" => {
                self.emit("ask: type a task in plain language (Enter plans it; y runs, n cancels)");
                self.emit(
                    "cmds: status observe fetch allow deny add write raw clear show propose plan approve",
                );
                self.emit("exec: y/run step rollback done[+|-|0]  |  /cmd works too  |  quit");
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
                    "status" => self.emit(self_status_thinking(&agent, &draft, pending.is_some())),
                    "allow" => {
                        if rest.is_empty() {
                            self.emit("usage: allow <host>");
                        } else if agent.allow_host(rest).is_ok() {
                            self.emit(format!("net={}", net_label(agent.policy())));
                        } else {
                            self.emit(format!("invalid host: {rest}"));
                        }
                    }
                    "deny" => {
                        agent.disable_network();
                        self.emit(format!("net={}", net_label(agent.policy())));
                    }
                    "fetch" => {
                        if rest.is_empty() {
                            self.emit("usage: fetch <url>");
                        } else {
                            match agent.fetch(rest) {
                                Ok(resp) => {
                                    self.emit(format!(
                                        "status={} type={:?} bytes={}",
                                        resp.status,
                                        resp.content_type,
                                        resp.body.len()
                                    ));
                                    self.emit(String::from_utf8_lossy(&resp.body).into_owned());
                                }
                                Err(e) => self.emit(format!("fetch error: {e:?}")),
                            }
                        }
                    }
                    "observe" => {
                        if rest.is_empty() {
                            self.emit("usage: observe <read-only-command>");
                        } else {
                            match ReadOnlyCommand::parse(rest) {
                                Ok(ro) => match agent.observe(&ro) {
                                    Ok(out) => self.emit_output(
                                        out.exit_code,
                                        &out.stdout,
                                        &out.stderr,
                                        out.timed_out,
                                    ),
                                    Err(e) => self.emit(format!("observe error: {e:?}")),
                                },
                                Err(e) => self.emit(format!("not read-only: {e:?}")),
                            }
                        }
                    }
                    "add" => {
                        if rest.is_empty() {
                            self.emit("usage: add <command>");
                        } else {
                            draft.push(Step::new(rest));
                            self.emit(format!("draft +1 ({})", draft.len()));
                        }
                    }
                    "write" => match split_once(rest) {
                        Some((path, command)) if !command.is_empty() => {
                            draft.push(Step::new(command).writes(path));
                            self.emit(format!("draft +1 write ({})", draft.len()));
                        }
                        _ => self.emit("usage: write <path> <command>"),
                    },
                    "raw" => {
                        if rest.is_empty() {
                            self.emit("usage: raw <command>");
                        } else {
                            draft.push(Step::new(rest).unconfined());
                            self.emit(format!("draft +1 unconfined ({})", draft.len()));
                        }
                    }
                    "clear" => {
                        draft.clear();
                        pending = None;
                        self.emit("cleared");
                    }
                    "show" => {
                        for line in show_lines(pending.as_ref(), &draft) {
                            self.emit(line);
                        }
                    }
                    "propose" => {
                        if draft.is_empty() {
                            self.emit("draft empty; use add/write/raw first");
                        } else {
                            let steps = std::mem::take(&mut draft);
                            pending = Some(if rest.is_empty() {
                                agent.propose(steps)
                            } else {
                                agent.propose_for(rest, &[], steps)
                            });
                            self.emit("pending plan ready");
                            for line in plan_lines(pending.as_ref().unwrap()) {
                                self.emit(line);
                            }
                        }
                    }
                    "plan" => {
                        if rest.is_empty() {
                            self.emit("usage: plan <intent>");
                        } else {
                            match agent.plan(rest, &[]) {
                                Ok(Some(plan)) => {
                                    pending = Some(plan);
                                    for line in plan_lines(pending.as_ref().unwrap()) {
                                        self.emit(line);
                                    }
                                }
                                Ok(None) => self.emit("no crystal/model match"),
                                Err(e) => self.emit(format!("plan error: {e:?}")),
                            }
                        }
                    }
                    "approve" => match pending.take() {
                        Some(plan) => {
                            draft.clear();
                            self.state = Some(State::Executing {
                                agent: agent.into_execution(plan.approve()),
                            });
                            self.emit("approved — run / y to execute, n to abort");
                            return false;
                        }
                        None => self.emit("no pending plan"),
                    },
                    "y" | "yes" => {
                        if let Some(plan) = pending.take() {
                            self.teach_offer = None;
                            draft.clear();
                            let mut exec = agent.into_execution(plan.approve());
                            let ok = exec.run();
                            for entry in exec.audit().entries() {
                                self.emit_entry(entry);
                            }
                            self.emit(if ok { "ok" } else { "failed" });
                            let feedback = if ok {
                                Feedback::Positive
                            } else {
                                Feedback::Negative
                            };
                            let done = exec.conclude(feedback);
                            self.emit(format!("learned={}", format_learned(&done.learned)));
                            self.state = Some(State::Thinking {
                                agent: done.agent,
                                draft: Vec::new(),
                                pending: None,
                            });
                            return false;
                        }
                        if let Some(offer) = self.teach_offer.take() {
                            let steps: Vec<Step> =
                                offer.commands.iter().map(|c| Step::new(c.as_str())).collect();
                            match agent.teach(&offer.name, steps) {
                                Ok(learned) => {
                                    self.emit(format!(
                                        "taught={} name={}",
                                        format_learned(&Ok(learned)),
                                        offer.name
                                    ));
                                }
                                Err(e) => self.emit(format!("teach error: {e:?}")),
                            }
                            self.state = Some(State::Thinking {
                                agent,
                                draft,
                                pending,
                            });
                            return false;
                        }
                        self.emit("nothing pending — describe a task first");
                        self.state = Some(State::Thinking {
                            agent,
                            draft,
                            pending,
                        });
                        return false;
                    }
                    "n" | "no" => {
                        if pending.is_some() {
                            pending = None;
                            draft.clear();
                            self.emit("cancelled");
                        } else if self.teach_offer.take().is_some() {
                            self.emit(match self.lang {
                                Lang::Tr => "öğretme önerisi geçildi",
                                Lang::En => "teach offer skipped",
                            });
                        } else {
                            self.emit("cancelled");
                        }
                    }
                    other => {
                        let intent = if rest.is_empty() {
                            other.to_owned()
                        } else {
                            format!("{other} {rest}")
                        };
                        match interpret(&intent, self.lang) {
                            ChatTurn::Reply(msg) => self.emit(msg),
                            ChatTurn::ForwardTask(task) => {
                                if let Some(kind) = millet_code::parse_task(&task) {
                                    let steps = millet_code::to_steps(&kind);
                                    draft.clear();
                                    pending =
                                        Some(agent.propose_for(&task, &[], steps));
                                    self.emit(millet_code::describe(&kind));
                                    self.emit(format!("planned: {task}"));
                                    for line in plan_lines(pending.as_ref().unwrap()) {
                                        self.emit(line);
                                    }
                                    self.emit(
                                        "y = run + learn   n = cancel   approve = step mode",
                                    );
                                } else {
                                match agent.plan(&task, &[]) {
                                    Ok(Some(plan)) => {
                                        draft.clear();
                                        pending = Some(plan);
                                        self.emit(format!("planned: {task}"));
                                        for line in plan_lines(pending.as_ref().unwrap()) {
                                            self.emit(line);
                                        }
                                        self.emit(
                                            "y = run + learn   n = cancel   approve = step mode",
                                        );
                                    }
                                    Ok(None) => {
                                        if rest.is_empty() {
                                            match ReadOnlyCommand::parse(other) {
                                                Ok(ro) => match agent.observe(&ro) {
                                                    Ok(out) => self.emit_output(
                                                        out.exit_code,
                                                        &out.stdout,
                                                        &out.stderr,
                                                        out.timed_out,
                                                    ),
                                                    Err(e) => self.emit(format!(
                                                        "observe error: {e:?}"
                                                    )),
                                                },
                                                Err(_) => {
                                                    self.emit_plan_miss(&agent, &task);
                                                }
                                            }
                                        } else {
                                            self.emit_plan_miss(&agent, &task);
                                        }
                                    }
                                    Err(e) => self.emit(format!("plan error: {e:?}")),
                                }
                                }
                            }
                        }
                    }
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
                    "status" => self.emit(format!(
                        "mode=execution  slm={}  steps={}  audit={}  tokens={}",
                        slm_label(&agent),
                        agent.plan().steps().len(),
                        agent.audit().entries().len(),
                        agent.tokens_used()
                    )),
                    "show" => {
                        for line in plan_lines(agent.plan()) {
                            self.emit(line);
                        }
                    }
                    "step" => match agent.step() {
                        Some(entry) => self.emit_entry(entry),
                        None => self.emit("no more steps"),
                    },
                    "y" | "yes" | "run" => {
                        let ok = agent.run();
                        for entry in agent.audit().entries() {
                            self.emit_entry(entry);
                        }
                        self.emit(if ok { "ok" } else { "failed" });
                        if cmd == "y" || cmd == "yes" {
                            let feedback = if ok {
                                Feedback::Positive
                            } else {
                                Feedback::Negative
                            };
                            let done = agent.conclude(feedback);
                            self.emit(format!("learned={}", format_learned(&done.learned)));
                            self.state = Some(State::Thinking {
                                agent: done.agent,
                                draft: Vec::new(),
                                pending: None,
                            });
                            return false;
                        }
                    }
                    "n" | "no" => {
                        let report = agent.rollback();
                        self.emit(format!(
                            "aborted rollback restored={} failed={}",
                            report.restored, report.failed
                        ));
                        let (agent, _) = agent.into_thinking();
                        self.state = Some(State::Thinking {
                            agent,
                            draft: Vec::new(),
                            pending: None,
                        });
                        return false;
                    }
                    "rollback" => {
                        let report = agent.rollback();
                        self.emit(format!(
                            "rollback restored={} failed={}",
                            report.restored, report.failed
                        ));
                    }
                    "done" | "done+" | "done-" | "done0" => {
                        let token = match cmd {
                            "done+" => "+",
                            "done-" => "-",
                            "done0" => "0",
                            _ => rest,
                        };
                        let feedback = match token {
                            "+" | "pos" | "good" => Feedback::Positive,
                            "-" | "neg" | "bad" => Feedback::Negative,
                            "" | "0" | "none" => Feedback::None,
                            _ => {
                                self.emit("usage: done [+|-|0]");
                                self.state = Some(State::Executing { agent });
                                return false;
                            }
                        };
                        let done = agent.conclude(feedback);
                        self.emit(format!("learned={}", format_learned(&done.learned)));
                        self.state = Some(State::Thinking {
                            agent: done.agent,
                            draft: Vec::new(),
                            pending: None,
                        });
                        return false;
                    }
                    other => self.emit(format!("unknown / wrong mode: {other} (try help)")),
                }
                self.state = Some(State::Executing { agent });
                false
            }
            None => false,
        }
    }

    fn emit_output(&mut self, exit: Option<i32>, stdout: &[u8], stderr: &[u8], timed_out: bool) {
        if !stdout.is_empty() {
            self.emit(String::from_utf8_lossy(stdout).into_owned());
        }
        if !stderr.is_empty() {
            self.emit(String::from_utf8_lossy(stderr).into_owned());
        }
        match exit {
            Some(code) => self.emit(format!(
                "exit={code}{}",
                if timed_out { " timeout" } else { "" }
            )),
            None => self.emit(format!(
                "exit=none{}",
                if timed_out { " timeout" } else { "" }
            )),
        }
    }

    fn emit_entry(&mut self, entry: &AuditEntry) {
        self.emit_output(
            entry.exit_code,
            &entry.stdout,
            &entry.stderr,
            entry.timed_out,
        );
        self.emit(format!("$ {}", entry.command));
    }

    fn emit_plan_miss(&mut self, agent: &Agent<Thinking>, task: &str) {
        self.emit(clarify_message(self.lang));
        if let Some(mem) = agent.memory() {
            let near = rank_near(mem, task, 3);
            self.emit(format_miss_hint(self.lang, task, &near));
            if let Some(offer) = candidate_from_episodes(mem) {
                self.emit(format_teach_prompt(self.lang, &offer));
                self.teach_offer = Some(offer);
            }
        } else {
            self.emit(format_miss_hint(self.lang, task, &[]));
        }
    }
}

fn self_status_thinking(agent: &Agent<Thinking>, draft: &[Step], pending: bool) -> String {
    format!(
        "mode=thinking  net={}  slm={}  tokens={}  crystals={}  draft={}  pending={}",
        net_label(agent.policy()),
        slm_label(agent),
        agent.tokens_used(),
        agent.memory().map(|m| m.crystals().len()).unwrap_or(0),
        draft.len(),
        pending
    )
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

fn slm_label(agent: &Agent<impl millet_core::Mode>) -> &'static str {
    if agent.has_model() {
        "on"
    } else {
        "off"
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

fn format_plan_header(plan: &Plan) -> String {
    let origin = match plan.origin() {
        Origin::Manual => "manual".to_owned(),
        Origin::Crystal(id) => format!("crystal:{id}"),
        Origin::Model => "model".to_owned(),
    };
    format!(
        "origin={origin} tokens={} intent={:?}",
        plan.tokens(),
        plan.intent()
    )
}

fn format_step(i: usize, step: &Step) -> String {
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
    format!("  [{i}] ({access}) {}", step.command())
}

fn plan_lines(plan: &Plan) -> Vec<String> {
    let mut lines = vec![format_plan_header(plan)];
    for (i, step) in plan.steps().iter().enumerate() {
        lines.push(format_step(i, step));
    }
    lines
}

fn show_lines(pending: Option<&Plan>, draft: &[Step]) -> Vec<String> {
    if let Some(plan) = pending {
        plan_lines(plan)
    } else if draft.is_empty() {
        vec!["(empty)".into()]
    } else {
        let mut lines = vec!["draft origin=manual tokens=0".into()];
        for (i, step) in draft.iter().enumerate() {
            lines.push(format_step(i, step));
        }
        lines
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
