use crate::plan::{Origin, Plan, Step};
use std::fmt;
use std::fs;
use std::path::{Component, Path, PathBuf};

const MAX_STEPS: usize = 8;
const MAX_DESCRIPTION: usize = 300;
const FENCE: &str = "millet-steps";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SkillMeta {
    pub name: String,
    pub description: String,
    pub triggers: Vec<String>,
    pub path: PathBuf,
}

#[derive(Debug)]
pub struct Skill {
    pub meta: SkillMeta,
    pub steps: Vec<Step>,
}

impl Skill {
    pub fn plan(&self) -> Plan {
        Plan {
            intent: Some(self.meta.name.clone()),
            steps: self.steps.clone(),
            origin: Origin::Skill(self.meta.name.clone()),
            tokens: 0,
        }
    }
}

#[derive(Debug)]
pub enum SkillError {
    Io(std::io::Error),
    MissingFrontmatter,
    BadField(String),
    BadStep(String),
    TooManySteps,
    NotFound(String),
    Ambiguous(String),
}

impl fmt::Display for SkillError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            SkillError::Io(error) => write!(f, "skill I/O failed: {error}"),
            SkillError::MissingFrontmatter => write!(f, "missing frontmatter"),
            SkillError::BadField(reason) => write!(f, "bad field: {reason}"),
            SkillError::BadStep(reason) => write!(f, "bad step: {reason}"),
            SkillError::TooManySteps => write!(f, "too many steps"),
            SkillError::NotFound(name) => write!(f, "skill not found: {name}"),
            SkillError::Ambiguous(name) => write!(f, "ambiguous skill: {name}"),
        }
    }
}

impl std::error::Error for SkillError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            SkillError::Io(error) => Some(error),
            _ => None,
        }
    }
}

#[derive(Debug, Default)]
pub struct SkillRegistry {
    root: PathBuf,
    skills: Vec<SkillMeta>,
    issues: Vec<String>,
}

impl SkillRegistry {
    pub fn load(root: impl Into<PathBuf>) -> Self {
        let root = root.into();
        let mut registry = Self {
            root: root.clone(),
            skills: Vec::new(),
            issues: Vec::new(),
        };
        let entries = match fs::read_dir(&root) {
            Ok(entries) => entries,
            Err(error) => {
                registry.issues.push(format!("{}: {error}", root.display()));
                return registry;
            }
        };
        for entry in entries.flatten() {
            let path = entry.path().join("SKILL.md");
            if !path.is_file() {
                continue;
            }
            match read_meta(&path) {
                Ok(meta) => {
                    if registry.skills.iter().any(|known| known.name == meta.name) {
                        registry
                            .issues
                            .push(format!("{}: duplicate skill {}", path.display(), meta.name));
                    } else {
                        registry.skills.push(meta);
                    }
                }
                Err(error) => registry
                    .issues
                    .push(format!("{}: {error}", path.display())),
            }
        }
        registry.skills.sort_by(|a, b| a.name.cmp(&b.name));
        registry
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn skills(&self) -> &[SkillMeta] {
        &self.skills
    }

    pub fn issues(&self) -> &[String] {
        &self.issues
    }

    pub fn find(&self, name: &str) -> Option<&SkillMeta> {
        self.skills.iter().find(|meta| meta.name == name)
    }

    pub fn match_query(&self, query: &str) -> Vec<&SkillMeta> {
        let query: Vec<String> = tokens(query);
        if query.is_empty() {
            return Vec::new();
        }
        let mut scored: Vec<(u32, &SkillMeta)> = self
            .skills
            .iter()
            .filter_map(|meta| {
                let score = score(meta, &query);
                (score >= 4).then_some((score, meta))
            })
            .collect();
        scored.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.name.cmp(&b.1.name)));
        scored.into_iter().take(5).map(|(_, meta)| meta).collect()
    }

    pub fn load_one(&self, name: &str) -> Result<Skill, SkillError> {
        let meta = self
            .find(name)
            .cloned()
            .ok_or_else(|| SkillError::NotFound(name.to_owned()))?;
        let text = fs::read_to_string(&meta.path).map_err(SkillError::Io)?;
        let body = parse_body(&text)?;
        let steps = parse_steps(&body)?;
        Ok(Skill { meta, steps })
    }
}

fn read_meta(path: &Path) -> Result<SkillMeta, SkillError> {
    let text = fs::read_to_string(path).map_err(SkillError::Io)?;
    let (front, _) = parse_frontmatter(&text)?;
    let mut name = None;
    let mut description = None;
    let mut triggers = Vec::new();
    for line in front.lines() {
        let Some((key, value)) = line.split_once(':') else {
            continue;
        };
        let value = value.trim().trim_matches('"').trim_matches('\'').trim();
        match key.trim() {
            "name" => name = Some(value.to_owned()),
            "description" => description = Some(value.to_owned()),
            "triggers" => {
                triggers = value
                    .split(',')
                    .map(|item| item.trim().to_lowercase())
                    .filter(|item| !item.is_empty())
                    .collect();
            }
            _ => {}
        }
    }
    let name = name.unwrap_or_default();
    validate_name(&name)?;
    let description = description.unwrap_or_default();
    if description.is_empty() {
        return Err(SkillError::BadField("missing description".to_owned()));
    }
    if description.chars().count() > MAX_DESCRIPTION {
        return Err(SkillError::BadField("description too long".to_owned()));
    }
    if description.contains('<') || description.contains('>') {
        return Err(SkillError::BadField("description contains markup".to_owned()));
    }
    Ok(SkillMeta {
        name,
        description,
        triggers,
        path: path.to_owned(),
    })
}

fn validate_name(name: &str) -> Result<(), SkillError> {
    let valid = !name.is_empty()
        && name.len() <= 64
        && name
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-');
    if valid {
        Ok(())
    } else {
        Err(SkillError::BadField(format!("invalid name: {name}")))
    }
}

fn parse_frontmatter(text: &str) -> Result<(String, String), SkillError> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let mut lines = text.lines();
    if lines.next().map(str::trim) != Some("---") {
        return Err(SkillError::MissingFrontmatter);
    }
    let mut front = String::new();
    let mut body = String::new();
    let mut closed = false;
    for line in lines {
        if !closed {
            if line.trim() == "---" {
                closed = true;
            } else {
                front.push_str(line);
                front.push('\n');
            }
        } else {
            body.push_str(line);
            body.push('\n');
        }
    }
    if !closed {
        return Err(SkillError::MissingFrontmatter);
    }
    Ok((front, body))
}

fn parse_body(text: &str) -> Result<String, SkillError> {
    Ok(parse_frontmatter(text)?.1)
}

fn parse_steps(body: &str) -> Result<Vec<Step>, SkillError> {
    let mut steps = Vec::new();
    let mut in_block = false;
    let mut found = false;
    for line in body.lines() {
        let line = line.trim();
        if !in_block {
            if line == format!("```{FENCE}") || line.starts_with(&format!("```{FENCE} ")) {
                in_block = true;
                found = true;
            }
            continue;
        }
        if line == "```" {
            break;
        }
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if steps.len() == MAX_STEPS {
            return Err(SkillError::TooManySteps);
        }
        steps.push(parse_step(line)?);
    }
    if !found {
        return Err(SkillError::BadStep(format!("missing {FENCE} block")));
    }
    Ok(steps)
}

fn parse_step(line: &str) -> Result<Step, SkillError> {
    let (kind, rest) = line
        .split_once(char::is_whitespace)
        .map(|(kind, rest)| (kind, rest.trim()))
        .ok_or_else(|| SkillError::BadStep(format!("malformed step: {line}")))?;
    let rest = rest.trim();
    if rest.is_empty() {
        return Err(SkillError::BadStep(format!("empty step: {line}")));
    }
    match kind {
        "ro" => Ok(Step::new(rest)),
        "unc" => Ok(Step::new(rest).unconfined()),
        "w" => {
            let (path, command) = rest
                .split_once(char::is_whitespace)
                .map(|(path, command)| (path.trim(), command.trim()))
                .ok_or_else(|| SkillError::BadStep(format!("missing write command: {line}")))?;
            validate_path(path)?;
            if command.is_empty() {
                return Err(SkillError::BadStep(format!("empty write command: {line}")));
            }
            Ok(Step::new(command).writes(path))
        }
        other => Err(SkillError::BadStep(format!("unknown step kind: {other}"))),
    }
}

fn validate_path(path: &str) -> Result<(), SkillError> {
    let parsed = Path::new(path);
    if parsed.is_absolute() {
        return Err(SkillError::BadStep(format!("absolute path: {path}")));
    }
    if parsed
        .components()
        .any(|part| matches!(part, Component::ParentDir | Component::RootDir | Component::Prefix(_)))
    {
        return Err(SkillError::BadStep(format!("unsafe path: {path}")));
    }
    Ok(())
}

fn tokens(text: &str) -> Vec<String> {
    text.split(|c: char| !c.is_alphanumeric())
        .filter(|token| !token.is_empty())
        .map(str::to_lowercase)
        .collect()
}

fn score(meta: &SkillMeta, query: &[String]) -> u32 {
    let name = tokens(&meta.name);
    let description = meta.description.to_lowercase();
    let mut total = 0;
    for token in query {
        if name.iter().any(|part| part == token) {
            total += 8;
        }
        if meta.triggers.iter().any(|trigger| trigger == token) {
            total += 4;
        }
        if description.contains(token.as_str()) {
            total += 1;
        }
    }
    total
}
