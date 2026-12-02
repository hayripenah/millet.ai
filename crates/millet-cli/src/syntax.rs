#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Command {
    Skills,
    Skill(String),
    Observe(String),
    Plan,
    Approve { yes_unconfined: bool },
    Step,
    Run,
    Rollback,
    Done,
    Status,
    Clear,
    Quit,
    Help,
    Empty,
    Unknown(String),
    FreeText(String),
}

pub fn parse(input: &str) -> Command {
    let input = input.trim();
    if input.is_empty() {
        return Command::Empty;
    }
    if !input.starts_with('/') {
        return Command::FreeText(input.to_owned());
    }

    let mut parts = input.split_whitespace();
    let name = parts.next().unwrap_or_default();
    let rest = parts.collect::<Vec<_>>().join(" ");

    match name.to_ascii_lowercase().as_str() {
        "/skills" if rest.is_empty() => Command::Skills,
        "/skill" => {
            let skill = rest.trim_start_matches('-').trim();
            if skill.is_empty() {
                Command::Unknown(input.to_owned())
            } else {
                Command::Skill(skill.to_owned())
            }
        }
        "/observe" if rest.is_empty() => Command::Empty,
        "/observe" => {
            let command = if let Some(command) = rest.strip_prefix("--cmd") {
                command.trim_start_matches('=').trim()
            } else {
                rest.as_str()
            };
            if command.is_empty() {
                Command::Empty
            } else {
                Command::Observe(command.to_owned())
            }
        }
        "/plan" if rest.is_empty() => Command::Plan,
        "/approve" => match rest.as_str() {
            "" => Command::Approve {
                yes_unconfined: false,
            },
            "--yes-unconfined" | "--unconfined" => Command::Approve {
                yes_unconfined: true,
            },
            _ => Command::Unknown(input.to_owned()),
        },
        "/step" if rest.is_empty() => Command::Step,
        "/run" if rest.is_empty() => Command::Run,
        "/rollback" if rest.is_empty() => Command::Rollback,
        "/done" if rest.is_empty() => Command::Done,
        "/status" if rest.is_empty() => Command::Status,
        "/clear" if rest.is_empty() => Command::Clear,
        "/quit" | "/exit" if rest.is_empty() => Command::Quit,
        "/help" if rest.is_empty() => Command::Help,
        _ => Command::Unknown(input.to_owned()),
    }
}
