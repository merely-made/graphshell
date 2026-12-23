use std::sync::Arc;

use mere_records::keyed::{Merging, Records};
use serde_json::{Value, json};

use crate::test_support::SyntheticMere;
use crate::{Kept, OtherDevices, RecordDomain, RecordMere, Side};

#[derive(Clone)]
struct Plain;

impl Merging for Plain {
    fn validate(&self, _: &Records) -> Result<(), String> {
        Ok(())
    }
}

type Device = Kept<SyntheticMere, Plain>;

fn open(mere: &SyntheticMere, mark: Option<&[u8]>) -> Device {
    Kept::open(mere.clone(), Plain, mark).unwrap()
}

fn set(device: &Device, key: &str, value: Value) {
    device
        .save(|records| {
            records.0.insert(key.into(), value);
            Ok(())
        })
        .unwrap();
}

fn met(ours: (&str, &str), theirs: (&str, &str)) -> (SyntheticMere, Device) {
    let mere = SyntheticMere::default();
    set(&open(&mere, None), "name", json!("Base"));
    let base = mere.head();
    let (here, there) = mere.part();
    let device = open(&here, None);
    set(&device, ours.0, json!(ours.1));
    set(&open(&there, None), theirs.0, json!(theirs.1));
    here.meet(&there, vec![base]);
    (here, device)
}

#[test]
fn separate_changes_arrive_and_leave_one_version_after_a_save() {
    let (mere, device) = met(("ours", "one"), ("theirs", "two"));
    assert!(device.waiting().unwrap());
    let mut reloads = 0;
    device
        .admit(&mut || {
            reloads += 1;
            Ok(())
        })
        .unwrap();
    assert_eq!(reloads, 1);
    assert_eq!(device.difference(), None);
    assert_eq!(device.shown().0.len(), 3);
    set(&device, "ours", json!("three"));
    assert_eq!(mere.versions()[0].heads.len(), 1);
    assert_eq!(mere.head(), device.shown());
}

#[test]
fn one_record_changed_twice_waits_for_a_choice() {
    for (side, wanted) in [(Side::This, "Mine"), (Side::Other, "Yours")] {
        let (mere, device) = met(("name", "Mine"), ("name", "Yours"));
        device.admit(&mut || Ok(())).unwrap();
        assert!(device.difference().unwrap().contains("name"));
        assert_eq!(device.shown().0["name"], json!("Mine"));
        set(&device, "more", json!(1));
        assert_eq!(mere.versions()[0].heads.len(), 2);
        device.choose(side, &mut || Ok(())).unwrap();
        assert_eq!(device.difference(), None);
        assert_eq!(mere.versions()[0].heads.len(), 1);
        assert_eq!(mere.head().0["name"], json!(wanted));
    }
}

#[test]
fn a_reopened_device_stands_on_its_own_version() {
    let (mere, device) = met(("name", "Mine"), ("name", "Yours"));
    let again = open(&mere, Some(&device.mark()));
    assert_eq!(again.shown().0["name"], json!("Mine"));
}

#[test]
fn a_failed_reload_leaves_the_change_waiting() {
    let (_, device) = met(("ours", "one"), ("theirs", "two"));
    let before = device.shown();
    assert!(device.admit(&mut || Err("busy".into())).is_err());
    assert_eq!(device.shown(), before);
    assert!(device.waiting().unwrap());
}

#[test]
fn bodies_come_back_by_reference() {
    let mere = SyntheticMere::default();
    let reference = mere.store(vec![1, 2]).unwrap();
    assert_eq!(mere.body(reference).unwrap(), [1, 2]);
}

#[test]
fn a_part_of_the_domain_keeps_and_discards_only_its_own_lines() {
    let whole = SyntheticMere::default().only("", Arc::new(|_| true));
    let named = |name: &'static str| {
        let select = move |records: &Records| records.0.get("name") == Some(&json!(name));
        whole.only(name, Arc::new(select))
    };
    for name in ["One", "Two"] {
        set(&open(&named(name), None), "name", json!(name));
    }
    set(&open(&named("One"), None), "more", json!(1));
    assert_eq!(whole.versions().len(), 2);
    assert_eq!(named("One").head().0.len(), 2);
    assert_eq!(named("Two").head().0.len(), 1);
    named("One").discard().unwrap();
    assert_eq!(whole.versions().len(), 1);
    assert_eq!(whole.head(), named("Two").head());
}
