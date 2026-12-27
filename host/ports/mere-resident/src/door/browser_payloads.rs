use chirograph::{CarrierRequest, CarrierRequestBody};
use dramatis::intents::{
    CreateProfileIntentV1, DEVICE_REVOKE_INTENT, LockVaultIntentV1, PROFILE_CREATE_INTENT,
    PROFILE_SWITCH_INTENT, RevokeDeviceIntentV1, SwitchProfileIntentV1, VAULT_LOCK_INTENT,
};
use serde::Serialize;
use serde::de::DeserializeOwned;

use crate::door::identity_endpoint::{TRANSFER_ACCEPT_INTENT, TransferAcceptIntentV1};

fn typed<T: Serialize + DeserializeOwned>(json: &[u8]) -> Result<Vec<u8>, String> {
    let value: T = serde_json::from_slice(json)
        .map_err(|error| format!("the payload is not this action's JSON: {error}"))?;
    chirograph::wire::encode(&value).map_err(|error| error.to_string())
}

pub(crate) fn identity_payload(intent: &str, json: &[u8]) -> Result<Vec<u8>, String> {
    if json.is_empty() {
        return Ok(Vec::new());
    }
    match intent {
        DEVICE_REVOKE_INTENT => typed::<RevokeDeviceIntentV1>(json),
        PROFILE_SWITCH_INTENT => typed::<SwitchProfileIntentV1>(json),
        PROFILE_CREATE_INTENT => typed::<CreateProfileIntentV1>(json),
        VAULT_LOCK_INTENT => typed::<LockVaultIntentV1>(json),
        TRANSFER_ACCEPT_INTENT => typed::<TransferAcceptIntentV1>(json),
        other => Err(format!("the browser door does not carry {other}")),
    }
}

pub(crate) fn translate(request: &mut CarrierRequest) -> Result<(), String> {
    if let CarrierRequestBody::Intent(intent) = &mut request.body {
        intent.payload = identity_payload(&intent.intent, &intent.payload)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_json_identity_payload_becomes_the_cbor_of_its_type() {
        let json = br#"{"profile":"family"}"#;
        let cbor = identity_payload(PROFILE_SWITCH_INTENT, json).unwrap();
        let read: SwitchProfileIntentV1 = chirograph::wire::decode(&cbor).unwrap();
        assert_eq!(read, serde_json::from_slice::<SwitchProfileIntentV1>(json).unwrap());
        assert!(identity_payload(PROFILE_SWITCH_INTENT, br#"{"profile":7}"#).is_err());
        assert!(identity_payload("mere.session.apply", json).is_err());
        assert_eq!(identity_payload(VAULT_LOCK_INTENT, b"").unwrap(), Vec::<u8>::new());
    }
}
