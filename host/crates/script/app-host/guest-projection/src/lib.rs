wit_bindgen::generate!({
    path: ["../../wit", "wit"],
    world: "mere:projection-test/projection-consumer",
    generate_all,
    generate_unused_types: true,
});

use graphshell_endpoint::wit::{WitCarrier, testkit};
use mere::script::projection_session as ps;

graphshell_endpoint::cross_session_values!(mere::script);
graphshell_endpoint::import_session!(Imports, mere::script);

struct Component;

impl Guest for Component {
    async fn run() -> Vec<(String, String)> {
        testkit::run(&mut WitCarrier::new(Imports))
    }
    fn echo_failure(value: ps::Failure) -> ps::Failure {
        value
    }
    fn echo_notice(value: Option<ps::Notice>) -> Option<ps::Notice> {
        value
    }
}

export!(Component);
