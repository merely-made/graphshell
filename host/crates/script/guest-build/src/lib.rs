use std::path::{Path, PathBuf};
use std::process::Command;

const CONTRACT_GIT: &str = "https://github.com/merely-made/graphshell.git";

const CONTRACT_CRATES: &[&str] = &[
    "chirograph",
    "graphshell-endpoint",
    "hest",
    "sceno",
    "scenotime",
    "script-wire",
    "script-witgen",
    "vector-sheet",
];

pub struct Guest {
    pub dir: &'static str,
    pub artifact: &'static str,
    pub watch: &'static [&'static str],
}

impl Guest {
    #[must_use]
    pub fn path(&self) -> PathBuf {
        package_root()
            .join(self.dir)
            .join("target/wasm32-wasip2/release")
            .join(self.artifact)
    }
}

fn package_root() -> PathBuf {
    std::env::var_os("CARGO_MANIFEST_DIR")
        .expect("CARGO_MANIFEST_DIR")
        .into()
}

fn wit_dir() -> PathBuf {
    std::env::var_os("DEP_GRAPHSHELL_ENDPOINT_WIT")
        .expect("graphshell-endpoint's build metadata names its wit directory")
        .into()
}

pub fn materialize_wit() {
    let source = wit_dir().join("world.wit");
    println!("cargo::rerun-if-changed={}", source.display());
    let target_dir = package_root().join("../wit");
    let target = target_dir.join("world.wit");
    let wanted = std::fs::read(&source).expect("read graphshell-endpoint's WIT world");
    if std::fs::read(&target).ok().as_deref() == Some(wanted.as_slice()) {
        return;
    }
    std::fs::create_dir_all(&target_dir).expect("create crates/script/wit");
    let staged = target_dir.join(format!("world.wit.{}.tmp", std::process::id()));
    std::fs::write(&staged, &wanted).expect("stage the WIT world");
    std::fs::rename(&staged, &target).expect("place the WIT world");
}

fn contract_crates() -> Vec<(&'static str, String)> {
    let wit = wit_dir();
    let Some(crates) = wit.parent().and_then(Path::parent) else {
        return Vec::new();
    };
    CONTRACT_CRATES
        .iter()
        .map(|&name| (name, crates.join(name)))
        .filter(|(_, dir)| dir.join("Cargo.toml").exists())
        .map(|(name, dir)| (name, dir.display().to_string().replace('\\', "/")))
        .collect()
}

pub fn build_guest(guest: &Guest) {
    let Guest {
        dir,
        artifact,
        watch,
    } = guest;
    let root = package_root().join(dir);
    let Ok(manifest) = std::fs::read_to_string(root.join("Cargo.toml")) else {
        println!("cargo::warning={dir}: no Cargo.toml; skipping guest build");
        return;
    };
    for input in ["src", "Cargo.toml"] {
        println!("cargo::rerun-if-changed={}", root.join(input).display());
    }
    for input in ["Cargo.lock", "rust-toolchain.toml"] {
        if root.join(input).exists() {
            println!("cargo::rerun-if-changed={}", root.join(input).display());
        }
    }
    println!("cargo::rerun-if-changed=../wit/world.wit");
    for path in *watch {
        println!("cargo::rerun-if-changed={path}");
    }

    let mut cmd = Command::new("cargo");
    cmd.current_dir(&root)
        .args(["build", "--target", "wasm32-wasip2", "--release"]);
    if manifest.contains(CONTRACT_GIT) {
        for (name, path) in contract_crates() {
            println!("cargo::rerun-if-changed={path}/src");
            for input in ["build", "build.rs", "Cargo.toml"] {
                if Path::new(&path).join(input).exists() {
                    println!("cargo::rerun-if-changed={path}/{input}");
                }
            }
            cmd.arg("--config")
                .arg(format!("patch.'{CONTRACT_GIT}'.{name}.path='{path}'"));
        }
    }
    for (key, _) in std::env::vars() {
        let keep = key == "CARGO_HOME" || key == "CARGO_BUILD_JOBS";
        let parents = ["CARGO", "RUSTC", "RUSTUP"]
            .iter()
            .any(|p| key.starts_with(p))
            || ["RUSTFLAGS", "RUSTDOCFLAGS", "TARGET"].contains(&key.as_str());
        if parents && !keep {
            cmd.env_remove(key);
        }
    }
    match cmd.status() {
        Ok(status) if status.success() => {
            if !guest.path().exists() {
                println!("cargo::warning={dir}: the build succeeded but left no {artifact}");
            }
        },
        Ok(status) => failed(guest, &format!("guest build failed ({status})")),
        Err(err) => failed(guest, &format!("could not run cargo ({err})")),
    }
}

fn failed(guest: &Guest, why: &str) {
    println!("cargo::warning={}: {why}", guest.dir);
    let _ = std::fs::remove_file(guest.path());
}
