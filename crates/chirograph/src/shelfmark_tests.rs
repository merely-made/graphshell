use super::*;

#[test]
fn composed_shelfmark_keeps_each_input_separately_checkable() {
    let mut shelfmark = ShelfmarkV1::new("matrix");
    shelfmark.inputs.insert(
        "columns".into(),
        ShelfmarkInputV1 {
            authority: ShelfmarkAuthorityV1 {
                adapter: "mer3ly.dataset".into(),
                record: "specimen@authored".into(),
            },
            reading: "changes".into(),
            reading_parameters: None,
            arrangement: None,
            expects_generation: "22".into(),
        },
    );
    shelfmark.inputs.insert(
        "rows".into(),
        ShelfmarkInputV1 {
            authority: ShelfmarkAuthorityV1 {
                adapter: "mer3ly.dataset".into(),
                record: "live@648bf19".into(),
            },
            reading: "neighbors".into(),
            reading_parameters: Some("{\"focus\":\"mere\"}".into()),
            arrangement: None,
            expects_generation: "11".into(),
        },
    );
    shelfmark.delta.insert(
        "selection".into(),
        "{\"resolution\":\"crossfilter\"}".into(),
    );

    shelfmark.validate().expect("valid composed shelfmark");
    let wire = serde_json::to_string(&shelfmark).expect("serialize shelfmark");
    assert!(wire.find("columns").unwrap() < wire.find("rows").unwrap());
    let far_side: ShelfmarkV1 = serde_json::from_str(&wire).expect("decode shelfmark");
    assert_eq!(far_side, shelfmark);
    assert_eq!(far_side.inputs["rows"].expects_generation, "11");
    assert_eq!(far_side.inputs["columns"].expects_generation, "22");
}

#[test]
fn shelfmark_refuses_an_uncheckable_input() {
    let mut shelfmark = ShelfmarkV1::new("matrix");
    shelfmark.inputs.insert(
        "rows".into(),
        ShelfmarkInputV1 {
            authority: ShelfmarkAuthorityV1 {
                adapter: "mer3ly.dataset".into(),
                record: "live".into(),
            },
            reading: "neighbors".into(),
            reading_parameters: None,
            arrangement: None,
            expects_generation: String::new(),
        },
    );
    assert_eq!(
        shelfmark.validate(),
        Err(ShelfmarkError::InvalidInput("rows".into()))
    );
}
