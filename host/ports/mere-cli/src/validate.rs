use anyhow::{Context, Result, ensure};
use mere::dataset::{IndexedRead, View};
use mere::query::Ended;
use mere_shacl::{GraphSelector, Recursion};
use mere_shex::{CompiledSchema, Parts, Schema, SchemaFormat};
use oxrdf::{NamedNode, Triple};
use serde_json::json;
use std::path::PathBuf;

#[derive(clap::Args)]
pub struct Input {
    /// Local RDF dataset, selected by its extension.
    #[arg(long)]
    graph: PathBuf,
    /// Turtle for SHACL; ShExC or ShExJ for ShEx.
    #[arg(long)]
    shapes: PathBuf,
    /// Override the language inferred from the shapes file extension.
    #[arg(long, value_enum)]
    language: Option<Language>,
    /// Compact ShEx shape map, e.g. <urn:alice>@<urn:Person>.
    #[arg(long)]
    shape_map: Option<PathBuf>,
    /// Positive SHACL recursion. Defaults to least.
    #[arg(long, value_enum)]
    recursion: Option<Mode>,
    /// Check this named graph instead of the default graph.
    #[arg(long, conflicts_with = "union")]
    named_graph: Option<String>,
    /// Check the union of the dataset's graphs.
    #[arg(long)]
    union: bool,
    /// Base IRI of the shapes (defaults to the local file URL).
    #[arg(long)]
    base: Option<String>,
}

#[derive(Clone, Copy, clap::ValueEnum)]
enum Language {
    Shacl,
    Shex,
}
#[derive(Clone, Copy, clap::ValueEnum)]
enum Mode {
    Least,
    Greatest,
}

pub fn run(args: Input) -> Result<()> {
    let selector = match args.named_graph {
        Some(name) => GraphSelector::Named(NamedNode::new(name)?.into()),
        None if args.union => GraphSelector::Union,
        None => GraphSelector::Default,
    };
    let ext = args
        .shapes
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    let language = args.language.unwrap_or(match ext.as_str() {
        "shex" | "shexc" | "shexj" | "json" => Language::Shex,
        _ => Language::Shacl,
    });
    let data = IndexedRead::asserted(super::local::dataset(&args.graph)?, View::Live);
    let text = std::fs::read_to_string(&args.shapes)?;
    let base = match args.base {
        Some(iri) => NamedNode::new(iri)?,
        None => NamedNode::new(
            url::Url::from_file_path(args.shapes.canonicalize()?)
                .ok()
                .context("shapes path has no file URL")?
                .to_string(),
        )?,
    };
    let report = match language {
        Language::Shacl => {
            ensure!(
                args.shape_map.is_none(),
                "SHACL uses the targets of the shapes, not a ShEx shape map"
            );
            let graph = mere::parse_turtle(&text, Some(base.as_str()))?
                .quads(View::Live)
                .map(|q| Triple::new(q.subject, q.predicate, q.object))
                .collect();
            let recursion = match args.recursion.unwrap_or(Mode::Least) {
                Mode::Least => Recursion::Least,
                Mode::Greatest => Recursion::Greatest,
            };
            let options = mere_shacl::ValidationOptions {
                recursion,
                ..Default::default()
            };
            let report = mere_shacl::validate_with(data, selector, &graph, &options)?;
            ensure!(
                report.ended == Ended::Complete,
                "incomplete SHACL validation: {:?}",
                report.ended
            );
            let findings: Vec<_> = report.findings.iter().map(|f| json!({
                "focus": f.focus_node.to_string(), "path": f.path.as_ref().map(ToString::to_string),
                "component": f.constraint_component.to_string(), "severity": f.severity,
                "shape":f.source_shape.as_ref().map(ToString::to_string),
                "value": f.value.as_ref().map(ToString::to_string), "message": f.message
            })).collect();
            let recursion = match report.recursion {
                Recursion::Least => "least",
                Recursion::Greatest => "greatest",
            };
            json!({"language":"SHACL", "recursion":recursion, "conforms":report.conforms, "findings":findings})
        },
        Language::Shex => {
            ensure!(
                args.recursion.is_none(),
                "--recursion applies only to SHACL"
            );
            let map =
                std::fs::read_to_string(args.shape_map.context("ShEx requires --shape-map")?)?;
            let format = if matches!(ext.as_str(), "shexj" | "json") {
                SchemaFormat::ShExJ
            } else {
                SchemaFormat::ShExC
            };
            let schema = Schema::parse(&text, format, base.clone())?;
            let compiled = CompiledSchema::new(&schema, Parts::default())?;
            let map = compiled.shape_map(&map, &[], Some(&base))?;
            let report = compiled.validate(data, selector, &map, &Default::default())?;
            ensure!(
                report.ended == Ended::Complete,
                "incomplete ShEx validation: {:?}",
                report.ended
            );
            let findings: Vec<_> = report.findings.iter().map(|f| json!({
                "focus":f.node.to_string(),"shape":f.shape.to_string(),
                "reasons":f.reasons.iter().map(ToString::to_string).collect::<Vec<_>>(),"more":f.more
            })).collect();
            json!({"language":"ShEx","conforms":report.conforms,"checked":report.checked,"findings":findings})
        },
    };
    println!("{report}");
    Ok(())
}
