use std::io::{self, BufWriter, Write};
use std::path::Path;

use anyhow::{Context, Result};
use chirograph::QueryRow;
use mere::dataset::{IndexedDataset, View};
use mere::formats::{JsonLdProfileSet, RdfFormat};
use mere::query::{Answer, AnswerFormat, QueryOptions, QueryResultsFormat, WriteError, plain_text};

#[derive(Clone, Copy, Debug, PartialEq, Eq, clap::ValueEnum)]
pub enum Format {
    Json,
    Xml,
    Csv,
    Tsv,
    Turtle,
    Trig,
    Ntriples,
    Nquads,
    Jsonld,
    Rdfxml,
}

impl From<Format> for AnswerFormat {
    fn from(format: Format) -> Self {
        match format {
            Format::Json => Self::Results(QueryResultsFormat::Json),
            Format::Xml => Self::Results(QueryResultsFormat::Xml),
            Format::Csv => Self::Results(QueryResultsFormat::Csv),
            Format::Tsv => Self::Results(QueryResultsFormat::Tsv),
            Format::Turtle => Self::Graph(RdfFormat::Turtle),
            Format::Trig => Self::Graph(RdfFormat::TriG),
            Format::Ntriples => Self::Graph(RdfFormat::NTriples),
            Format::Nquads => Self::Graph(RdfFormat::NQuads),
            Format::Jsonld => Self::Graph(RdfFormat::JsonLd {
                profile: JsonLdProfileSet::empty(),
            }),
            Format::Rdfxml => Self::Graph(RdfFormat::RdfXml),
        }
    }
}

pub fn syntax(path: &Path) -> Result<RdfFormat> {
    path.extension()
        .and_then(|extension| extension.to_str())
        .and_then(RdfFormat::from_extension)
        .context("expected an RDF file extension such as .trig, .ttl, .nq or .jsonld")
}

pub fn dataset(path: &Path) -> Result<IndexedDataset> {
    let format = syntax(path)?;
    let file = std::fs::File::open(path).with_context(|| format!("read {}", path.display()))?;
    let options = mere::dataset::LoadOptions::default();
    mere::load(format, file, None, mere::ContextCache::full(), options)
        .with_context(|| format!("parse {}", path.display()))
}

/// Without a format, rows are JSON arrays of text and a graph is Turtle.
pub fn query(
    dataset: &IndexedDataset,
    query: &str,
    format: Option<Format>,
    out: impl Write,
) -> Result<()> {
    let answer = dataset
        .read(View::Live)
        .query(query, QueryOptions::default())?;
    write(answer, format, out)
}

pub fn write(
    answer: mere::query::Answering<'_>,
    format: Option<Format>,
    out: impl Write,
) -> Result<()> {
    let mut out = BufWriter::new(out);
    let format = match (format, &answer.answer) {
        (Some(format), _) => format.into(),
        (None, Answer::Graph(_)) => AnswerFormat::Graph(RdfFormat::Turtle),
        (None, _) => return print_rows(&answer.finish()?.table(plain_text).1, out),
    };
    let written = answer
        .write(format, &mut out)
        .and_then(|_| Ok(out.flush()?));
    match written {
        // The reader, such as `head`, has seen enough.
        Err(WriteError::Io(error)) if error.kind() == io::ErrorKind::BrokenPipe => Ok(()),
        written => Ok(written?),
    }
}

pub fn print_rows(rows: &[QueryRow], mut out: impl Write) -> Result<()> {
    serde_json::to_writer(&mut out, rows)?;
    writeln!(out)?;
    Ok(out.flush()?)
}
