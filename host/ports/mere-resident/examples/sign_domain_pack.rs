use eidetic::pack::{PackHeader, Part, SignedPack, WASM_COMPONENT};
use mere_resident::authority_guest::{AuthorityReview, POWER};
use personae::{IdentityProvider, InMemoryProvider};

const USAGE: &str = "usage: sign_domain_pack <seed-file> <component.wasm> <pack-id> <version> <license> <title> <out>";

fn seed(path: &str) -> Result<[u8; 32], String> {
    let text = std::fs::read_to_string(path).map_err(|error| format!("{path}: {error}"))?;
    mere_resident::settings::parse_hex32(text.trim()).map_err(|error| error.to_string())
}

fn run(arguments: &[String]) -> Result<String, String> {
    let [seed_file, wasm, id, version, license, title, out] = arguments else {
        return Err(USAGE.into());
    };
    let component = std::fs::read(wasm).map_err(|error| format!("{wasm}: {error}"))?;
    let author = InMemoryProvider::from_seed(seed(seed_file)?);
    let mut header = PackHeader::participant(id, version, license, title);
    header.scopes = vec![POWER.into()];
    let part = Part::of(
        "validator.wasm",
        WASM_COMPONENT,
        "application/wasm",
        &component,
    );
    header.parts = vec![part];
    let pack = SignedPack::seal(&header, author.master_keypair()).map_err(|e| e.to_string())?;
    let address = SignedPack::open(&pack)
        .map_err(|e| e.to_string())?
        .address
        .to_hex();
    let review =
        AuthorityReview::prepare(&pack, &address, &component).map_err(|e| e.to_string())?;
    std::fs::write(out, &pack).map_err(|error| format!("{out}: {error}"))?;
    Ok(format!(
        "{} {} signed by {}\npack address {address}",
        review.domain, review.version, review.author
    ))
}

fn main() {
    let arguments: Vec<_> = std::env::args().skip(1).collect();
    match run(&arguments) {
        Ok(message) => println!("{message}"),
        Err(error) => {
            eprintln!("{error}");
            std::process::exit(1);
        },
    }
}
