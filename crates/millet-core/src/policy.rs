#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Domain(String);

impl Domain {
    pub fn new(host: &str) -> Option<Self> {
        let host = host.trim().to_ascii_lowercase();
        let valid = !host.is_empty()
            && host.len() <= 253
            && !host.starts_with('.')
            && !host.ends_with('.')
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

    // Exact match or a proper subdomain (a.b.com under b.com; not evilb.com).
    pub fn covers(&self, host: &Domain) -> bool {
        host.0 == self.0
            || host
                .0
                .strip_suffix(&self.0)
                .is_some_and(|prefix| prefix.ends_with('.'))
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
            Self::ExplicitAllow(domains) => domains.iter().any(|allowed| allowed.covers(domain)),
        }
    }

    pub fn allow(&mut self, domain: Domain) {
        match self {
            Self::Disabled => *self = Self::ExplicitAllow(vec![domain]),
            Self::ExplicitAllow(domains) => {
                if !domains.iter().any(|d| d == &domain) {
                    domains.push(domain);
                }
            }
        }
    }

    pub fn disable(&mut self) {
        *self = Self::Disabled;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn subdomain_of_allowlisted_host_is_permitted() {
        let policy = NetworkPolicy::ExplicitAllow(vec![Domain::new("docs.rs").unwrap()]);
        assert!(policy.allows(&Domain::new("docs.rs").unwrap()));
        assert!(policy.allows(&Domain::new("static.docs.rs").unwrap()));
        assert!(!policy.allows(&Domain::new("notdocs.rs").unwrap()));
        assert!(!policy.allows(&Domain::new("example.com").unwrap()));
    }

    #[test]
    fn leading_dot_host_is_rejected() {
        assert!(Domain::new(".docs.rs").is_none());
        assert!(Domain::new("docs.rs.").is_none());
    }

    #[test]
    fn runtime_allow_enables_and_dedups() {
        let mut policy = NetworkPolicy::Disabled;
        policy.allow(Domain::new("docs.rs").unwrap());
        assert!(policy.allows(&Domain::new("static.docs.rs").unwrap()));
        policy.allow(Domain::new("docs.rs").unwrap());
        match &policy {
            NetworkPolicy::ExplicitAllow(domains) => assert_eq!(domains.len(), 1),
            NetworkPolicy::Disabled => panic!("expected allow"),
        }
        policy.disable();
        assert!(!policy.allows(&Domain::new("docs.rs").unwrap()));
    }
}
