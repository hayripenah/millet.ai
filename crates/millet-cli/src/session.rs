use crate::orchestrator::{self, OrchResult};
use crate::router::{self, ModuleFlags, ModuleNeed};
use crate::syntax::{self, command_menu, SlashCmd};
use crate::ui;
use millet_brain::{plan_needs_privilege, step_needs_privilege, Brain, TeachOffer};
use millet_chat::{
    clarify_if_enabled, resolve_lang, ChatGate, ChatTurn, Lang,
};
use millet_code;
use millet_core::{
    Access, Agent, AuditEntry, Domain, Execution, Feedback, FetchError, Learned, NetworkPolicy,
    Origin, Plan, ReadOnlyCommand, Step, Thinking,
};

const ANSWER_SLM_TOKENS: usize = 192;
const EVIDENCE_CHARS: usize = 800;

struct ConsentPending {
    need: ModuleNeed,
    prompt: String,
    /// If true, user already denied enable — run degraded without re-prompting.
    degraded: bool,
}

enum PrivilegePending {
    StepMode(Plan),
    RunMode(Plan),
}

impl PrivilegePending {
    fn plan(&self) -> &Plan {
        match self {
            Self::StepMode(p) | Self::RunMode(p) => p,
        }
    }
}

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
    modules: ModuleFlags,
    teach_offer: Option<TeachOffer>,
    privilege_pending: Option<PrivilegePending>,
    consent_pending: Option<ConsentPending>,
    turns: u32,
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
            modules: ModuleFlags::default(),
            teach_offer: None,
            privilege_pending: None,
            consent_pending: None,
            turns: 0,
        }
    }

    pub fn lang(&self) -> Lang {
        self.lang
    }

    fn chat_gate(&self) -> ChatGate {
        if self.modules.chat {
            ChatGate::enabled()
        } else {
            ChatGate::disabled()
        }
    }

    fn brain_gate(&self) -> Brain {
        if self.modules.brain {
            Brain::enabled()
        } else {
            Brain::new()
        }
    }

    pub fn take_log(&mut self) -> Vec<String> {
        std::mem::take(&mut self.log)
    }

    pub fn module_badges(&self) -> String {
        let mut out = String::new();
        if self.modules.chat {
            out.push_str(millet_chat::badge(self.lang));
        }
        if self.modules.brain {
            out.push_str(millet_brain::badge(self.lang));
        }
        out
    }

    /// Header chrome: active module badges only (no ready/net/slm/crystal/draft).
    pub fn status_line(&self) -> String {
        self.module_badges()
    }

    pub fn hint_line(&self) -> String {
        if self.consent_pending.as_ref().is_some_and(|c| !c.degraded) {
            return ui::hint_consent(self.lang).into();
        }
        if self.privilege_pending.is_some() {
            return ui::hint_privilege(self.lang).into();
        }
        match self.state.as_ref() {
            Some(State::Thinking { pending: Some(_), .. }) => ui::hint_approve(self.lang).into(),
            Some(State::Thinking { .. }) => ui::hint_ready(self.lang).into(),
            Some(State::Executing { .. }) => ui::hint_exec(self.lang).into(),
            None => "ctrl+c exit".into(),
        }
    }

    pub fn set_lang(&mut self, lang: Lang) {
        self.lang = lang;
    }

    pub fn has_pending(&self) -> bool {
        matches!(
            self.state,
            Some(State::Thinking {
                pending: Some(_),
                ..
            })
        ) || self.teach_offer.is_some()
            || self.privilege_pending.is_some()
            || self
                .consent_pending
                .as_ref()
                .is_some_and(|c| !c.degraded)
    }

    pub fn input_prompt(&self) -> &'static str {
        if self.consent_pending.as_ref().is_some_and(|c| !c.degraded) {
            return "consent › ";
        }
        if self.privilege_pending.is_some() {
            return "privilege › ";
        }
        match self.state.as_ref() {
            Some(State::Thinking { pending: Some(_), .. }) => "approve › ",
            Some(State::Thinking { .. }) => "› ",
            Some(State::Executing { .. }) => "exec › ",
            None => "› ",
        }
    }

    pub fn panel_steps(&self) -> Vec<String> {
        if let Some(privp) = self.privilege_pending.as_ref() {
            return plan_lines(privp.plan());
        }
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

    pub fn show_home(&self) -> bool {
        match &self.state {
            Some(State::Thinking {
                pending: None,
                draft,
                ..
            }) => draft.is_empty() && self.teach_offer.is_none() && self.turns < 2,
            _ => false,
        }
    }

    fn emit(&mut self, line: impl Into<String>) {
        self.log.push(line.into());
    }

    fn emit_help(&mut self) {
        match self.lang {
            Lang::Tr => {
                self.emit("Düz metinle görev yazın veya /komut --bayrak kullanın.");
                self.emit("Onay parametreleri: --y / --yes · --n / --no");
            }
            Lang::En => {
                self.emit("Describe a task in plain language, or use /commands with --flags.");
                self.emit("Approve parameters: --y / --yes · --n / --no");
            }
        }
        for entry in command_menu() {
            if entry.flags.is_empty() {
                self.emit(format!("  {:<12} {}", entry.cmd, entry.desc(self.lang)));
            } else {
                self.emit(format!(
                    "  {:<12} {}  {}",
                    entry.cmd,
                    entry.desc(self.lang),
                    entry.flags
                ));
            }
        }
    }

    // Returns true when the session should exit.
    pub fn dispatch(&mut self, line: &str) -> bool {
        let line = line.trim();
        if line.is_empty() {
            return false;
        }
        self.turns = self.turns.saturating_add(1);

        if line.starts_with('/') {
            match syntax::parse_slash(line) {
                Ok(cmd) => return self.dispatch_slash(cmd),
                Err(e) => {
                    self.emit(e);
                    return false;
                }
            }
        }

        // Approve parameters: --yes/--y/--no/--n (and bare y/n).
        let lower = line.to_ascii_lowercase();
        let alias = matches!(
            lower.as_str(),
            "y" | "yes" | "n" | "no" | "--y" | "--yes" | "--n" | "--no"
        );
        let can_alias =
            self.has_pending() || matches!(self.state, Some(State::Executing { .. }));
        if alias && can_alias {
            let name = match lower.as_str() {
                "y" | "yes" | "--y" | "--yes" => "yes",
                _ => "no",
            };
            return self.dispatch_action(name);
        }
        if alias && !can_alias {
            self.emit(match self.lang {
                Lang::Tr => "onaylanacak bir plan yok — önce bir görev yazın",
                Lang::En => "nothing to approve — describe a task first",
            });
            return false;
        }

        // Free-form: chat / code / plan (not a system command).
        self.dispatch_freeform(line)
    }

    fn dispatch_action(&mut self, name: &str) -> bool {
        // Internal approve/cancel — not exposed as /yes /no.
        self.dispatch_slash_body(SlashCmd {
            name: name.into(),
            flags: Default::default(),
        })
    }

    fn dispatch_slash(&mut self, cmd: SlashCmd) -> bool {
        match cmd.name.as_str() {
            "q" | "quit" | "exit" => return true,
            "help" | "?" => {
                self.emit_help();
                return false;
            }
            "lang" => {
                if cmd.has_flag("tr") && !cmd.has_flag("en") {
                    self.set_lang(Lang::Tr);
                    self.emit(ui::lang_set(Lang::Tr));
                } else if cmd.has_flag("en") && !cmd.has_flag("tr") {
                    self.set_lang(Lang::En);
                    self.emit(ui::lang_set(Lang::En));
                } else {
                    self.emit(match self.lang {
                        Lang::Tr => "kullanım: /lang --tr  veya  /lang --en",
                        Lang::En => "usage: /lang --tr  or  /lang --en",
                    });
                }
                return false;
            }
            "module" => {
                self.dispatch_module(&cmd);
                return false;
            }
            "yes" | "no" => {
                self.emit(match self.lang {
                    Lang::Tr => "/yes ve /no kaldırıldı — --y / --yes veya --n / --no kullanın",
                    Lang::En => "/yes and /no removed — use --y / --yes or --n / --no",
                });
                return false;
            }
            _ => {}
        }
        self.dispatch_slash_body(cmd)
    }

    fn dispatch_slash_body(&mut self, cmd: SlashCmd) -> bool {

        match self.state.take() {
            Some(State::Thinking {
                mut agent,
                mut draft,
                mut pending,
            }) => {
                match cmd.name.as_str() {
                    "status" => self.emit(self_status_thinking(&agent, &draft, pending.is_some())),
                    "allow" => match cmd.require("host") {
                        Ok(host) => {
                            if agent.allow_host(host).is_ok() {
                                self.emit(format!("net={}", net_label(agent.policy())));
                            } else {
                                self.emit(format!("invalid host: {host}"));
                            }
                        }
                        Err(e) => self.emit(format!("{e}  (usage: /allow --host example.com)")),
                    },
                    "deny" => {
                        agent.disable_network();
                        self.emit(format!("net={}", net_label(agent.policy())));
                    }
                    "fetch" => match cmd.require("url") {
                        Ok(url) => match agent.fetch(url) {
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
                        },
                        Err(e) => self.emit(format!("{e}  (usage: /fetch --url https://…)")),
                    },
                    "observe" => match cmd.require("cmd") {
                        Ok(c) => match ReadOnlyCommand::parse(c) {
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
                        },
                        Err(e) => self.emit(format!("{e}  (usage: /observe --cmd whoami)")),
                    },
                    "add" => match cmd.require("cmd") {
                        Ok(c) => {
                            draft.push(Step::new(c));
                            self.emit(format!("draft +1 ({})", draft.len()));
                        }
                        Err(e) => self.emit(format!("{e}  (usage: /add --cmd whoami)")),
                    },
                    "write" => match (cmd.require("path"), cmd.require("cmd")) {
                        (Ok(path), Ok(c)) => {
                            draft.push(Step::new(c).writes(path));
                            self.emit(format!("draft +1 write ({})", draft.len()));
                        }
                        (Err(e), _) | (_, Err(e)) => {
                            self.emit(format!("{e}  (usage: /write --path out.txt --cmd …)"))
                        }
                    },
                    "raw" => match cmd.require("cmd") {
                        Ok(c) => {
                            draft.push(Step::new(c).unconfined());
                            self.emit(format!("draft +1 unconfined ({})", draft.len()));
                        }
                        Err(e) => self.emit(format!("{e}  (usage: /raw --cmd …)")),
                    },
                    "clear" => {
                        draft.clear();
                        pending = None;
                        self.teach_offer = None;
                        self.privilege_pending = None;
                        self.emit("cleared");
                    }
                    "show" => {
                        for line in show_lines(pending.as_ref(), &draft) {
                            self.emit(line);
                        }
                    }
                    "propose" => {
                        if draft.is_empty() {
                            self.emit("draft empty; use /add --cmd … first");
                        } else {
                            let steps = std::mem::take(&mut draft);
                            let intent = cmd.flag("intent");
                            pending = Some(match intent {
                                Some(i) => agent.propose_for(i, &[], steps),
                                None => agent.propose(steps),
                            });
                            self.emit("pending plan ready");
                            for line in plan_lines(pending.as_ref().unwrap()) {
                                self.emit(line);
                            }
                        }
                    }
                    "plan" => match cmd.require("intent") {
                        Ok(intent) => match agent.plan(intent, &[]) {
                            Ok(Some(plan)) => {
                                pending = Some(plan);
                                for line in plan_lines(pending.as_ref().unwrap()) {
                                    self.emit(line);
                                }
                            }
                            Ok(None) => self.emit_plan_miss(&agent, intent),
                            Err(e) => self.emit(format!("plan error: {e:?}")),
                        },
                        Err(e) => self.emit(format!("{e}  (usage: /plan --intent \"…\")")),
                    },
                    "approve" => match pending.take() {
                        Some(plan) => {
                            draft.clear();
                            self.teach_offer = None;
                            if plan_needs_privilege(plan.steps()) {
                                self.emit_privilege_prompts(plan.steps());
                                self.privilege_pending = Some(PrivilegePending::StepMode(plan));
                            } else {
                                self.state = Some(State::Executing {
                                    agent: agent.into_execution(plan.approve()),
                                });
                                self.emit(match self.lang {
                                    Lang::Tr => "onaylandı — /run veya --y çalıştır, --n iptal",
                                    Lang::En => "approved — /run or --y to execute, --n to abort",
                                });
                                return false;
                            }
                        }
                        None => self.emit("no pending plan"),
                    },
                    "yes" => {
                        return self.thinking_yes(agent, draft, pending);
                    }
                    "no" => {
                        if let Some(mut c) = self.consent_pending.take() {
                            if !c.degraded {
                                self.emit(ui::capability_denied(self.lang));
                                c.degraded = true;
                                let prompt = c.prompt.clone();
                                self.consent_pending = Some(c);
                                self.run_orchestrated(
                                    &mut agent,
                                    &mut draft,
                                    &mut pending,
                                    &prompt,
                                    true,
                                );
                                self.consent_pending = None;
                            } else {
                                self.emit("nothing to cancel");
                            }
                        } else if self.privilege_pending.take().is_some() {
                            pending = None;
                            draft.clear();
                            self.emit(ui::privilege_denied(self.lang));
                        } else if pending.is_some() {
                            pending = None;
                            draft.clear();
                            self.emit("cancelled");
                        } else if self.teach_offer.take().is_some() {
                            self.emit("teach offer skipped");
                        } else {
                            self.emit("nothing to cancel");
                        }
                    }
                    "run" | "step" | "rollback" | "done" => {
                        self.emit(match self.lang {
                            Lang::Tr => "yanlış mod: önce planı onaylayın (/approve veya --y)",
                            Lang::En => "wrong mode: approve a plan first (/approve or --y)",
                        });
                    }
                    other => {
                        self.emit(format!(
                            "unknown command /{other} — try /help (commands require / and --flags)"
                        ));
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
                match cmd.name.as_str() {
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
                    "run" => {
                        let ok = agent.run();
                        for entry in agent.audit().entries() {
                            self.emit_entry(entry);
                        }
                        self.emit(if ok { "ok" } else { "failed" });
                    }
                    "yes" => {
                        let ok = agent.run();
                        for entry in agent.audit().entries() {
                            self.emit_entry(entry);
                        }
                        self.emit(if ok { "ok" } else { "failed" });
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
                    "no" => {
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
                    "done" => {
                        let token = cmd.flag("feedback").unwrap_or("0");
                        let feedback = match token {
                            "+" | "pos" | "good" => Feedback::Positive,
                            "-" | "neg" | "bad" => Feedback::Negative,
                            "0" | "none" => Feedback::None,
                            _ => {
                                self.emit("usage: /done --feedback +|-|0");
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
                    other => self.emit(format!(
                        "unknown / wrong mode: /{other} (try /help)"
                    )),
                }
                self.state = Some(State::Executing { agent });
                false
            }
            None => false,
        }
    }

    fn thinking_yes(
        &mut self,
        mut agent: Agent<Thinking>,
        mut draft: Vec<Step>,
        mut pending: Option<Plan>,
    ) -> bool {
        if let Some(consent) = self.consent_pending.take() {
            if !consent.degraded {
                let pending_need = consent.need.pending_consent(&self.modules, agent.policy());
                if pending_need.chat {
                    self.modules.chat = true;
                    self.emit(module_toggle_msg(self.lang, "chat", true));
                }
                if pending_need.brain {
                    self.modules.brain = true;
                    self.emit(module_toggle_msg(self.lang, "brain", true));
                }
                for host in &pending_need.net_hosts {
                    if agent.allow_host(host).is_ok() {
                        self.emit(format!("allowed host: {host}"));
                    } else {
                        self.emit(format!("invalid host: {host}"));
                    }
                }
                let prompt = consent.prompt;
                self.run_orchestrated(&mut agent, &mut draft, &mut pending, &prompt, false);
                self.state = Some(State::Thinking {
                    agent,
                    draft,
                    pending,
                });
                return false;
            }
            // degraded leftover — fall through
        }
        if let Some(privp) = self.privilege_pending.take() {
            return self.finish_privilege(agent, privp);
        }
        if let Some(plan) = pending.take() {
            self.teach_offer = None;
            if plan_needs_privilege(plan.steps()) {
                self.emit_privilege_prompts(plan.steps());
                self.privilege_pending = Some(PrivilegePending::RunMode(plan));
                self.state = Some(State::Thinking {
                    agent,
                    draft: Vec::new(),
                    pending: None,
                });
                return false;
            }
            return self.run_approved(agent, plan);
        }
        if let Some(offer) = self.teach_offer.take() {
            let mut agent = agent;
            let steps: Vec<Step> = offer.commands.iter().map(|c| Step::new(c.as_str())).collect();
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
        false
    }

    fn finish_privilege(&mut self, agent: Agent<Thinking>, pending: PrivilegePending) -> bool {
        match pending {
            PrivilegePending::StepMode(plan) => {
                self.state = Some(State::Executing {
                    agent: agent.into_execution(plan.approve()),
                });
                self.emit(match self.lang {
                    Lang::Tr => "yetki onaylandı — /run veya --y çalıştır, --n iptal",
                    Lang::En => "privilege granted — /run or --y to execute, --n to abort",
                });
                false
            }
            PrivilegePending::RunMode(plan) => self.run_approved(agent, plan),
        }
    }

    fn run_approved(&mut self, agent: Agent<Thinking>, plan: Plan) -> bool {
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
        false
    }

    fn emit_privilege_prompts(&mut self, steps: &[Step]) {
        self.emit(match self.lang {
            Lang::Tr => "yükseltilmiş / Unconfined adımlar için ek onay gerekli",
            Lang::En => "elevated / Unconfined steps need extra consent",
        });
        for step in steps.iter().filter(|s| step_needs_privilege(s)) {
            self.emit(ui::privilege_consent(self.lang, step.command()));
        }
    }

    fn dispatch_module(&mut self, cmd: &SlashCmd) {
        let list = cmd.has_flag("list");
        let chat = cmd.has_flag("chat");
        let brain = cmd.has_flag("brain");
        if !list && !chat && !brain {
            self.emit(match self.lang {
                Lang::Tr => "kullanım: /module --chat | --brain | --list",
                Lang::En => "usage: /module --chat | --brain | --list",
            });
            return;
        }
        if chat {
            self.modules.chat = !self.modules.chat;
            self.emit(module_toggle_msg(self.lang, "chat", self.modules.chat));
        }
        if brain {
            self.modules.brain = !self.modules.brain;
            self.emit(module_toggle_msg(self.lang, "brain", self.modules.brain));
        }
        if list || chat || brain {
            self.emit_module_list();
        }
    }

    fn emit_module_list(&mut self) {
        let chat_on = if self.modules.chat { "on" } else { "off" };
        let brain_on = if self.modules.brain { "on" } else { "off" };
        let badges = self.module_badges();
        let badge_part = if badges.is_empty() {
            String::new()
        } else {
            format!(" {badges}")
        };
        self.emit(match self.lang {
            Lang::Tr => format!(
                "modüller: chat={chat_on} ({}) · brain={brain_on} ({}){badge_part}",
                millet_chat::badge(Lang::Tr),
                millet_brain::badge(Lang::Tr),
            ),
            Lang::En => format!(
                "modules: chat={chat_on} ({}) · brain={brain_on} ({}){badge_part}",
                millet_chat::badge(Lang::En),
                millet_brain::badge(Lang::En),
            ),
        });
    }

    fn dispatch_freeform(&mut self, line: &str) -> bool {
        let taken = self.state.take();
        let Some(State::Thinking {
            mut agent,
            mut draft,
            mut pending,
        }) = taken
        else {
            self.state = taken;
            self.emit(match self.lang {
                Lang::Tr => "serbest görev yalnızca düşünme modunda — --y / --n / /run / /step",
                Lang::En => "free-form tasks only in thinking mode — use --y / --n / /run / /step",
            });
            return false;
        };

        // Clear stale degraded consent when a new prompt arrives
        self.consent_pending = None;

        let need = router::route(line, &self.modules, agent.policy());
        if need.requires_enable_or_net(&self.modules, agent.policy()) {
            let pending_need = need.pending_consent(&self.modules, agent.policy());
            for msg in ui::capability_consent(
                self.lang,
                pending_need.chat,
                pending_need.brain,
                &pending_need.net_hosts,
            ) {
                self.emit(msg);
            }
            self.consent_pending = Some(ConsentPending {
                need,
                prompt: line.trim().to_owned(),
                degraded: false,
            });
            self.state = Some(State::Thinking {
                agent,
                draft,
                pending,
            });
            return false;
        }

        self.run_orchestrated(&mut agent, &mut draft, &mut pending, line, false);

        self.state = Some(State::Thinking {
            agent,
            draft,
            pending,
        });
        false
    }

    fn run_orchestrated(
        &mut self,
        agent: &mut Agent<Thinking>,
        draft: &mut Vec<Step>,
        pending: &mut Option<Plan>,
        line: &str,
        degraded: bool,
    ) {
        let chat_on = self.modules.chat;
        let brain_on = self.modules.brain;
        let orch = orchestrator::run(line, self.lang, chat_on, brain_on, agent.memory());

        let _ = orch.mode;

        let evidence = self.collect_evidence(agent, line, degraded);
        self.apply_orch_result(agent, draft, pending, line, &orch, &evidence);
    }

    fn collect_evidence(
        &mut self,
        agent: &mut Agent<Thinking>,
        line: &str,
        degraded: bool,
    ) -> String {
        if degraded {
            return String::new();
        }
        let hosts = router::extract_hosts(line);
        let mut evidence = String::new();
        for host in hosts {
            let Some(domain) = Domain::new(&host) else {
                continue;
            };
            if !agent.policy().allows(&domain) {
                // Mid-turn deny → raise consent once more for this host
                let mut need = ModuleNeed::default();
                need.net_hosts.push(host.clone());
                if need.requires_enable_or_net(&self.modules, agent.policy()) {
                    for msg in ui::capability_consent(self.lang, false, false, &need.net_hosts) {
                        self.emit(msg);
                    }
                    self.consent_pending = Some(ConsentPending {
                        need: router::route(line, &self.modules, agent.policy()),
                        prompt: line.trim().to_owned(),
                        degraded: false,
                    });
                }
                continue;
            }
            let url = format!("https://{host}/");
            match agent.fetch(&url) {
                Ok(resp) => {
                    let body = String::from_utf8_lossy(&resp.body);
                    let snip: String = body.chars().take(EVIDENCE_CHARS).collect();
                    if !evidence.is_empty() {
                        evidence.push_str("\n---\n");
                    }
                    evidence.push_str(&format!("GET {} → {}\n{snip}", resp.url, resp.status));
                }
                Err(FetchError::Disabled) | Err(FetchError::Denied { .. }) => {
                    let mut need = ModuleNeed::default();
                    need.net_hosts.push(host);
                    for msg in ui::capability_consent(self.lang, false, false, &need.net_hosts) {
                        self.emit(msg);
                    }
                    self.consent_pending = Some(ConsentPending {
                        need: {
                            let mut n = router::route(line, &self.modules, agent.policy());
                            n.net_hosts = need.net_hosts;
                            n
                        },
                        prompt: line.trim().to_owned(),
                        degraded: false,
                    });
                }
                Err(e) => self.emit(format!("fetch error: {e:?}")),
            }
        }
        evidence
    }

    fn apply_orch_result(
        &mut self,
        agent: &mut Agent<Thinking>,
        draft: &mut Vec<Step>,
        pending: &mut Option<Plan>,
        line: &str,
        orch: &OrchResult,
        evidence: &str,
    ) {
        let mut handled_answer = false;
        let mut forwarded: Option<String> = None;

        if let Some(chat) = &orch.chat {
            match &chat.turn {
                ChatTurn::Reply(msg) => self.emit(msg.clone()),
                ChatTurn::Answer(prompt) => {
                    handled_answer = true;
                    let outline = chat
                        .outline
                        .clone()
                        .unwrap_or_else(|| millet_chat::answer_outline(self.lang, prompt));
                    let slm_fill = match agent.generate_text(
                        &format!("Answer clearly:\n{prompt}\n"),
                        ANSWER_SLM_TOKENS,
                    ) {
                        Ok(Some((text, _))) => Some(text),
                        Ok(None) => None,
                        Err(e) => {
                            self.emit(format!("slm error: {e:?}"));
                            None
                        }
                    };
                    let rich = orchestrator::compose_rich_answer(
                        self.lang,
                        prompt,
                        &outline,
                        evidence,
                        slm_fill.as_deref(),
                    );
                    self.emit(rich);
                }
                ChatTurn::ForwardTask(task) => {
                    forwarded = Some(task.clone());
                }
            }
        }

        let brain_steps = orch
            .brain
            .as_ref()
            .map(|b| b.steps.clone())
            .unwrap_or_default();

        if !brain_steps.is_empty() {
            draft.clear();
            *pending = Some(agent.propose_for(line, &[], brain_steps));
            self.emit(match self.lang {
                Lang::Tr => format!("beyin ops planı: {line}"),
                Lang::En => format!("brain ops plan: {line}"),
            });
            for pline in plan_lines(pending.as_ref().unwrap()) {
                self.emit(pline);
            }
            self.emit(match self.lang {
                Lang::Tr => "--y çalıştır+öğren · --n iptal · /approve adım modu",
                Lang::En => "--y run+learn · --n cancel · /approve step mode",
            });
            if let Some(b) = &orch.brain {
                if let Some(offer) = &b.teach {
                    if let Some(prompt) = self.brain_gate().teach_prompt(self.lang, offer) {
                        self.emit(prompt);
                        self.teach_offer = Some(offer.clone());
                    }
                }
            }
            return;
        }

        if let Some(task) = forwarded {
            self.handle_forward_task(agent, draft, pending, &task, line);
            if let Some(b) = &orch.brain {
                if pending.is_none() {
                    if let Some(mem) = agent.memory() {
                        if !b.near.is_empty() {
                            if let Some(hint) =
                                self.brain_gate().miss_hint(self.lang, &task, &b.near)
                            {
                                self.emit(hint);
                            }
                        }
                        let _ = mem;
                    }
                }
            }
            return;
        }

        if handled_answer {
            return;
        }

        // No chat muscle / no reply: treat as forward task (core plan path)
        if orch.chat.is_none() {
            self.handle_forward_task(agent, draft, pending, line.trim(), line);
            if let Some(b) = &orch.brain {
                if pending.is_none() && self.modules.brain {
                    if let Some(hint) = self.brain_gate().miss_hint(self.lang, line, &b.near) {
                        self.emit(hint);
                    }
                    if let Some(offer) = &b.teach {
                        if let Some(prompt) = self.brain_gate().teach_prompt(self.lang, offer) {
                            self.emit(prompt);
                            self.teach_offer = Some(offer.clone());
                        }
                    }
                }
            }
        }
    }

    fn handle_forward_task(
        &mut self,
        agent: &mut Agent<Thinking>,
        draft: &mut Vec<Step>,
        pending: &mut Option<Plan>,
        task: &str,
        raw_line: &str,
    ) {
        if let Some(kind) = millet_code::parse_task(task) {
            let steps = millet_code::to_steps(&kind);
            draft.clear();
            *pending = Some(agent.propose_for(task, &[], steps));
            self.emit(millet_code::describe(&kind));
            self.emit(format!("planned: {task}"));
            for line in plan_lines(pending.as_ref().unwrap()) {
                self.emit(line);
            }
            self.emit(match self.lang {
                Lang::Tr => "--y çalıştır+öğren · --n iptal · /approve adım modu",
                Lang::En => "--y run+learn · --n cancel · /approve step mode",
            });
            return;
        }
        match agent.plan(task, &[]) {
            Ok(Some(plan)) => {
                draft.clear();
                *pending = Some(plan);
                self.emit(format!("planned: {task}"));
                for line in plan_lines(pending.as_ref().unwrap()) {
                    self.emit(line);
                }
                self.emit(match self.lang {
                    Lang::Tr => "--y çalıştır+öğren · --n iptal · /approve adım modu",
                    Lang::En => "--y run+learn · --n cancel · /approve step mode",
                });
            }
            Ok(None) => {
                if let Ok(ro) = ReadOnlyCommand::parse(raw_line) {
                    match agent.observe(&ro) {
                        Ok(out) => self.emit_output(
                            out.exit_code,
                            &out.stdout,
                            &out.stderr,
                            out.timed_out,
                        ),
                        Err(e) => self.emit(format!("observe error: {e:?}")),
                    }
                } else {
                    self.emit_plan_miss(agent, task);
                }
            }
            Err(e) => self.emit(format!("plan error: {e:?}")),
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
        if let Some(msg) = clarify_if_enabled(self.chat_gate(), self.lang) {
            self.emit(msg);
        } else {
            self.emit(match self.lang {
                Lang::Tr => "hazır plan yok — /add --cmd … sonra /propose, veya /module --chat",
                Lang::En => "no plan ready — /add --cmd … then /propose, or /module --chat",
            });
        }
        let brain = self.brain_gate();
        if !brain.is_enabled() {
            return;
        }
        if let Some(mem) = agent.memory() {
            let near = brain.rank_near(mem, task, 3);
            if let Some(hint) = brain.miss_hint(self.lang, task, &near) {
                self.emit(hint);
            }
            if let Some(offer) = brain.candidate_from_episodes(mem) {
                if let Some(prompt) = brain.teach_prompt(self.lang, &offer) {
                    self.emit(prompt);
                    self.teach_offer = Some(offer);
                }
            }
        } else if let Some(hint) = brain.miss_hint(self.lang, task, &[]) {
            self.emit(hint);
        }
    }
}

fn module_toggle_msg(lang: Lang, id: &str, on: bool) -> String {
    let state = if on { "on" } else { "off" };
    match lang {
        Lang::Tr => format!("modül {id}={state}"),
        Lang::En => format!("module {id}={state}"),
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

fn format_plan_header(plan: &Plan) -> String {
    format!(
        "origin={} tokens={} intent={:?}",
        match plan.origin() {
            Origin::Manual => "manual",
            Origin::Crystal(_) => "crystal",
            Origin::Model => "model",
        },
        plan.tokens(),
        plan.intent()
    )
}

fn format_step(i: usize, step: &Step) -> String {
    let access = match step.access() {
        Access::ReadOnly => "(ro)".to_owned(),
        Access::Unconfined => "(unconfined)".to_owned(),
        Access::Writes(paths) => {
            let joined = paths
                .iter()
                .map(|p| p.display().to_string())
                .collect::<Vec<_>>()
                .join(",");
            format!("(rw:{joined})")
        }
    };
    format!("  [{i}] {access} {}", step.command())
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
        vec!["(empty draft)".into()]
    } else {
        let mut lines = vec!["draft origin=manual".into()];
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
