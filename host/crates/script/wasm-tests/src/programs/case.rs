use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use serde::Deserialize;
use serde_json::Value;

use crate::Result;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Case {
    #[serde(default)]
    pub operations: Vec<Operation>,
    #[serde(default)]
    pub proposals: Vec<Proposal>,
    #[serde(default)]
    pub world: World,
    #[serde(default)]
    pub servers: Vec<Server>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Proposal {
    Http,
    Sockets,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
pub enum World {
    #[default]
    #[serde(rename = "wasi:cli/command")]
    Command,
    #[serde(rename = "wasi:http/service")]
    Service,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Stream {
    #[default]
    Stdout,
    Stderr,
}

#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "lowercase", deny_unknown_fields)]
pub enum Operation {
    Run(Run),
    Wait {
        #[serde(default)]
        exit_code: i32,
    },
    Read {
        #[serde(default)]
        id: Stream,
        #[serde(default)]
        payload: String,
    },
    Write {
        id: String,
        #[serde(default)]
        payload: String,
    },
    Connect {
        #[serde(default = "server")]
        id: String,
        #[serde(default = "tcp")]
        protocol_type: String,
    },
    Send {
        id: String,
        #[serde(default)]
        payload: String,
    },
    Recv {
        id: String,
        #[serde(default)]
        payload: String,
    },
    Request(Request),
    Kill {
        #[serde(default)]
        #[expect(dead_code, reason = "the embedded host has one way to stop a run")]
        signal: Option<String>,
    },
}

#[derive(Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Run {
    #[serde(default)]
    pub args: Vec<String>,
    #[serde(default)]
    pub env: BTreeMap<String, String>,
    #[serde(default)]
    pub root: Option<String>,
}

#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Request {
    #[serde(default = "get")]
    pub method: String,
    #[serde(default = "slash")]
    pub path: String,
    #[serde(default)]
    pub headers: BTreeMap<String, String>,
    #[serde(default)]
    pub body: String,
    #[serde(default)]
    pub response: Response,
}

#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Response {
    #[serde(default = "ok")]
    pub status: u16,
    #[serde(default)]
    pub headers: BTreeMap<String, String>,
    #[serde(default)]
    pub body: String,
    #[serde(default)]
    pub chunks: Option<Vec<String>>,
    #[serde(default)]
    pub trailers: BTreeMap<String, String>,
}

impl Default for Response {
    fn default() -> Self {
        Self {
            status: ok(),
            headers: BTreeMap::new(),
            body: String::new(),
            chunks: None,
            trailers: BTreeMap::new(),
        }
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Server {
    pub name: String,
    #[serde(default)]
    pub kind: ServerKind,
    #[serde(default)]
    pub endpoints: Vec<Endpoint>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ServerKind {
    #[default]
    Listening,
    Closed,
}

#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Endpoint {
    #[serde(default = "get")]
    pub method: String,
    #[serde(default = "slash")]
    pub path: String,
    #[serde(default)]
    pub mode: Mode,
    #[serde(default, deserialize_with = "body_or_response")]
    pub response: Response,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Mode {
    #[default]
    Static,
    EchoBody,
    EchoHeaders,
}

fn body_or_response<'de, D: serde::Deserializer<'de>>(
    from: D,
) -> std::result::Result<Response, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Either {
        Body(String),
        Whole(Response),
    }
    Ok(match Either::deserialize(from)? {
        Either::Body(body) => Response {
            body,
            ..Response::default()
        },
        Either::Whole(response) => response,
    })
}

fn server() -> String {
    "server".into()
}

fn tcp() -> String {
    "tcp".into()
}

fn get() -> String {
    "GET".into()
}

fn slash() -> String {
    "/".into()
}

fn ok() -> u16 {
    200
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Short {
    #[serde(default)]
    args: Vec<String>,
    #[serde(default)]
    env: BTreeMap<String, String>,
    root: Option<String>,
    #[serde(default)]
    exit_code: i32,
    stdout: Option<String>,
    stderr: Option<String>,
}

impl From<Short> for Case {
    fn from(short: Short) -> Self {
        let read =
            |id, payload: Option<String>| payload.map(|payload| Operation::Read { id, payload });
        let run = Run {
            args: short.args,
            env: short.env,
            root: short.root,
        };
        let operations = [
            Some(Operation::Run(run)),
            read(Stream::Stdout, short.stdout),
            read(Stream::Stderr, short.stderr),
            Some(Operation::Wait {
                exit_code: short.exit_code,
            }),
        ];
        Self {
            operations: operations.into_iter().flatten().collect(),
            proposals: Vec::new(),
            world: World::Command,
            servers: Vec::new(),
        }
    }
}

impl Case {
    pub fn beside(program: &Path) -> Result<Self> {
        let path = program.with_extension("json");
        let described = if path.exists() {
            serde_json::from_slice(&fs::read(&path)?)?
        } else {
            Value::Object(serde_json::Map::new())
        };
        let new_form = ["operations", "proposals", "servers", "world"];
        Ok(if new_form.iter().any(|key| described.get(key).is_some()) {
            serde_json::from_value(described)?
        } else {
            serde_json::from_value::<Short>(described)?.into()
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(text: &str) -> Case {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("case.json"), text).unwrap();
        Case::beside(&dir.path().join("case.wasm")).unwrap()
    }

    #[test]
    fn the_short_form_reads_as_operations() {
        let case = read(r#"{"root": "fs", "stdout": "out", "exit_code": 3}"#);
        assert!(matches!(&case.operations[..], [
            Operation::Run(Run { root: Some(root), .. }),
            Operation::Read { id: Stream::Stdout, payload },
            Operation::Wait { exit_code: 3 },
        ] if root == "fs" && payload == "out"));
    }

    #[test]
    fn a_program_without_a_description_runs_and_exits_well() {
        let case = Case::beside(Path::new("nowhere/case.wasm")).unwrap();
        assert!(matches!(
            &case.operations[..],
            [Operation::Run(_), Operation::Wait { exit_code: 0 }]
        ));
    }

    #[test]
    fn an_unknown_field_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("case.json"), r#"{"exit": 3}"#).unwrap();
        assert!(Case::beside(&dir.path().join("case.wasm")).is_err());
    }
}
