use std::process::ExitCode;
#[cfg(feature = "control")]
use std::time::Instant;
use std::{env, fs, thread};

use graphshell_endpoint::wit::testkit::{
    CALLS_BEFORE_REVOCATION, CountdownGate, FixtureEndpoint, assert_outcomes, run,
};
use graphshell_endpoint::wit::{Calls, MAX_FRAME, WitCarrier, WitServer, serve};
#[cfg(feature = "control")]
use serde_json::{Value, json};
#[cfg(feature = "control")]
use wasmtime::component::Component;
#[cfg(feature = "control")]
use wasmtime::component::types::ComponentItem;
#[cfg(feature = "control")]
use wasmtime::{Config, Engine};

#[cfg(feature = "control")]
#[path = "../../shared/allocations.rs"]
mod allocations;
#[path = "../../shared/config.rs"]
mod config;
#[cfg(feature = "control")]
#[path = "../../shared/document_host.rs"]
mod document_host;
#[cfg(feature = "control")]
#[path = "../../shared/driver.rs"]
mod driver;
#[cfg(feature = "control")]
#[path = "../../shared/projection_host.rs"]
mod projection_host;
#[cfg(feature = "control")]
#[path = "../../shared/stubs.rs"]
mod stubs;
#[cfg(feature = "control")]
#[path = "../../shared/transfer.rs"]
mod transfer;

#[cfg(feature = "control")]
const NATIVE_PULLEY: &str = "pulley64";
#[cfg(feature = "control")]
const CONTROL_CALL: usize = 3;
#[cfg(feature = "control")]
const ROUNDS: usize = 15;
#[cfg(feature = "control")]
const TURNS: usize = 200;
#[cfg(feature = "control")]
const BOMB_CAP_BYTES: u64 = 256 * 1024 * 1024;

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

fn reference() -> Result<Vec<(String, String)>> {
    let (client, end) = graphshell_endpoint::channel::pipe::pair(MAX_FRAME)?;
    let native = thread::spawn(move || {
        let server = WitServer::new(
            FixtureEndpoint::default(),
            CountdownGate::new(CALLS_BEFORE_REVOCATION),
        );
        serve(server, end)
    });
    let transcript = run(&mut WitCarrier::new(Calls::new(client)));
    native
        .join()
        .map_err(|_| "the native server thread panicked")??;
    assert_outcomes(&transcript);
    Ok(transcript)
}

#[cfg(feature = "control")]
fn config_for(kind: &str, target: Option<&str>) -> Result<Config> {
    let mut config = Config::new();
    if let Some(target) = target {
        config.target(target)?;
        config::embedded(&mut config);
    }
    if kind != "projection" {
        config::guarded(&mut config);
    }
    Ok(config)
}

#[cfg(feature = "control")]
fn precompile(kind: &str, input: &str, output: &str, target: &str) -> Result<()> {
    let engine = Engine::new(&config_for(kind, Some(target))?)?;
    let bytes = engine.precompile_component(&fs::read(input)?)?;
    fs::write(output, &bytes)?;
    println!("{kind} -> {output}: {} bytes for {target}", bytes.len());
    Ok(())
}

#[cfg(feature = "control")]
fn runtime(target: Option<&str>) -> Result<driver::Runtime> {
    Ok(driver::Runtime::new(
        &config_for("projection", target)?,
        &config_for("document", target)?,
    )?)
}

#[cfg(feature = "control")]
fn native(args: &[&str]) -> Result<()> {
    let [projection, document, bomb, reference_path, cases_path, out] = args else {
        return Err("native wants six paths".into());
    };
    let mut rt = runtime(Some(NATIVE_PULLEY))?;
    unsafe {
        rt.load(driver::PROJECTION, &fs::read(projection)?)?;
        rt.load(driver::DOCUMENT, &fs::read(document)?)?;
        rt.load(driver::BOMB, &fs::read(bomb)?)?;
    }
    let want = reference()?;
    fs::write(reference_path, serde_json::to_string_pretty(&want)?)?;

    rt.projection_start()?;
    let run: Value = serde_json::from_str(&rt.projection_run()?)?;
    let got: Vec<(String, String)> = serde_json::from_value(run["transcript"].clone())?;
    let mut altered = want.clone();
    altered[CONTROL_CALL]
        .1
        .push_str(" (altered by the control)");
    let projection_result = json!({
        "pulley": rt.is_pulley(),
        "calls": got.len(),
        "referenceCalls": want.len(),
        "equal": got == want,
        "controlCaught": got != altered,
        "closedSessions": run["closedSessions"],
        "openSessions": run["openSessions"],
        "stderr": run["stderr"],
        "wasiCalls": run["wasiCalls"],
    });

    let cases: Vec<Value> = serde_json::from_str(&fs::read_to_string(cases_path)?)?;
    let mut results = Vec::new();
    for case in &cases {
        let result: Value = serde_json::from_str(&rt.turn(&case["request"].to_string()))?;
        results.push(json!({ "name": case["name"], "result": result }));
    }
    let report =
        json!({ "target": NATIVE_PULLEY, "projection": projection_result, "cases": results });
    fs::write(out, serde_json::to_string_pretty(&report)?)?;
    println!(
        "native {NATIVE_PULLEY}: projection equal={} controlCaught={} calls={}; {} cases written to {out}",
        got == want,
        got != altered,
        got.len(),
        results.len()
    );
    if !rt.is_pulley()
        || got != want
        || got == altered
        || run["closedSessions"] != 1
        || run["openSessions"] != 0
    {
        return Err("native projection control failed".into());
    }
    Ok(())
}

#[cfg(feature = "control")]
fn median_ms(mut samples: Vec<f64>) -> f64 {
    samples.sort_by(f64::total_cmp);
    samples[samples.len() / 2]
}

#[cfg(feature = "control")]
fn compile_and_load(
    rt: &mut driver::Runtime,
    slot: u32,
    path: &str,
    config: &Config,
) -> Result<()> {
    let engine = Engine::new(config)?;
    let bytes = engine.precompile_component(&fs::read(path)?)?;
    unsafe { rt.load(slot, &bytes)? };
    Ok(())
}

#[cfg(feature = "control")]
fn time_on(label: &str, target: Option<&str>, paths: &[&str]) -> Result<()> {
    let [projection, document, bomb] = paths else {
        return Err("time wants three guests".into());
    };
    let want = reference()?;
    let (plain, guarded) = (
        config_for("projection", target)?,
        config_for("document", target)?,
    );
    let (mut start, mut run_ms) = (Vec::new(), Vec::new());
    let (mut attach, mut turn, mut bomb_ms) = (Vec::new(), Vec::new(), Vec::new());
    let grow =
        json!({ "guest": "bomb", "kind": "grow", "payload": "", "memoryCap": BOMB_CAP_BYTES })
            .to_string();
    for _ in 0..ROUNDS {
        let mut rt = driver::Runtime::new(&plain, &guarded)?;
        compile_and_load(&mut rt, driver::PROJECTION, projection, &plain)?;
        let started = Instant::now();
        rt.projection_start()?;
        start.push(started.elapsed().as_secs_f64() * 1e3);
        let started = Instant::now();
        let transcript: Value = serde_json::from_str(&rt.projection_run()?)?;
        run_ms.push(started.elapsed().as_secs_f64() * 1e3);
        let got: Vec<(String, String)> = serde_json::from_value(transcript["transcript"].clone())?;
        assert_eq!(got, want, "{label}: the timed run must equal the reference");

        compile_and_load(&mut rt, driver::DOCUMENT, document, &guarded)?;
        compile_and_load(&mut rt, driver::BOMB, bomb, &guarded)?;
        let attach_request = json!({ "guest": "document" }).to_string();
        let started = Instant::now();
        rt.script_attach(&attach_request);
        attach.push(started.elapsed().as_secs_f64() * 1e3);
        let started = Instant::now();
        for _ in 0..TURNS {
            let r: Value = serde_json::from_str(&rt.script_deliver("set", "x"))?;
            assert_eq!(r["outcome"], "applied");
        }
        turn.push(started.elapsed().as_secs_f64() * 1e3 / TURNS as f64);
        rt.script_detach();
        let started = Instant::now();
        let r: Value = serde_json::from_str(&rt.turn(&grow))?;
        bomb_ms.push(started.elapsed().as_secs_f64() * 1e3);
        assert_eq!(r["outcome"], "trapped");
    }
    println!(
        "timing: backend={label} rounds={ROUNDS} projection_instantiate_ms={:.3} projection_run_ms={:.3} \
         document_attach_ms={:.3} document_set_turn_ms={:.4} bomb_grow_to_256MiB_cap_ms={:.2} (medians)",
        median_ms(start),
        median_ms(run_ms),
        median_ms(attach),
        median_ms(turn),
        median_ms(bomb_ms),
    );
    Ok(())
}

#[cfg(feature = "control")]
fn imports(path: &str) -> Result<()> {
    let engine = Engine::new(&Config::new())?;
    let component = Component::from_file(&engine, path)?;
    for (name, item) in component.component_type().imports(&engine) {
        let ComponentItem::ComponentInstance(instance) = item.ty else {
            continue;
        };
        println!("{name}");
        for (export, item) in instance.exports(&engine) {
            match item.ty {
                ComponentItem::ComponentFunc(_) => println!("  func {export}"),
                ComponentItem::Resource(_) => println!("  resource {export}"),
                _ => {},
            }
        }
    }
    Ok(())
}

#[cfg(feature = "control")]
fn qualify_transfer(args: &[&str]) -> Result<()> {
    let [input, graph, nodes, target] = args else {
        return Err("transfer wants a guest, graph, node count and engine".into());
    };
    let engine = Engine::new(&config_for(
        "transfer",
        match *target {
            "compiler" => None,
            "pulley64" => Some(NATIVE_PULLEY),
            _ => return Err("unknown engine".into()),
        },
    )?)?;
    let guest = Component::new(&engine, fs::read(input)?)?;
    let nodes: usize = nodes.parse()?;
    if fs::metadata(graph)?.len() > transfer::TOTAL as u64 {
        return Err("graph budget".into());
    }
    let budget = chirograph::budget::Budget::new(transfer::TOTAL);
    let _input = budget.reserve(usize::try_from(fs::metadata(graph)?.len())?)?;
    let source = bytes::Bytes::from(fs::read(graph)?);
    for scenario in [1, 0, 0, 5, 2, 3, 4] {
        let start = Instant::now();
        let report = transfer::run(&engine, &guest, source.clone(), &budget, nodes, scenario)?;
        println!(
            "{}",
            json!({"engine":target, "ms":start.elapsed().as_millis(), "report":serde_json::from_str::<Value>(&report)?})
        );
    }
    Ok(())
}

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let result = match args.as_slice() {
        ["reference", out] => reference().and_then(|t| {
            fs::write(out, serde_json::to_string_pretty(&t)?)?;
            println!("{} calls written to {out}", t.len());
            Ok(())
        }),
        #[cfg(feature = "control")]
        ["precompile", kind, input, output, target] => precompile(kind, input, output, target),
        #[cfg(feature = "control")]
        ["native", rest @ ..] => native(rest),
        #[cfg(feature = "control")]
        ["transfer", rest @ ..] => qualify_transfer(rest),
        #[cfg(feature = "control")]
        ["time", rest @ ..] => time_on("compiler", None, rest)
            .and_then(|()| time_on(NATIVE_PULLEY, Some(NATIVE_PULLEY), rest)),
        #[cfg(feature = "control")]
        ["imports", path] => imports(path),
        #[cfg(not(feature = "control"))]
        _ => Err("usage: reference <output.json> (other commands require control)".into()),
        #[cfg(feature = "control")]
        _ => Err(
            "usage: reference | precompile | native | transfer | time | imports (see the source header)"
                .into(),
        ),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        },
    }
}
