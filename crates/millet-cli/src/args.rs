use std::path::PathBuf;

pub struct Args {
    pub db: PathBuf,
    pub help: bool,
    pub version: bool,
}

impl Args {
    pub fn parse(args: impl IntoIterator<Item = String>) -> Result<Self, String> {
        let mut db = PathBuf::from("millet.db");
        let mut help = false;
        let mut version = false;
        let mut iter = args.into_iter();
        while let Some(arg) = iter.next() {
            match arg.as_str() {
                "-h" | "--help" | "help" => help = true,
                "-V" | "--version" | "version" => version = true,
                "--db" => {
                    let path = iter.next().ok_or("missing path after --db")?;
                    db = PathBuf::from(path);
                }
                other if other.starts_with('-') => {
                    return Err(format!("unknown flag: {other}"));
                }
                other => return Err(format!("unexpected argument: {other}")),
            }
        }
        Ok(Self { db, help, version })
    }
}
