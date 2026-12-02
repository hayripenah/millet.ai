use crate::syntax::{self, Command};
use millet_core::{
    Access, Agent, AuditEntry, CommandSpec, Execution, Origin, Plan, ReadOnlyCommand,
    SkillRegistry, Thinking,
};

pub struct Outcome {
    pub lines: Vec<String>,
    pub quit: bool,
}

impl Outcome {
    fn print(lines: Vec<String>) -> Self {
        Self { lines, quit: false }
    }

    fn quit() -> Self {
        Self {
            lines: Vec::new(),
            quit: true,
        }
    }
}

enum Phase {
    Idle(Agent<Thinking>),
    Executing(Agent<Execution>),
}

impl Phase {
    fn placeholder() -> Self {
        Phase::Idle(Agent::new())
    }
}

pub struct Session {
    phase: Phase,
    registry: SkillRegistry,
    selected: Option<String>,
    pending: Option<Plan>,
}

impl Session {
    pub fn new(agent: Agent<Thinking>, registry: SkillRegistry) -> Self {
        Self {
            phase: Phase::Idle(agent),
            registry,
            selected: None,
            pending: None,
        }
    }

    pub fn skill_count(&self) -> usize {
        self.registry.skills().len()
    }

    pub fn root_display(&self) -> String {
        self.registry.root().display().to_string()
    }

    pub fn prompt(&self) -> &'static str {
        match self.phase {
            Phase::Executing(_) => "exec > ",
            Phase::Idle(_) if self.pending.is_some() => "approve > ",
            Phase::Idle(_) => "millet > ",
        }
    }

    pub fn dispatch(&mut self, input: &str) -> Outcome {
        match syntax::parse(input) {
            Command::Empty => Outcome::print(Vec::new()),
            Command::Skills => self.skills(),
            Command::Skill(name) => self.select_skill(&name),
            Command::Observe(command) => self.observe(&command),
            Command::Plan => self.plan(),
            Command::Approve { yes_unconfined } => self.approve(yes_unconfined),
            Command::Step => self.step(),
            Command::Run => self.run(),
            Command::Rollback => self.rollback(),
            Command::Done => Outcome::print(self.close_execution()),
            Command::Status => self.status(),
            Command::Clear => self.clear(),
            Command::Quit => Outcome::quit(),
            Command::Help => Outcome::print(help()),
            Command::Unknown(command) => Outcome::print(vec![format!("unknown command: {command}")]),
            Command::FreeText(text) => self.suggest(&text),
        }
    }

    fn skills(&mut self) -> Outcome {
        let mut lines = Vec::new();
        if self.registry.skills().is_empty() {
            lines.push(format!("no skills in {}", self.registry.root().display()));
        } else {
            for meta in self.registry.skills() {
                lines.push(format!("{}  {}", meta.name, meta.description));
            }
            if self.selected.is_none() {
                self.selected = self.registry.skills().first().map(|meta| meta.name.clone());
            }
            if let Some(name) = &self.selected {
                lines.push(format!("selected: {name}"));
            }
        }
        for issue in self.registry.issues() {
            lines.push(format!("issue: {issue}"));
        }
        Outcome::print(lines)
    }

    fn select_skill(&mut self, name: &str) -> Outcome {
        if self.execution().is_some() {
            return Outcome::print(vec!["finish the current plan first (/done)".into()]);
        }
        let skill = match self.registry.load_one(name) {
            Ok(skill) => skill,
            Err(error) => return Outcome::print(vec![format!("skill error: {error}")]),
        };
        let description = skill.meta.description.clone();
        let plan = skill.plan();
        let count = plan.steps().len();
        let unconfined = unconfined_steps(&plan);
        self.pending = Some(plan);
        self.selected = Some(name.to_owned());
        let mut lines = vec![
            format!("skill: {name}"),
            description,
            format!("{count} step(s), approval required: /approve"),
        ];
        if unconfined > 0 {
            lines.push(format!(
                "{unconfined} unconfined step(s); approve with /approve --yes-unconfined"
            ));
        }
        Outcome::print(lines)
    }

    fn observe(&self, command: &str) -> Outcome {
        let command = match ReadOnlyCommand::parse(command) {
            Ok(command) => command,
            Err(error) => return Outcome::print(vec![format!("not read-only: {error:?}")]),
        };
        let agent = match &self.phase {
            Phase::Idle(agent) => agent,
            Phase::Executing(_) => {
                return Outcome::print(vec!["cannot observe while executing".into()]);
            }
        };
        match agent.observe(&command) {
            Ok(output) => {
                let mut lines = vec![format!("$ {}", format_spec(command.spec()))];
                push_stream(&mut lines, "stdout", &output.stdout);
                push_stream(&mut lines, "stderr", &output.stderr);
                lines.push(exit_line(output.exit_code, output.timed_out));
                Outcome::print(lines)
            }
            Err(error) => Outcome::print(vec![format!("observe failed: {error:?}")]),
        }
    }

    fn plan(&mut self) -> Outcome {
        if self.execution().is_some() {
            return Outcome::print(vec!["finish the current plan first (/done)".into()]);
        }
        let Some(name) = self.selected.clone() else {
            return Outcome::print(vec!["no skill selected; use /skills or /skill --<name>".into()]);
        };
        let skill = match self.registry.load_one(&name) {
            Ok(skill) => skill,
            Err(error) => return Outcome::print(vec![format!("skill error: {error}")]),
        };
        let plan = skill.plan();
        let lines = plan_lines(&plan);
        self.pending = Some(plan);
        Outcome::print(lines)
    }

    fn approve(&mut self, yes_unconfined: bool) -> Outcome {
        if self.execution().is_some() {
            return Outcome::print(vec!["already executing; /done first".into()]);
        }
        let Some(plan) = self.pending.take() else {
            return Outcome::print(vec!["no plan to approve; use /skill --<name> or /plan".into()]);
        };
        let unconfined = unconfined_steps(&plan);
        if unconfined > 0 && !yes_unconfined {
            self.pending = Some(plan);
            return Outcome::print(vec![
                format!("{unconfined} unconfined step(s); approval blocked"),
                "re-run: /approve --yes-unconfined".into(),
            ]);
        }
        let count = plan.steps().len();
        let origin = origin_label(plan.origin());
        let Some(agent) = self.take_thinking() else {
            self.pending = Some(plan);
            return Outcome::print(vec!["no idle agent available".into()]);
        };
        self.phase = Phase::Executing(agent.into_execution(plan.approve()));
        Outcome::print(vec![format!("approved: {count} step(s) [{origin}]")])
    }

    fn step(&mut self) -> Outcome {
        let (mut lines, complete) = self.step_once();
        if complete {
            lines.push("plan complete".into());
            lines.extend(self.close_execution());
        }
        Outcome::print(lines)
    }

    fn step_once(&mut self) -> (Vec<String>, bool) {
        let Some(agent) = self.execution() else {
            return (vec!["no approved plan".into()], false);
        };
        let Some(entry) = agent.step().cloned() else {
            return (vec!["plan has no remaining steps; /done".into()], false);
        };
        let success = entry.success();
        let remaining = agent.remaining();
        let mut lines = entry_lines(&entry);
        if !success {
            lines.push("step failed".into());
        }
        (lines, success && remaining == 0)
    }

    fn run(&mut self) -> Outcome {
        if self.execution().is_none() {
            return Outcome::print(vec!["no approved plan".into()]);
        }
        let mut lines = Vec::new();
        let mut failed = false;
        loop {
            let Some(agent) = self.execution() else {
                break;
            };
            let Some(entry) = agent.step().cloned() else {
                break;
            };
            let success = entry.success();
            lines.extend(entry_lines(&entry));
            if !success {
                failed = true;
                lines.push("run stopped on failure".into());
                break;
            }
        }
        let remaining = self
            .execution()
            .map(|agent| agent.remaining())
            .unwrap_or(0);
        if !failed && remaining == 0 {
            lines.push("plan complete".into());
            lines.extend(self.close_execution());
        } else if !failed {
            lines.push(format!("{remaining} step(s) remaining"));
        }
        Outcome::print(lines)
    }

    fn rollback(&mut self) -> Outcome {
        let Some(agent) = self.execution() else {
            return Outcome::print(vec!["no approved plan".into()]);
        };
        let report = agent.rollback();
        Outcome::print(vec![
            format!(
                "rollback: {} restored, {} failed",
                report.restored, report.failed
            ),
            "use /done to close".into(),
        ])
    }

    fn close_execution(&mut self) -> Vec<String> {
        let phase = std::mem::replace(&mut self.phase, Phase::placeholder());
        match phase {
            Phase::Executing(agent) => {
                let (thinking, _audit) = agent.into_thinking();
                self.phase = Phase::Idle(thinking);
                self.pending = None;
                vec!["execution closed".into()]
            }
            other => {
                self.phase = other;
                vec!["no approved plan".into()]
            }
        }
    }

    fn status(&self) -> Outcome {
        let (mode, remaining, audited) = match &self.phase {
            Phase::Idle(_) => ("idle", 0, 0),
            Phase::Executing(agent) => (
                "executing",
                agent.remaining(),
                agent.audit().entries().len(),
            ),
        };
        let mut lines = vec![
            format!("mode: {mode}"),
            format!("skills: {}", self.registry.skills().len()),
            format!("root: {}", self.registry.root().display()),
        ];
        lines.push(match &self.selected {
            Some(name) => format!("selected: {name}"),
            None => "selected: none".into(),
        });
        if let Some(plan) = &self.pending {
            lines.push(format!(
                "pending: {} step(s) [{}]",
                plan.steps().len(),
                origin_label(plan.origin())
            ));
        } else {
            lines.push("pending: none".into());
        }
        if mode == "executing" {
            lines.push(format!("remaining: {remaining}, audited: {audited}"));
        }
        Outcome::print(lines)
    }

    fn clear(&mut self) -> Outcome {
        if self.execution().is_some() {
            return Outcome::print(vec!["cannot clear while executing".into()]);
        }
        self.pending = None;
        self.selected = None;
        Outcome::print(vec!["cleared".into()])
    }

    fn suggest(&self, text: &str) -> Outcome {
        let matches = self.registry.match_query(text);
        if matches.is_empty() {
            return Outcome::print(vec![
                "no matching skill".into(),
                "use /skills or /skill --<name>".into(),
            ]);
        }
        let mut lines = vec!["matching skills:".into()];
        for meta in matches {
            lines.push(format!("{}  {}", meta.name, meta.description));
        }
        lines.push("select with /skill --<name>".into());
        Outcome::print(lines)
    }

    fn execution(&mut self) -> Option<&mut Agent<Execution>> {
        match &mut self.phase {
            Phase::Executing(agent) => Some(agent),
            Phase::Idle(_) => None,
        }
    }

    fn take_thinking(&mut self) -> Option<Agent<Thinking>> {
        let phase = std::mem::replace(&mut self.phase, Phase::placeholder());
        match phase {
            Phase::Idle(agent) => Some(agent),
            other => {
                self.phase = other;
                None
            }
        }
    }
}

fn plan_lines(plan: &Plan) -> Vec<String> {
    let count = plan.steps().len();
    let mut lines = vec![format!(
        "plan: {count} step(s) [{}]",
        origin_label(plan.origin())
    )];
    for (index, step) in plan.steps().iter().enumerate() {
        let access = match step.access() {
            Access::ReadOnly => "ro".to_owned(),
            Access::Writes(paths) => {
                let paths = paths
                    .iter()
                    .map(|path| path.display().to_string())
                    .collect::<Vec<_>>()
                    .join(",");
                format!("w {paths}")
            }
            Access::Unconfined => "unc".to_owned(),
        };
        lines.push(format!("{}. [{access}] {}", index + 1, step.command()));
    }
    lines
}

fn unconfined_steps(plan: &Plan) -> usize {
    plan.steps()
        .iter()
        .filter(|step| matches!(step.access(), Access::Unconfined))
        .count()
}

fn origin_label(origin: &Origin) -> String {
    match origin {
        Origin::Manual => "manual".to_owned(),
        Origin::Skill(name) => format!("skill:{name}"),
    }
}

fn format_spec(spec: &CommandSpec) -> String {
    std::iter::once(spec.program())
        .chain(spec.args().iter().map(String::as_str))
        .collect::<Vec<_>>()
        .join(" ")
}

fn entry_lines(entry: &AuditEntry) -> Vec<String> {
    let mut lines = vec![format!("$ {}", entry.command)];
    push_stream(&mut lines, "stdout", &entry.stdout);
    push_stream(&mut lines, "stderr", &entry.stderr);
    lines.push(exit_line(entry.exit_code, entry.timed_out));
    lines
}

fn push_stream(lines: &mut Vec<String>, label: &str, bytes: &[u8]) {
    let text = String::from_utf8_lossy(bytes);
    let text = text.trim_end_matches(['\r', '\n']);
    if text.is_empty() {
        return;
    }
    if label != "stdout" {
        lines.push(format!("{label}:"));
    }
    lines.extend(text.lines().map(str::to_owned));
}

fn exit_line(code: Option<i32>, timed_out: bool) -> String {
    if timed_out {
        return "exit: timeout".to_owned();
    }
    match code {
        Some(code) => format!("exit: {code}"),
        None => "exit: none".to_owned(),
    }
}

fn help() -> Vec<String> {
    vec![
        "/skills                 list skills",
        "/skill --<name>         select a skill and build its plan",
        "/observe <cmd>          run one read-only command",
        "/plan                   rebuild the selected skill plan",
        "/approve [--yes-unconfined]  approve the pending plan",
        "/step                   run one approved step",
        "/run                    run all remaining approved steps",
        "/rollback               restore write snapshots",
        "/done                   close the current execution",
        "/status                 show session state",
        "/clear                  clear selection and pending plan",
        "/help                   show commands",
        "/quit                   exit",
        "free text               suggest matching skills",
    ]
    .into_iter()
    .map(str::to_owned)
    .collect()
}
