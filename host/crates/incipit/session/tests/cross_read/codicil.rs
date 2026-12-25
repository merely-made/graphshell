use super::*;
use eidetic::ManifestId;

fn manifest(value: &Value) -> ManifestId {
    serde_json::from_value(value.clone()).unwrap()
}

#[test]
fn kernel_written_codicils_are_refused_by_name() {
    use incipit_session::graph_codicil as incipit;
    pollster::block_on(async {
        let mut store = store("codicil/input.bin").await;
        let kernel = expected("codicil");
        let mut listed: Vec<String> = incipit::list_graph_codicils(&mut store)
            .await
            .unwrap()
            .into_iter()
            .map(|m| m.id.to_string())
            .collect();
        listed.sort();
        assert_eq!(json!(listed), kernel["listed"]);

        let other = manifest(&kernel["other"]);
        let reads = kernel["reads"].as_array().unwrap();
        assert_eq!(reads.len(), 3);
        for read in reads {
            let id = manifest(&read["id"]);
            if id == other {
                let opened = incipit::open_codicil_as_session(&mut store, id).await;
                assert!(
                    opened.unwrap().is_some(),
                    "a codicil with no relation opens"
                );
                continue;
            }
            let refusal = format!(
                "codicil {id} is in an old form this build does not read \
                 (a predicate named by IRI text alone); it is left as it is"
            );
            let loaded = incipit::load_profiled_graph_codicil_sealed(&mut store, None, id).await;
            assert_eq!(
                loaded.err().map(|error| error.message),
                Some(refusal.clone())
            );
            let opened = incipit::open_codicil_as_session(&mut store, id).await;
            assert_eq!(opened.err().map(|error| error.message), Some(refusal));
        }
    });
}
