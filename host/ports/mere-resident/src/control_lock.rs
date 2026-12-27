use std::sync::Arc;

use graphshell_door::projection::AppBrokerClient;
use ostiary::app_client::AppClientError;

use crate::resident_status::control_intent;

pub const LOCK_INTENT: &str = "djinn.resident/lock-v1";

pub type Locker = Arc<dyn Fn() -> Result<(), String> + Send + Sync>;

pub async fn request_lock(client: &mut AppBrokerClient) -> Result<(), AppClientError> {
    control_intent(client, LOCK_INTENT, Vec::new(), "lock").await
}
