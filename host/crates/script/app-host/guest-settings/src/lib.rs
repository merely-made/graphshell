wit_bindgen::generate!({
    path: ["../../wit", "wit"],
    world: "mere:settings-test/settings-participant",
    generate_all,
    generate_unused_types: true,
});

use mere::script::settings as imported;
use settings_wit::bindings::{
    Cross, Failure as WireFailure, SettingsSnapshot as WireSnapshot, WriteOutcome as WireOutcome,
    WriteRequest,
};
use settings_wit::{SettingsCalls, testkit};

settings_wit::cross_settings!(mere::script::settings);

struct Imports;

impl SettingsCalls for Imports {
    fn snapshot(&mut self, reference: String) -> Result<Result<WireSnapshot, WireFailure>, String> {
        Ok(imported::snapshot(&reference).cross())
    }
    fn write(&mut self, request: WriteRequest) -> Result<WireOutcome, String> {
        Ok(imported::write(&request.cross()).cross())
    }
}

struct Component;

impl Guest for Component {
    fn activate() {}
    fn on_event(kind: String, _payload: String) {
        if kind == "run" {
            for entry in testkit::run(&mut Imports) {
                mere::script::log::log(&testkit::log_line(&entry));
            }
        }
    }
    fn deactivate() {}
    fn echo_snapshot(value: imported::SettingsSnapshot) -> imported::SettingsSnapshot {
        value
    }
    fn echo_outcome(value: imported::WriteOutcome) -> imported::WriteOutcome {
        value
    }
    fn echo_failure(value: imported::Failure) -> imported::Failure {
        value
    }
}

export!(Component);
