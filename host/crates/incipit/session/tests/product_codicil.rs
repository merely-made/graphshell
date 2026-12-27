use kernel::graph::Graph;

#[test]
fn a_product_codicil_written_before_l7_is_refused_by_name() {
    let bytes: &[u8] = include_bytes!("fixtures/pre_p4_product_codicil_with_scene.json");
    let refused = pandect::product_codicil::decode_profiled_codicil_with::<Graph>(bytes)
        .expect_err("the old codicil is refused");
    assert_eq!(
        refused.0,
        "the imported codicil is in an old form this build does not read \
         (a predicate named by IRI text alone); it is left as it is"
    );
}
