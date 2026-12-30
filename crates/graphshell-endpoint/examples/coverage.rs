use std::collections::BTreeMap;

use rpc_bindgen_core::wit_parser::{self, Resolve, decoding::DecodedWasm};

// Use the same backend and flags as the private RPC views. Compile the
// emitted bindings separately: rendering alone misses Rust type errors.
fn bindings(source: &Resolve, id: wit_parser::InterfaceId) -> anyhow::Result<String> {
    use rpc_bindgen_core::Files;
    let mut resolve = source.clone();
    let interface = resolve
        .id_of(id)
        .ok_or_else(|| anyhow::anyhow!("unnamed interface"))?;
    let view = format!(
        "package graphshell:coverage; world calls {{ import {interface}; export {interface}; }}"
    );
    let pkg = resolve.push_source("coverage.wit", &view)?;
    let world = resolve.select_world(&[pkg], Some("calls"))?;
    let mut files = Files::default();
    wit_bindgen_wrpc_rust::Opts {
        generate_all: true,
        generate_unused_types: true,
        ..Default::default()
    }
    .build()
    .generate(&mut resolve, world, &mut files)?;
    let (_, bytes) = files
        .iter()
        .next()
        .ok_or_else(|| anyhow::anyhow!("empty binding"))?;
    Ok(std::str::from_utf8(bytes)?.to_owned())
}

#[derive(Default)]
struct Tally {
    bound: usize,
    total: usize,
    refusals: BTreeMap<String, usize>,
    emitted: Vec<String>,
}

impl Tally {
    fn interfaces(&mut self, resolve: &Resolve, packages: &[wit_parser::PackageId], show: bool) {
        for &p in packages {
            let pkg = &resolve.packages[p];
            for (name, &id) in &pkg.interfaces {
                self.total += 1;
                match bindings(resolve, id) {
                    Ok(code) => {
                        self.bound += 1;
                        if self.emitted.len() < 500 || show {
                            self.emitted.push(code);
                        }
                        if show {
                            println!("  bound    {}/{name}", pkg.name);
                        }
                    },
                    Err(e) => {
                        let reason = reason(&e.to_string());
                        if show {
                            println!("  refused  {}/{name}: {reason}", pkg.name);
                        }
                        *self.refusals.entry(reason).or_default() += 1;
                    },
                }
            }
        }
    }

    fn report(&self, title: &str) {
        println!(
            "{title}: {} of {} interfaces bound ({:.0}%)",
            self.bound,
            self.total,
            100.0 * self.bound as f64 / self.total.max(1) as f64
        );
        let mut by_count: Vec<_> = self.refusals.iter().collect();
        by_count.sort_by(|a, b| b.1.cmp(a.1));
        for (reason, n) in by_count {
            println!("  {n:5}  {reason}");
        }
    }
}

fn reason(message: &str) -> String {
    let tail = message.split("`: ").nth(1).unwrap_or(message);
    let tail = tail
        .strip_prefix("unsupported type definition ")
        .unwrap_or(tail);
    let cut = tail.find(['(', '{', '`']).unwrap_or(tail.len());
    let head = tail[..cut].trim();
    if message.contains("type definition") {
        format!("type definition {head}")
    } else {
        head.to_string()
    }
}

fn main() -> anyhow::Result<()> {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    let smith = match args.iter().position(|a| a == "--smith") {
        Some(i) => {
            let n = args[i + 1].parse()?;
            args.drain(i..=i + 1);
            n
        },
        None => 0,
    };

    let compile = match args.iter().position(|a| a == "--compile") {
        Some(i) => {
            args.remove(i);
            true
        },
        None => false,
    };

    let mut corpus = Tally::default();
    for dir in &args {
        let mut resolve = Resolve::default();
        let (main, _) = resolve.push_path(dir)?;
        println!("{dir}");
        let packages: Vec<_> = resolve.packages.iter().map(|(id, _)| id).collect();
        let _ = main;
        corpus.interfaces(&resolve, &packages, true);
    }
    if !args.is_empty() {
        corpus.report("real WIT");
    }

    if smith > 0 {
        let mut random = Tally::default();
        let mut state = 0x9e37_79b9_7f4a_7c15u64;
        let mut generated = 0;
        for _ in 0..smith {
            let bytes: Vec<u8> = (0..8192)
                .map(|_| {
                    state ^= state << 13;
                    state ^= state >> 7;
                    state ^= state << 17;
                    state as u8
                })
                .collect();
            let mut u = arbitrary::Unstructured::new(&bytes);
            let Ok(wasm) = wit_smith::smith(&wit_smith::Config::default(), &mut u) else {
                continue;
            };
            let Ok(DecodedWasm::WitPackage(resolve, package)) = wit_parser::decoding::decode(&wasm)
            else {
                continue;
            };
            generated += 1;
            random.interfaces(&resolve, &[package], false);
        }
        random.report(&format!("wit-smith, {generated} packages"));
        corpus.emitted.append(&mut random.emitted);
    }
    if compile {
        check(&corpus.emitted)?;
    }
    Ok(())
}

fn check(emitted: &[String]) -> anyhow::Result<()> {
    let dir = std::env::temp_dir().join("graphshell-wrpc-corpus");
    std::fs::create_dir_all(dir.join("src"))?;
    std::fs::write(
        dir.join("Cargo.toml"),
        r#"[package]
name = "corpus"
version = "0.0.0"
edition = "2024"
publish = false
[workspace]
[dependencies]
wit-bindgen-wrpc = "0.13.0-rc.3"
"#,
    )?;
    let mut src = String::new();
    for (i, code) in emitted.iter().enumerate() {
        src.push_str(&format!("pub mod m{i} {{\n{code}}}\n"));
    }
    std::fs::write(dir.join("src/lib.rs"), src)?;
    let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".into());
    let status = std::process::Command::new(cargo)
        .args(["check", "--quiet", "--manifest-path"])
        .arg(dir.join("Cargo.toml"))
        .status()?;
    println!(
        "compiled {} interfaces in {}: {}",
        emitted.len(),
        dir.display(),
        if status.success() { "ok" } else { "FAILED" }
    );
    anyhow::ensure!(status.success(), "the emitted bindings do not compile");
    Ok(())
}
