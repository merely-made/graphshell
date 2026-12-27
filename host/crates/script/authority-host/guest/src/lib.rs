wit_bindgen::generate!({
    path: "../../wit",
    world: "checking-authority-guest",
});

use exports::mere::script::domain_authority::{Claim, Guest as Authority};

use exports::mere::script::domain_changes::{Answer, Changed, Found, Guest as Changes, Wanted};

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

/// An item named after another needs it: `item/b?a` needs `item/a`.
impl Changes for Fixture {
    fn check(changed: Vec<Changed>, found: Found) -> Result<Answer, String> {
        let mut more = Vec::new();
        for one in &changed {
            if one.iri.contains("PANIC") {
                panic!("fixture panics on request");
            }
            if one.iri.contains("Forbidden") {
                return Err("fixture forbids the change".into());
            }
            if one.iri.contains("GREEDY") {
                more.push(Wanted::One(format!("round/{}", found.asked.len())));
            }
            if one.iri.contains("AGAIN") {
                more.push(Wanted::One("the same".into()));
            }
            if one.iri.contains("EVERYTHING") && found.asked.is_empty() {
                more.push(Wanted::Under(String::new()));
            }
            let Some((_, needed)) = one.iri.split_once('?') else {
                continue;
            };
            let needed = format!("item/{needed}");
            let asked = |wanted: &Wanted| matches!(wanted, Wanted::One(iri) if *iri == needed);
            if !found.asked.iter().any(asked) {
                more.push(Wanted::One(needed));
            } else if !found.shown.iter().any(|shown| shown.iri == needed) {
                return Err(format!("{} needs {needed}", one.iri));
            }
        }
        Ok(if more.is_empty() { Answer::Accepted } else { Answer::More(more) })
    }
}

export!(Fixture);
