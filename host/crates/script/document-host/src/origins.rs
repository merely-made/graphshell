#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OriginRefusal {
    pub origin: String,
    pub why: &'static str,
}

impl OriginRefusal {
    pub fn words(&self) -> String {
        format!("origin '{}' refused: {}", self.origin, self.why)
    }
}

impl std::fmt::Display for OriginRefusal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.words())
    }
}

impl std::error::Error for OriginRefusal {}

pub fn validate_origin(origin: &str) -> Result<(), OriginRefusal> {
    let refuse = |why| {
        Err(OriginRefusal {
            origin: origin.to_string(),
            why,
        })
    };
    let pattern = origin.to_ascii_lowercase();
    if pattern.is_empty() {
        return refuse("empty");
    }
    if pattern.contains(|c: char| c.is_whitespace() || matches!(c, '/' | ':' | '@' | '?' | '#')) {
        return refuse("a host or `*.domain`, with no scheme, port, path or credentials");
    }
    let Some(suffix) = pattern.strip_prefix("*.") else {
        return if pattern.contains('*') {
            refuse("a wildcard is only allowed as the leading `*.` label")
        } else {
            Ok(())
        };
    };
    if suffix.contains('*') {
        return refuse("a wildcard is only allowed as the leading `*.` label");
    }
    if suffix.split('.').any(str::is_empty) {
        return refuse("empty label");
    }
    if !suffix.contains('.') {
        return refuse("a wildcard on a single label spans every domain under it");
    }
    match psl::domain(suffix.as_bytes()) {
        Some(_) => Ok(()),
        None => refuse("a wildcard on a public suffix spans many owners"),
    }
}

#[cfg(test)]
mod tests {
    use super::validate_origin;

    #[test]
    fn a_registrable_domain_admits() {
        for ok in [
            "*.example.com",
            "*.weather.test",
            "*.api.example.co.uk",
            "*.example.co.uk",
            "example.com",
            "localhost",
            "127.0.0.1",
        ] {
            assert!(validate_origin(ok).is_ok(), "{ok}");
        }
    }

    #[test]
    fn a_broad_wildcard_is_refused() {
        for bad in [
            "*", "*.", "*.com", "*.co.uk", "*.uk", "*.github.io", "*.test", "*.*.com",
            "*example.com", "foo.*.com", "*.example.*", "", "*..com", "*.example.com/path",
            "https://example.com", "user@example.com", "example.com:80",
        ] {
            assert!(validate_origin(bad).is_err(), "{bad}");
        }
    }
}
