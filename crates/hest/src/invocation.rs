use crate::EffectClass;

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Invocation {
    pub id: String,
    pub schema_id: String,
    pub arguments: Vec<u8>,
    pub effect: EffectClass,
}

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Outcome {
    Done,
    Refused { reason: String },
    Stale,
}

impl crate::menu::Command {
    pub fn invocation(&self, schema_id: impl Into<String>, arguments: Vec<u8>) -> Invocation {
        Invocation {
            id: self.id.clone(),
            schema_id: schema_id.into(),
            arguments,
            effect: self.effect,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn invocation_preserves_opaque_bytes_and_declared_effect() {
        let command =
            crate::menu::Command::new("host:write", "Write", "host", EffectClass::DomainTruth);
        let invocation = command.invocation("host.write/v1", vec![0, 255, 128]);
        let encoded = serde_json::to_vec(&invocation).unwrap();
        assert_eq!(
            serde_json::from_slice::<Invocation>(&encoded).unwrap(),
            invocation
        );
        assert_eq!(invocation.id, command.id);
        assert_eq!(invocation.effect, command.effect);
    }

    #[test]
    fn terminal_outcomes_round_trip_without_an_admission_success_variant() {
        for outcome in [
            Outcome::Done,
            Outcome::Refused {
                reason: "confirmation required".into(),
            },
            Outcome::Stale,
        ] {
            let encoded = serde_json::to_vec(&outcome).unwrap();
            assert_eq!(
                serde_json::from_slice::<Outcome>(&encoded).unwrap(),
                outcome
            );
        }
    }
}
