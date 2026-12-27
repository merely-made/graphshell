//! Explicit opt-in: present the actual command view, capture its GPU frame and
//! exit. Use the Rust guest built alongside the command-host integration tests.
use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::{Duration, Instant};

use graphshell_wasi_pane::{Budget, Exit, Inputs, Workspace, desktop};

fn main() {
    let Some(dest) = std::env::var_os("WASI_PANE_CAPTURE") else {
        println!("Native window capture skipped (set WASI_PANE_CAPTURE and WASI_PANE_GUEST).");
        return;
    };
    let program = PathBuf::from(std::env::var_os("WASI_PANE_GUEST").expect("WASI_PANE_GUEST"));
    let workspace = Workspace::new(
        Budget::interactive(),
        |_, inputs| inputs.directories.is_empty(),
        |_| true,
    );
    let pane = workspace.open(
        program,
        Inputs {
            args: vec!["command".into(), "echo".into()],
            environment: vec![("LABEL".into(), "18 bytes written".into())],
            stdin: b"Hello, Graphshell!".to_vec(),
            ..Inputs::default()
        },
    );
    let mut hooks = desktop::hooks();
    let mut poll = hooks.frame;
    let slot = Rc::new(RefCell::new(None::<cambium_genet_winit_host::CaptureFrame>));
    let image = slot.clone();
    let done = Rc::new(std::cell::Cell::new(false));
    let written = done.clone();
    let started = Instant::now();
    let mut dispatched = false;
    let mut armed = false;
    hooks.frame = Box::new(move |ctx| {
        assert!(
            started.elapsed() < Duration::from_secs(90),
            "timed out presenting WASI pane"
        );
        poll(ctx);
        if !ctx.runner.state().busy() && !dispatched {
            assert!(
                ctx.runner.state().binding().is_some(),
                "{}",
                ctx.runner.state().notice()
            );
            assert!(ctx.runner.state().run_id().is_none());
            ctx.runner.update(graphshell_wasi_pane::Pane::run);
            dispatched = true;
        } else if !ctx.runner.state().busy() && dispatched && !armed {
            assert_eq!(ctx.runner.state().exit(), Some(&Exit::Code(0)));
            let slot = slot.clone();
            *ctx.capture = Some(Box::new(move |result| {
                *slot.borrow_mut() = Some(result.expect("presented image"));
            }));
            armed = true;
        }
        true
    });
    hooks.after_frame = Box::new(move |ctx| {
        let Some(result) = image
            .borrow_mut()
            .as_mut()
            .and_then(|capture| capture.poll())
        else {
            return;
        };
        let (_, frame) = result.expect("GPU readback");
        let file = std::fs::File::create_new(&dest).expect("new screenshot path");
        let mut encoder = png::Encoder::new(file, frame.width, frame.height);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        encoder
            .write_header()
            .unwrap()
            .write_image_data(&frame.rgba)
            .unwrap();
        written.set(true);
        *ctx.close = true;
    });
    cambium_genet_winit_host::run(desktop::window(), move |_, _, _| desktop::init(pane), hooks)
        .unwrap();
    assert!(done.get());
}
