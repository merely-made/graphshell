//! Answers as plain values that a test can compare.

use mere::query::{Answered, QueryError, plain_text};
use oxrdf::Term;

use crate::graph::CoverageNote;

pub(super) type Rows = Vec<Vec<Option<String>>>;
pub(super) type Table = (Vec<String>, Rows, CoverageNote);

fn table_of(answered: Result<Answered, QueryError>, text: fn(&Term) -> String) -> Table {
    let answered = answered.unwrap_or_else(|error| panic!("{error}"));
    let (columns, rows) = answered.table(text);
    (columns, rows, answered.coverage)
}

pub(super) fn table(answered: Result<Answered, QueryError>) -> Table {
    table_of(answered, plain_text)
}

pub(super) fn rows(answered: Result<Answered, QueryError>) -> Rows {
    table(answered).1
}

/// The rows in an order of their own, each term with its type.
pub(super) fn sorted(answered: Result<Answered, QueryError>) -> Table {
    let mut table = table_of(answered, ToString::to_string);
    table.1.sort();
    table
}
