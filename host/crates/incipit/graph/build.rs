use std::fmt::Write as _;
use std::path::PathBuf;

const PACK: &str = "packs/workspace.toml";
const NS: &str = "https://mere.computer/ns/";

fn main() {
    println!("cargo:rerun-if-changed={PACK}");
    let text = std::fs::read_to_string(PACK).expect("the workspace pack is readable");
    let (header, canonical) = eidetic::pack::compile_authored(&text)
        .unwrap_or_else(|e| panic!("{PACK} does not compile: {e}"));
    let terms = header
        .vocabulary()
        .expect("the workspace pack's vocabulary body reads")
        .expect("the workspace pack declares a vocabulary")
        .terms;
    let mut ids = String::new();
    let mut table = String::new();
    for (i, term) in terms.iter().enumerate() {
        let local = term
            .iri
            .strip_prefix(NS)
            .unwrap_or_else(|| panic!("workspace term {} is outside {NS}", term.iri));
        let name: String = local
            .chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() {
                    c.to_ascii_uppercase()
                } else {
                    '_'
                }
            })
            .collect();
        writeln!(ids, "pub const {name}: TermId = TermId(CORE + {i});").unwrap();
        writeln!(table, "    (\"{}\", {name}),", term.iri).unwrap();
    }
    writeln!(
        ids,
        "\npub const TERMS: [(&str, TermId); {}] = [\n{table}];",
        terms.len()
    )
    .unwrap();
    writeln!(
        ids,
        "\npub const PACK_ID: &str = \"{}\";",
        header.id
    )
    .unwrap();
    writeln!(
        ids,
        "\npub const PACK_VERSION: &str = \"{}\";",
        header.version
    )
    .unwrap();
    let out = PathBuf::from(std::env::var_os("OUT_DIR").expect("cargo sets OUT_DIR"));
    std::fs::write(out.join("workspace_pack.cbor"), canonical).expect("OUT_DIR is writable");
    std::fs::write(out.join("workspace_ids.rs"), ids).expect("OUT_DIR is writable");
}
