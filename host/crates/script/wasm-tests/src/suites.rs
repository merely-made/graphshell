use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use wasi_host::Hash;

use crate::Result;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Script,
    Program,
}

pub struct Suite {
    pub name: &'static str,
    pub kind: Kind,
    pub repository: &'static str,
    pub branch: &'static str,
    pub checkout: &'static str,
    roots: &'static [Root],
    recorded: &'static str,
}

struct Root {
    path: &'static str,
    prefix: &'static str,
}

const WASI: &str = "https://github.com/WebAssembly/wasi-testsuite";
const WASI_BUILT: &str = "prod/testsuite-base";

pub const SUITES: &[Suite] = &[
    Suite {
        name: "core",
        kind: Kind::Script,
        repository: "https://github.com/WebAssembly/spec",
        branch: "main",
        checkout: "spec",
        roots: &[Root {
            path: "test/core",
            prefix: "",
        }],
        recorded: include_str!("../suites/core.sha256"),
    },
    Suite {
        name: "component",
        kind: Kind::Script,
        repository: "https://github.com/WebAssembly/component-model",
        branch: "main",
        checkout: "component-model",
        roots: &[Root {
            path: "test",
            prefix: "",
        }],
        recorded: include_str!("../suites/component.sha256"),
    },
    Suite {
        name: "wasi-0.3",
        kind: Kind::Program,
        repository: WASI,
        branch: WASI_BUILT,
        checkout: "wasi-testsuite",
        roots: &[Root {
            path: "tests/rust/testsuite/wasm32-wasip3",
            prefix: "",
        }],
        recorded: include_str!("../suites/wasi-0.3.sha256"),
    },
    Suite {
        name: "wasi-preview1",
        kind: Kind::Program,
        repository: WASI,
        branch: WASI_BUILT,
        checkout: "wasi-testsuite",
        roots: &[
            Root {
                path: "tests/assemblyscript/testsuite/wasm32-wasip1",
                prefix: "assemblyscript/",
            },
            Root {
                path: "tests/c/testsuite/wasm32-wasip1",
                prefix: "c/",
            },
            Root {
                path: "tests/rust/testsuite/wasm32-wasip1",
                prefix: "rust/",
            },
        ],
        recorded: include_str!("../suites/wasi-preview1.sha256"),
    },
];

pub fn named(name: &str) -> Result<&'static Suite> {
    SUITES
        .iter()
        .find(|suite| suite.name == name)
        .ok_or_else(|| {
            let names: Vec<_> = SUITES.iter().map(|suite| suite.name).collect();
            format!("no suite named {name:?}; there are {}", names.join(", ")).into()
        })
}

pub struct Case {
    pub name: String,
    pub path: String,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Difference {
    Missing,
    Changed,
    New,
}

#[derive(Default)]
pub struct Inventory {
    pub revision: String,
    files: BTreeMap<String, String>,
}

impl Suite {
    pub fn recorded(&self, inventories: Option<&Path>) -> Result<Inventory> {
        match inventories {
            Some(dir) => {
                let path = dir.join(format!("{}.sha256", self.name));
                let text = fs::read_to_string(&path)
                    .map_err(|error| format!("cannot read {}: {error}", path.display()))?;
                Inventory::parse(&text)
            },
            None => Inventory::parse(self.recorded),
        }
        .map_err(|error| format!("the {} inventory is damaged: {error}", self.name).into())
    }

    pub fn found(&self, checkouts: &Path) -> Result<Inventory> {
        let checkout = checkouts.join(self.checkout);
        let mut files = BTreeMap::new();
        for root in self.roots {
            let mut pending = vec![PathBuf::from(root.path)];
            while let Some(dir) = pending.pop() {
                let Ok(entries) = fs::read_dir(checkout.join(&dir)) else {
                    continue;
                };
                for entry in entries {
                    let entry = entry?;
                    let path = dir.join(entry.file_name());
                    if entry.file_type()?.is_dir() {
                        pending.push(path);
                    } else if let Some(name) = portable(&path).filter(|name| self.keeps(name)) {
                        let bytes = fs::read(entry.path())?;
                        files.insert(name, Hash::sha256(&bytes).to_hex());
                    }
                }
            }
        }
        Ok(Inventory {
            revision: String::new(),
            files,
        })
    }

    fn keeps(&self, path: &str) -> bool {
        self.kind == Kind::Program || self.case_name(path).is_some()
    }

    pub fn case_file(&self, checkouts: &Path, case: &Case) -> PathBuf {
        checkouts.join(self.checkout).join(&case.path)
    }

    fn case_name(&self, path: &str) -> Option<String> {
        let suffix = match self.kind {
            Kind::Script => ".wast",
            Kind::Program => ".wasm",
        };
        self.roots.iter().find_map(|root| {
            let inside = path.strip_prefix(root.path)?.strip_prefix('/')?;
            let name = inside.strip_suffix(suffix)?;
            (self.kind == Kind::Script || !name.contains('/'))
                .then(|| format!("{}{name}", root.prefix))
        })
    }

    pub fn needs_file(&self, case: &Case, path: &str) -> bool {
        if path == case.path {
            return true;
        }
        let Some((home, file)) = case.path.rsplit_once('/') else {
            return false;
        };
        let Some(inside) = path
            .strip_prefix(home)
            .and_then(|path| path.strip_prefix('/'))
        else {
            return false;
        };
        self.kind == Kind::Program
            && (inside.contains('/') || inside.strip_suffix(".json") == file.strip_suffix(".wasm"))
    }
}

fn portable(path: &Path) -> Option<String> {
    let parts: Option<Vec<_>> = path.iter().map(|part| part.to_str()).collect();
    parts.map(|parts| parts.join("/"))
}

impl Inventory {
    fn parse(text: &str) -> Result<Self> {
        let mut revision = None;
        let mut files = BTreeMap::new();
        for (number, line) in text.lines().enumerate() {
            if let Some(note) = line.strip_prefix('#') {
                if let Some(value) = note.trim().strip_prefix("revision ") {
                    revision = Some(value.to_owned());
                }
                continue;
            }
            let (hash, path) = line
                .split_once("  ")
                .filter(|(hash, _)| hash.len() == 64 && hash.bytes().all(|b| b.is_ascii_hexdigit()))
                .ok_or_else(|| format!("line {} is not `<sha256>  <path>`", number + 1))?;
            if files.insert(path.to_owned(), hash.to_owned()).is_some() {
                return Err(format!("line {} repeats {path}", number + 1).into());
            }
        }
        Ok(Self {
            revision: revision.ok_or("it names no revision")?,
            files,
        })
    }

    pub fn text(&self, suite: &Suite) -> String {
        let mut text = format!(
            "# repository {}\n# branch {}\n# revision {}\n",
            suite.repository, suite.branch, self.revision
        );
        for (path, hash) in &self.files {
            text.push_str(hash);
            text.push_str("  ");
            text.push_str(path);
            text.push('\n');
        }
        text
    }

    pub fn len(&self) -> usize {
        self.files.len()
    }

    pub fn cases(&self, suite: &Suite) -> Vec<Case> {
        self.files
            .keys()
            .filter_map(|path| {
                Some(Case {
                    name: suite.case_name(path)?,
                    path: path.clone(),
                })
            })
            .collect()
    }

    pub fn differences(&self, found: &Self) -> BTreeMap<String, Difference> {
        let paths: BTreeSet<_> = self.files.keys().chain(found.files.keys()).collect();
        paths
            .into_iter()
            .filter_map(|path| {
                let difference = match (self.files.get(path), found.files.get(path)) {
                    (Some(_), None) => Difference::Missing,
                    (None, Some(_)) => Difference::New,
                    (recorded, found) if recorded != found => Difference::Changed,
                    _ => return None,
                };
                Some((path.clone(), difference))
            })
            .collect()
    }
}

fn git(dir: &Path, args: &[&str]) -> Result<String> {
    let output = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(args)
        .output()
        .map_err(|error| format!("cannot run git: {error}"))?;
    if !output.status.success() {
        return Err(format!(
            "git {} failed in {}: {}",
            args.join(" "),
            dir.display(),
            String::from_utf8_lossy(&output.stderr).trim()
        )
        .into());
    }
    Ok(String::from_utf8_lossy(&output.stdout).trim().to_owned())
}

pub fn fetch(suite: &Suite, checkouts: &Path, revision: &str) -> Result<()> {
    let dir = checkouts.join(suite.checkout);
    fs::create_dir_all(&dir)?;
    if !dir.join(".git").exists() {
        git(&dir, &["init", "--quiet"])?;
    }
    let plain = "core.autocrlf=false";
    git(
        &dir,
        &[
            "fetch",
            "--quiet",
            "--depth",
            "1",
            suite.repository,
            revision,
        ],
    )?;
    git(
        &dir,
        &["-c", plain, "checkout", "--quiet", "--detach", "FETCH_HEAD"],
    )?;
    Ok(())
}

pub fn head(suite: &Suite, checkouts: &Path) -> Result<String> {
    git(&checkouts.join(suite.checkout), &["rev-parse", "HEAD"])
}
