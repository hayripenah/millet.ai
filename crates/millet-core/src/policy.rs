#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Domain(String);

impl Domain {
    pub fn new(host: &str) -> Option<Self> {
        let host = host.trim().to_ascii_lowercase();
        let valid = !host.is_empty()
            && host.len() <= 253
            && host.split('.').all(|label| {
                !label.is_empty()
                    && label.len() <= 63
                    && !label.starts_with('-')
                    && !label.ends_with('-')
                    && label.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
            });
        valid.then_some(Self(host))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum NetworkPolicy {
    #[default]
    Disabled,
    ExplicitAllow(Vec<Domain>),
}

impl NetworkPolicy {
    pub fn allows(&self, domain: &Domain) -> bool {
        match self {
            Self::Disabled => false,
            Self::ExplicitAllow(domains) => domains.contains(domain),
        }
    }
}
