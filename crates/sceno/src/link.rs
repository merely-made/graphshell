use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LinkStratum {
    Resource,
    Surface,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LinkKey {
    pub stratum: LinkStratum,
    pub first: String,
    pub second: String,
}

impl LinkKey {
    pub fn new(stratum: LinkStratum, a: impl Into<String>, b: impl Into<String>) -> Self {
        let (a, b) = (a.into(), b.into());
        let (first, second) = if a <= b { (a, b) } else { (b, a) };
        Self {
            stratum,
            first,
            second,
        }
    }

    pub fn stable_id(&self) -> String {
        let stratum = match self.stratum {
            LinkStratum::Resource => "resource",
            LinkStratum::Surface => "surface",
        };
        format!(
            "link:v1:{stratum}:{}:{}{}:{}",
            self.first.len(),
            self.first,
            self.second.len(),
            self.second
        )
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LinkMarks {
    pub forward: bool,
    pub reverse: bool,
    pub opposed: bool,
}

impl LinkMarks {
    pub fn reversed(self) -> Self {
        Self {
            forward: self.reverse,
            reverse: self.forward,
            opposed: self.opposed,
        }
    }

    pub fn merge(&mut self, other: Self) {
        self.forward |= other.forward;
        self.reverse |= other.reverse;
        self.opposed |= other.opposed;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn canonical_view_tokens_separate_strata_and_ambiguous_delimiters() {
        let key = LinkKey::new(LinkStratum::Surface, "b:é", "a");
        assert_eq!(key, LinkKey::new(LinkStratum::Surface, "a", "b:é"));
        assert_eq!(key.stable_id(), "link:v1:surface:1:a4:b:é");
        assert_ne!(
            key.stable_id(),
            LinkKey::new(LinkStratum::Resource, "a", "b:é").stable_id()
        );
        assert_ne!(
            LinkKey::new(LinkStratum::Surface, "a", "bc").stable_id(),
            LinkKey::new(LinkStratum::Surface, "ab", "c").stable_id()
        );
    }
}
