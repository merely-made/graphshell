wit_bindgen::generate!({
    path: "../../wit",
    world: "causal-authority-guest",
});

use exports::mere::script::domain_authority::{Claim, Guest as Authority};

struct Fixture;

fn has(bytes: &[u8], needle: &str) -> bool {
    let needle = needle.as_bytes();
    bytes.windows(needle.len()).any(|window| window == needle)
}

impl self::Guest for Fixture {
    fn causal_history() {}
}

impl Authority for Fixture {
    fn describe() -> Claim {
        Claim {
            domain: "fixture".into(),
            version: "v1".into(),
            graph_format: "mere.graph-snapshot-and-facets/json".into(),
            admission: true,
        }
    }

    fn validate(candidate: Vec<u8>) -> Result<(), String> {
        if has(&candidate, "LOG") {
            mere::script::log::log("fixture saw LOG");
        }
        if has(&candidate, "SPIN") {
            let mut n = 0u64;
            loop {
                n = std::hint::black_box(n.wrapping_add(1));
            }
        }
        if has(&candidate, "PANIC") {
            panic!("fixture panics on request");
        }
        if has(&candidate, "GROW") {
            let big = vec![1u8; 512 * 1024 * 1024];
            return Err(format!("grew {}", std::hint::black_box(big).len()));
        }
        if has(&candidate, "Forbidden") {
            return Err("fixture forbids the complete candidate".into());
        }
        Ok(())
    }

    fn admit(_before: Vec<u8>, after: Vec<u8>) -> Result<(), String> {
        if has(&after, "Forbidden") {
            Err("fixture forbids the transition".into())
        } else {
            Ok(())
        }
    }
}

export!(Fixture);
