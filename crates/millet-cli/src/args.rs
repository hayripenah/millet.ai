use std::path::PathBuf;

pub enum Command {
    Repl(ReplArgs),
    InitSlm(InitSlmArgs),
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum UiMode {
    Auto,
    Tui,
    Repl,
}

pub struct ReplArgs {
    pub db: PathBuf,
    pub tok: Option<PathBuf>,
    pub weights: Option<PathBuf>,
    pub allow: Vec<String>,
    pub ui: UiMode,
    pub help: bool,
    pub version: bool,
}

pub struct InitSlmArgs {
    pub out_dir: PathBuf,
    pub vocab: usize,
    pub d_model: usize,
    pub n_layer: usize,
}

impl Command {
    pub fn parse(args: impl IntoIterator<Item = String>) -> Result<Self, String> {
        let mut iter = args.into_iter().peekable();
        match iter.peek().map(String::as_str) {
            Some("init-slm") => {
                iter.next();
                Ok(Self::InitSlm(InitSlmArgs::parse(iter)?))
            }
            _ => Ok(Self::Repl(ReplArgs::parse(iter)?)),
        }
    }
}

impl ReplArgs {
    fn parse(mut iter: impl Iterator<Item = String>) -> Result<Self, String> {
        let mut db = PathBuf::from("millet.db");
        let mut tok = None;
        let mut weights = None;
        let mut allow = Vec::new();
        let mut ui = UiMode::Auto;
        let mut help = false;
        let mut version = false;
        while let Some(arg) = iter.next() {
            match arg.as_str() {
                "-h" | "--help" | "help" => help = true,
                "-V" | "--version" | "version" => version = true,
                "--db" => {
                    db = PathBuf::from(iter.next().ok_or("missing path after --db")?);
                }
                "--tok" => {
                    tok = Some(PathBuf::from(iter.next().ok_or("missing path after --tok")?));
                }
                "--weights" => {
                    weights = Some(PathBuf::from(
                        iter.next().ok_or("missing path after --weights")?,
                    ));
                }
                "--allow" => {
                    allow.push(iter.next().ok_or("missing domain after --allow")?);
                }
                "--tui" => ui = UiMode::Tui,
                "--repl" => ui = UiMode::Repl,
                other if other.starts_with('-') => return Err(format!("unknown flag: {other}")),
                other => return Err(format!("unexpected argument: {other}")),
            }
        }
        if tok.is_some() != weights.is_some() {
            return Err("--tok and --weights must be set together".into());
        }
        Ok(Self {
            db,
            tok,
            weights,
            allow,
            ui,
            help,
            version,
        })
    }
}

impl InitSlmArgs {
    fn parse(mut iter: impl Iterator<Item = String>) -> Result<Self, String> {
        let mut out_dir = PathBuf::from(".");
        let mut vocab = 4096usize;
        let mut d_model = 64usize;
        let mut n_layer = 1usize;
        while let Some(arg) = iter.next() {
            match arg.as_str() {
                "--out" => {
                    out_dir = PathBuf::from(iter.next().ok_or("missing path after --out")?);
                }
                "--vocab" => {
                    vocab = iter
                        .next()
                        .ok_or("missing value after --vocab")?
                        .parse()
                        .map_err(|_| "invalid --vocab".to_owned())?;
                }
                "--d-model" => {
                    d_model = iter
                        .next()
                        .ok_or("missing value after --d-model")?
                        .parse()
                        .map_err(|_| "invalid --d-model".to_owned())?;
                }
                "--n-layer" => {
                    n_layer = iter
                        .next()
                        .ok_or("missing value after --n-layer")?
                        .parse()
                        .map_err(|_| "invalid --n-layer".to_owned())?;
                }
                other if other.starts_with('-') => return Err(format!("unknown flag: {other}")),
                other => return Err(format!("unexpected argument: {other}")),
            }
        }
        Ok(Self {
            out_dir,
            vocab,
            d_model,
            n_layer,
        })
    }
}
