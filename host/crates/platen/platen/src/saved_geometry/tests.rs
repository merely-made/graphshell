use super::*;

#[derive(Serialize, Deserialize)]
struct Record {
    #[serde(with = "super")]
    geometry: Option<TreeGeometry>,
}

fn entries(depth: usize) -> Vec<Entry> {
    let splits = (0..depth).map(|_| Entry::Split {
        axis: Axis::Column,
        shares: vec![0.5, 0.5],
    });
    let leaves = (0..=depth).map(|n| Entry::Stack {
        members: vec![Uuid::from_u128(n as u128 + 1)],
        active: 0,
    });
    splits.chain(leaves).collect()
}

#[test]
fn invalid_preorder_cannot_allocate_a_recursive_tree() {
    let stack = || Entry::Stack {
        members: vec![Uuid::from_u128(1)],
        active: 0,
    };
    let split = |shares| Entry::Split {
        axis: Axis::Row,
        shares,
    };
    for invalid in [
        vec![],
        vec![stack(), stack()],
        vec![split(vec![0.5, 0.5]), stack()],
        vec![split(vec![1.]), stack()],
        vec![split(vec![0.5, 0.5]), stack(), stack()],
        vec![split(vec![0., 1.]), stack(), stack()],
        vec![Entry::Stack {
            members: Vec::new(),
            active: 0,
        }],
        vec![Entry::Stack {
            members: vec![Uuid::from_u128(1)],
            active: 1,
        }],
        entries(FormeLimits::MAX_DEPTH + 1),
        entries(8192),
    ] {
        let encoded = serde_json::json!({"geometry":Stored::Preorder(invalid)});
        assert!(serde_json::from_value::<Record>(encoded).is_err());
    }
}

#[test]
fn compact_and_nested_records_roundtrip_at_boundaries() {
    for depth in [
        0,
        MAX_NESTED_SPLITS,
        MAX_NESTED_SPLITS + 1,
        32,
        FormeLimits::MAX_DEPTH,
    ] {
        let original = Record {
            geometry: Some(decode(entries(depth)).unwrap()),
        };
        let bytes = serde_json::to_string(&original).unwrap();
        assert_eq!(bytes.contains("Preorder"), depth > MAX_NESTED_SPLITS);
        let restored: Record = serde_json::from_str(&bytes).unwrap();
        assert_eq!(serde_json::to_string(&restored).unwrap(), bytes);
    }
    for invalid in [
        FormeLimits {
            depth: FormeLimits::MAX_DEPTH + 1,
            ..FormeLimits::default()
        },
        FormeLimits {
            members: 0,
            ..FormeLimits::default()
        },
        FormeLimits {
            remembered_ids: 1,
            ..FormeLimits::default()
        },
    ] {
        assert!(invalid.validate_config().is_err());
    }
}
