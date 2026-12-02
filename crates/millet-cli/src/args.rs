use std::path::PathBuf;

pub enum Action {
    Repl(ReplArgs),
    Help,
    Version,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReplArgs {
    pub skills: PathBuf,
}

impl Default for ReplArgs {
    fn default() -> Self {
        Self {
            skills: PathBuf::from("skills"),
        }
    }
}

pub fn parse(args: impl IntoIterator<Item = String>) -> Result<Action, String> {
    let mut args = args.into_iter();
    let mut repl = ReplArgs::default();
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "-h" | "--help" | "help" => return Ok(Action::Help),
            "-V" | "--version" | "version" => return Ok(Action::Version),
            "--skills" => {
                let path = args.next().ok_or("missing path after --skills")?;
                repl.skills = PathBuf::from(path);
            }
            other if other.starts_with("--skills=") => {
                let path = other.trim_start_matches("--skills=");
                if path.is_empty() {
                    return Err("missing path after --skills".into());
                }
                repl.skills = PathBuf::from(path);
            }
            other if other.starts_with('-') => return Err(format!("unknown flag: {other}")),
            other => return Err(format!("unexpected argument: {other}")),
        }
    }
    Ok(Action::Repl(repl))
}
