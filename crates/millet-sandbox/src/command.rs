#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CommandError {
    Empty,
    ShellSyntax,
    NotReadOnly,
    Argument,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommandSpec {
    program: String,
    args: Vec<String>,
}

impl CommandSpec {
    pub fn new<I, S>(program: impl Into<String>, args: I) -> Result<Self, CommandError>
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        let program = program.into();
        let args: Vec<String> = args.into_iter().map(Into::into).collect();
        if program.is_empty() {
            return Err(CommandError::Empty);
        }
        if program.contains('\0') || args.iter().any(|arg| arg.contains('\0')) {
            return Err(CommandError::Argument);
        }
        Ok(Self { program, args })
    }

    // No shell is ever involved: words become argv entries, shell operators are rejected.
    pub fn parse(line: &str) -> Result<Self, CommandError> {
        let mut words = Vec::new();
        let mut word = String::new();
        let mut open = false;
        let mut quote = None;
        for c in line.chars() {
            match quote {
                Some(q) if c == q => quote = None,
                Some(_) => word.push(c),
                None => match c {
                    '"' | '\'' => {
                        quote = Some(c);
                        open = true;
                    }
                    '|' | '&' | ';' | '<' | '>' | '$' | '`' | '(' | ')' => {
                        return Err(CommandError::ShellSyntax)
                    }
                    c if c.is_whitespace() => {
                        if open {
                            words.push(std::mem::take(&mut word));
                            open = false;
                        }
                    }
                    c => {
                        word.push(c);
                        open = true;
                    }
                },
            }
        }
        if quote.is_some() {
            return Err(CommandError::ShellSyntax);
        }
        if open {
            words.push(word);
        }
        let mut words = words.into_iter();
        let program = words.next().ok_or(CommandError::Empty)?;
        Self::new(program, words)
    }

    pub fn program(&self) -> &str {
        &self.program
    }

    pub fn args(&self) -> &[String] {
        &self.args
    }
}

#[derive(Clone, Copy)]
enum Args {
    Any,
    NoArgs,
    FormatOnly,
    CargoObserve,
}

const READ_ONLY: &[(&str, Args)] = &[
    ("cargo", Args::CargoObserve),
    ("cat", Args::Any),
    ("date", Args::FormatOnly),
    ("df", Args::Any),
    ("du", Args::Any),
    ("free", Args::Any),
    ("head", Args::Any),
    ("hostname", Args::NoArgs),
    ("id", Args::Any),
    ("ls", Args::Any),
    ("lscpu", Args::Any),
    ("ps", Args::Any),
    ("pwd", Args::Any),
    ("stat", Args::Any),
    ("systeminfo", Args::Any),
    ("tail", Args::Any),
    ("tasklist", Args::Any),
    ("uname", Args::Any),
    ("uptime", Args::Any),
    ("wc", Args::Any),
    ("where", Args::Any),
    ("whoami", Args::Any),
];

const CARGO_OBSERVE: &[&str] = &["check", "test", "build", "clippy", "metadata", "tree"];

// Invariant: only `new` builds this, so program and args always satisfy the read-only allowlist.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReadOnlyCommand(CommandSpec);

impl ReadOnlyCommand {
    pub fn new(spec: CommandSpec) -> Result<Self, CommandError> {
        let name = canonical(&spec.program);
        let rule = READ_ONLY
            .iter()
            .find(|(allowed, _)| *allowed == name)
            .map(|(_, rule)| *rule)
            .ok_or(CommandError::NotReadOnly)?;
        let ok = match rule {
            Args::Any => true,
            Args::NoArgs => spec.args.is_empty(),
            Args::FormatOnly => spec.args.iter().all(|arg| arg.starts_with('+') || arg == "-u"),
            Args::CargoObserve => spec
                .args
                .first()
                .map(|sub| CARGO_OBSERVE.iter().any(|a| *a == sub.as_str()))
                .unwrap_or(false),
        };
        if !ok {
            return Err(CommandError::Argument);
        }
        Ok(Self(spec))
    }

    pub fn parse(line: &str) -> Result<Self, CommandError> {
        Self::new(CommandSpec::parse(line)?)
    }

    pub fn spec(&self) -> &CommandSpec {
        &self.0
    }
}

fn canonical(program: &str) -> String {
    if cfg!(windows) {
        let lower = program.to_ascii_lowercase();
        match lower.strip_suffix(".exe") {
            Some(stem) => stem.to_owned(),
            None => lower,
        }
    } else {
        program.to_owned()
    }
}
