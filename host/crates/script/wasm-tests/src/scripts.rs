use std::fs;
use std::path::Path;

use guest_sandbox::wasmtime::{Engine, Error};
use wasmtime_wast::{Async, SpectestConfig, WastContext};
use wast::lexer::{Lexer, TokenKind};

use crate::Result;
use crate::features::{Feature, OPTIONAL, engine_with};
use crate::report::{Failure, Observed, Outcome};

const DIRECTIVES: &[&str] = &[
    "module",
    "component",
    "register",
    "invoke",
    "get",
    "thread",
    "wait",
];
const NO_DEADLINE: u64 = 1 << 40;

struct Script<'a> {
    file: String,
    pieces: Vec<Piece<'a>>,
    any_message: bool,
}

struct Piece<'a> {
    line: usize,
    text: &'a str,
}

pub fn run(name: &str, path: &Path, any_message: bool) -> Result<Observed> {
    let text = fs::read_to_string(path)?;
    let script = Script {
        file: format!("{name}.wast"),
        pieces: pieces(&text)?,
        any_message,
    };
    let mut seen = script.observe(&guest_sandbox::guarded_engine()?)?;
    if seen.failures.is_empty() {
        return Ok(seen);
    }
    let all: Vec<_> = OPTIONAL
        .iter()
        .filter(|feature| engine_with(&[*feature]).is_ok())
        .collect();
    let with_all = script.observe(&engine_with(&all)?)?;
    let cured: Vec<_> = seen
        .failures
        .iter()
        .filter(|failure| still(failure, &with_all).is_none())
        .map(|failure| failure.at.clone())
        .collect();
    if cured.is_empty() {
        return Ok(seen);
    }
    let needed = script.least(all, &cured)?;
    seen.needs = needed
        .iter()
        .map(|feature| feature.name.to_owned())
        .collect();
    if cured.len() == seen.failures.len() {
        seen.outcome = Outcome::Unsupported;
    }
    Ok(seen)
}

fn still<'a>(failure: &Failure, seen: &'a Observed) -> Option<&'a Failure> {
    seen.failures.iter().find(|other| other.at == failure.at)
}

impl Script<'_> {
    fn least<'f>(&self, mut on: Vec<&'f Feature>, cured: &[String]) -> Result<Vec<&'f Feature>> {
        for feature in OPTIONAL {
            let fewer: Vec<_> = on
                .iter()
                .copied()
                .filter(|other| other.name != feature.name)
                .collect();
            let seen = self.observe(&engine_with(&fewer)?)?;
            if seen
                .failures
                .iter()
                .all(|failure| !cured.contains(&failure.at))
            {
                on = fewer;
            }
        }
        Ok(on)
    }

    fn observe(&self, engine: &Engine) -> Result<Observed> {
        let mut context = WastContext::new(engine, Async::Yes, |store| {
            store.set_fuel(u64::MAX).expect("the engine meters fuel");
            store.set_epoch_deadline(NO_DEADLINE);
        });
        context
            .ignore_error_messages(self.any_message)
            .generate_dwarf(false)
            .register_spectest(&SpectestConfig {
                use_shared_memory: false,
                suppress_prints: true,
            })?;
        let mut seen = Observed::new(Outcome::Passed);
        for piece in &self.pieces {
            seen.checks += 1;
            if let Err(error) = context.run_wast(&self.file, piece.text.as_bytes()) {
                seen.outcome = Outcome::Failed;
                seen.fail(piece.line, reason(&error));
            }
        }
        Ok(seen)
    }
}

fn reason(error: &Error) -> String {
    let chain: Vec<_> = error.chain().map(ToString::to_string).collect();
    let skip = usize::from(chain.len() > 1 && chain[0].starts_with("failed directive on "));
    chain[skip..].join(": ")
}

fn pieces(text: &str) -> Result<Vec<Piece<'_>>> {
    let mut lexer = Lexer::new(text);
    lexer.allow_confusing_unicode(true);
    let mut found = Vec::new();
    let mut depth = 0_usize;
    let mut start = 0;
    let mut counted = 0;
    let mut line = 1;
    let mut opened = false;
    for token in lexer.iter(0) {
        let token = token?;
        match token.kind {
            TokenKind::LParen if depth == 0 => {
                start = token.offset;
                depth = 1;
                opened = true;
            },
            TokenKind::LParen => depth += 1,
            TokenKind::RParen => {
                depth = depth.checked_sub(1).ok_or("a parenthesis closes nothing")?;
                if depth == 0 {
                    line += text[counted..start].matches('\n').count();
                    counted = start;
                    let end = token.offset + token.len as usize;
                    found.push(Piece {
                        line,
                        text: &text[start..end],
                    });
                }
            },
            TokenKind::Keyword if opened => {
                let word = token.keyword(text);
                if !DIRECTIVES.contains(&word) && !word.starts_with("assert_") {
                    return Ok(vec![Piece { line: 1, text }]);
                }
                opened = false;
            },
            _ => {},
        }
    }
    Ok(found)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lines(text: &str) -> Vec<(usize, &str)> {
        pieces(text)
            .unwrap()
            .iter()
            .map(|piece| (piece.line, piece.text))
            .collect()
    }

    #[test]
    fn each_directive_is_a_piece_on_its_own_line() {
        assert_eq!(
            lines(
                "(module)\n;; (not this)\n(; nor (this) ;)\n\n(assert_return\n (invoke \")\"))\n"
            ),
            [(1, "(module)"), (5, "(assert_return\n (invoke \")\"))")]
        );
    }

    #[test]
    fn a_file_that_is_the_inside_of_a_module_stays_whole() {
        let text = "(func) (memory 0) (func (export \"f\"))";
        assert_eq!(lines(text), [(1, text)]);
    }
}
