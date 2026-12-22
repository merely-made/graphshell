//! Native window over the same retained pane a branded host can embed.
use std::error::Error;
use std::io::Write;
use std::path::PathBuf;
use std::{env, fs};

use graphshell_wasi_pane::{
    Binding, Budget, ClosePolicy, Hash, Workspace,
    desktop::{hooks, init, window},
};
use wasi_host::{WATCHDOG_TICK, options};

const HELP: &str = "graphshell-wasi-pane [window options] FILE [inputs] [-- arguments...]

The window inspects FILE without starting the guest. Run is explicit.

  --live             accept lines of standard input until End input
  --last-close MODE  ask, stop or keep when closing the last view
  --timeout-ms N     run budget in milliseconds (rounded up to sandbox ticks)
  --save-to PATH     enable Save binding; writes a new comparison key file
  --launch KEY       explicitly start a saved binding after fresh checks

Inputs after FILE: --stdin FILE|-   --env KEY=VALUE   --ro NAME=DIR   --rw NAME=DIR";

fn start() -> Result<(), Box<dyn Error>> {
    let mut args = env::args().skip(1);
    let mut live = false;
    let mut close = ClosePolicy::Ask;
    let mut key = None;
    let mut save_to = None;
    let mut budget = Budget::interactive();
    let file = loop {
        let Some(arg) = args.next() else {
            println!("{HELP}");
            return Ok(());
        };
        match arg.as_str() {
            "-h" | "--help" => {
                println!("{HELP}");
                return Ok(());
            },
            "--live" => live = true,
            "--last-close" => {
                close = match args.next().as_deref() {
                    Some("ask") => ClosePolicy::Ask,
                    Some("stop") => ClosePolicy::Stop,
                    Some("keep") => ClosePolicy::KeepLocal,
                    _ => return Err("expected --last-close ask, stop or keep".into()),
                };
            },
            "--timeout-ms" => {
                let ms = args.next().ok_or("missing milliseconds")?.parse::<u64>()?;
                let ticks = u128::from(ms).div_ceil(WATCHDOG_TICK.as_millis());
                if ticks == 0 || ticks > u128::from(u32::MAX) {
                    return Err("duration outside supported range".into());
                }
                budget.epoch_deadline_ticks = u64::try_from(ticks)?;
            },
            "--save-to" => save_to = Some(PathBuf::from(args.next().ok_or("missing destination")?)),
            "--launch" => {
                key = Some(Binding(Hash::parse(
                    &args.next().ok_or("missing key")?,
                )?));
            },
            _ if arg.starts_with('-') => return Err(HELP.into()),
            _ => break arg,
        }
    };
    let inputs = options::inputs(&file, args, budget.transfer_bytes, live)?;
    // Only this invocation's explicit inputs are admitted. The save file
    // holds a comparison key; nothing is inferred from the file's directory.
    let workspace = Workspace::new(budget, |_, _| true, |_| true);
    if let Some(path) = save_to {
        workspace.set_save(move |_, key| {
            let mut file = fs::File::create_new(&path).map_err(|e| e.to_string())?;
            writeln!(file, "{}", key.0.to_oci()).map_err(|e| e.to_string())
        });
    }
    let mut pane = match key {
        Some(key) => workspace.launch_saved(file.into(), inputs, key),
        None => workspace.open(file.into(), inputs),
    };
    pane.set_close_policy(close);
    cambium_genet_winit_host::run(window(), move |_, _, _| init(pane), hooks())
        .map_err(|e| format!("could not run the native pane: {e:?}"))?;
    Ok(())
}

fn main() {
    if let Err(e) = start() {
        eprintln!("graphshell-wasi-pane: {e}");
        std::process::exit(1);
    }
}
