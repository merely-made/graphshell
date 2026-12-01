// Copyright 2026 Mark Alan Boykin
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// SPDX-License-Identifier: MPL-2.0

//! What a resident binary says it is (long-runs L5): the version an update
//! route compares, the commit it was built from, and whether that tree had
//! uncommitted changes. The build records them as `DJINN_BUILD_VERSION`,
//! `DJINN_BUILD_COMMIT` and `DJINN_BUILD_DIRTY`; a build that recorded none
//! reports its package version and no commit.

use serde::{Deserialize, Serialize};

/// The names the build records under, read by the `djinn` binary.
pub const VERSION_ENV: &str = "DJINN_BUILD_VERSION";
pub const COMMIT_ENV: &str = "DJINN_BUILD_COMMIT";
pub const DIRTY_ENV: &str = "DJINN_BUILD_DIRTY";

/// The binary's own account of its build, in `--resident-status`, the
/// `started` event and `djinn --version`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BuildV1 {
    pub version: String,
    /// The full commit id, absent when the build recorded none.
    #[serde(default)]
    pub commit: Option<String>,
    /// Whether tracked files differed from `commit`; absent with it.
    #[serde(default)]
    pub dirty: Option<bool>,
}

impl BuildV1 {
    /// From what the build recorded, `None` where it recorded nothing. A
    /// recorded value that does not parse is refused rather than reported.
    pub fn recorded(
        package_version: &str,
        version: Option<&str>,
        commit: Option<&str>,
        dirty: Option<&str>,
    ) -> Result<Self, String> {
        let version = version.unwrap_or(package_version);
        if !is_semver(version) {
            return Err(format!("recorded version {version:?} is not SemVer"));
        }
        let commit = commit
            .map(|commit| {
                let hex = commit
                    .bytes()
                    .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b));
                if hex && matches!(commit.len(), 40 | 64) {
                    Ok(commit.to_owned())
                } else {
                    Err(format!(
                        "recorded commit {commit:?} is not a full commit id"
                    ))
                }
            })
            .transpose()?;
        let dirty = match dirty {
            None => None,
            Some("0") => Some(false),
            Some("1") => Some(true),
            Some(other) => return Err(format!("recorded dirty flag {other:?} is not 0 or 1")),
        };
        if commit.is_none() != dirty.is_none() {
            return Err("a build records its commit and dirty flag together".into());
        }
        Ok(Self {
            version: version.to_owned(),
            commit,
            dirty,
        })
    }
}

/// `MAJOR.MINOR.PATCH` with an optional pre-release, no build metadata.
fn is_semver(version: &str) -> bool {
    let (core, pre) = match version.split_once('-') {
        Some((core, pre)) => (core, Some(pre)),
        None => (version, None),
    };
    let numeric = |part: &str| {
        !part.is_empty()
            && part.bytes().all(|b| b.is_ascii_digit())
            && (part == "0" || !part.starts_with('0'))
    };
    let parts: Vec<_> = core.split('.').collect();
    parts.len() == 3
        && parts.iter().all(|part| numeric(part))
        && pre.is_none_or(|pre| {
            pre.split('.').all(|id| {
                !id.is_empty()
                    && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
                    && (!id.bytes().all(|b| b.is_ascii_digit()) || numeric(id))
            })
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    const COMMIT: &str = "ae7be6295f86c30911cab229b83512b9e266f637";

    #[test]
    fn an_unrecorded_build_reports_its_package_version_and_no_commit() {
        let build = BuildV1::recorded("0.0.2", None, None, None).unwrap();
        assert_eq!(
            build,
            BuildV1 {
                version: "0.0.2".into(),
                commit: None,
                dirty: None
            }
        );
    }

    #[test]
    fn a_recorded_dev_build_reports_its_version_commit_and_cleanliness() {
        let build = BuildV1::recorded(
            "0.0.2",
            Some("0.0.3-dev.20261201120000"),
            Some(COMMIT),
            Some("0"),
        )
        .unwrap();
        assert_eq!(build.version, "0.0.3-dev.20261201120000");
        assert_eq!(build.commit.as_deref(), Some(COMMIT));
        assert_eq!(build.dirty, Some(false));
    }

    #[test]
    fn a_dirty_build_says_so() {
        let build = BuildV1::recorded("0.0.2", None, Some(COMMIT), Some("1")).unwrap();
        assert_eq!(build.dirty, Some(true));
    }

    #[test]
    fn malformed_records_are_refused() {
        for (version, commit, dirty) in [
            (Some("0.0.3-dev.01"), None, None),
            (Some("0.0.3+meta"), None, None),
            (Some("v0.0.3"), None, None),
            (None, Some("ae7be629"), Some("0")),
            (None, Some(&COMMIT.to_uppercase()[..]), Some("0")),
            (None, Some(COMMIT), Some("yes")),
            (None, Some(COMMIT), None),
            (None, None, Some("0")),
        ] {
            assert!(
                BuildV1::recorded("0.0.2", version, commit, dirty).is_err(),
                "{version:?} {commit:?} {dirty:?}"
            );
        }
    }
}
