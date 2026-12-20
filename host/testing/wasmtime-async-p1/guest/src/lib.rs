wit_bindgen::generate!({
    path: "../wit",
    world: "async-probe",
});

use crate::probe::suspend::host_io::fetch;

struct Component;

impl Guest for Component {
    fn run(input: String) -> String {
        let a = fetch(&format!("{input}-A"));
        let b = fetch(&format!("{input}-B"));
        format!("guest run({input}): got [{a}] then [{b}]")
    }
}

export!(Component);
