use std::convert::Infallible;

use insigne::document::Role;
use insigne::document::device::DeviceDocument;
use insigne::document::persona::PersonaDocument;
use personae::{DeviceKeyProvider, IdentityProvider, InMemoryDeviceKeys, PersonaId};

use super::contact::InvitationParty;

const CREATED: &str = "2026-12-09T00:00:00Z";

fn device(provider: &personae::InMemoryProvider) -> (InMemoryDeviceKeys, PersonaId) {
    let master = provider.master_keypair();
    let persona = PersonaId::for_master(&master.public_key().to_bytes());
    let seed = blake3::hash(&[b"invitation test device".as_slice(), &master.to_seed()].concat());
    (InMemoryDeviceKeys::from_seed(*seed.as_bytes()), persona)
}

fn text(object: serde_json::Map<String, serde_json::Value>) -> String {
    serde_json::Value::Object(object).to_string()
}

impl InvitationParty for personae::InMemoryProvider {
    fn documents(&self, label: &str) -> Result<(String, String), String> {
        let (keys, persona) = device(self);
        let tag = personae::device_tag(keys.device(), persona);
        let carrier = self.carrier(label)?.public_key().to_bytes();
        let signer = keys.device().keypair();
        let master = self.master_keypair();
        let listing = PersonaDocument::new(self.master_public_key().to_bytes())
            .with_device(&tag, signer.public_key().to_bytes())
            .map_err(|error| error.to_string())?;
        let persona = listing
            .sign(CREATED, |hash| Ok::<_, Infallible>(master.sign(hash).to_bytes()))
            .map_err(|error| format!("{error:?}"))?;
        let device = DeviceDocument::new(&listing, &tag)
            .and_then(|device| device.with_key(Role::Carrier, label, carrier))
            .map_err(|error| error.to_string())?
            .sign(CREATED, |hash| Ok::<_, Infallible>(signer.sign(hash).to_bytes()))
            .map_err(|error| format!("{error:?}"))?;
        Ok((text(persona), text(device)))
    }

    fn carrier(&self, label: &str) -> Result<personae::DeviceKeypair, String> {
        let (keys, persona) = device(self);
        (keys.device_carrier(persona, label.as_bytes())).map_err(|error| error.to_string())
    }
}
