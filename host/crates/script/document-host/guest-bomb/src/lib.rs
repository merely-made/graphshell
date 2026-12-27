wit_bindgen::generate!({
    path: "../../wit",
    world: "document-core",
});

struct Bomb;

impl Guest for Bomb {
    fn activate() {}

    fn deactivate() {}

    async fn handle_event(ev: Event) -> Result<ApplyBatch, TurnError> {
        match ev.kind.as_str() {
            "loop" => {
                #[allow(clippy::empty_loop)]
                loop {
                    core::hint::spin_loop();
                }
            }
            "grow" => {
                let mut sink: Vec<Vec<u8>> = Vec::new();
                loop {
                    sink.push(vec![0u8; 8 * 1024 * 1024]);
                    core::hint::black_box(sink.len());
                }
            }
            _ => Ok(ApplyBatch { expected_revision: 0, changes: Vec::new() }),
        }
    }
}

export!(Bomb);
