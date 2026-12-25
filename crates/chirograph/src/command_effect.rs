use crate::IntentEffect;
use hest::EffectClass;

impl From<EffectClass> for IntentEffect {
    fn from(effect: EffectClass) -> Self {
        match effect {
            EffectClass::Curation => Self::Curation,
            EffectClass::DomainTruth => Self::DomainTruth,
            EffectClass::ExternalEffect => Self::ExternalEffect,
        }
    }
}

impl From<IntentEffect> for EffectClass {
    fn from(effect: IntentEffect) -> Self {
        match effect {
            IntentEffect::Curation => Self::Curation,
            IntentEffect::DomainTruth => Self::DomainTruth,
            IntentEffect::ExternalEffect => Self::ExternalEffect,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_effect_round_trips_without_changing_the_wire_representation() {
        for effect in [
            EffectClass::Curation,
            EffectClass::DomainTruth,
            EffectClass::ExternalEffect,
        ] {
            let wire = IntentEffect::from(effect);
            assert_eq!(EffectClass::from(wire), effect);
            assert_eq!(
                crate::wire::encode(&wire).unwrap(),
                crate::wire::encode(&effect).unwrap()
            );
        }
    }
}
