use super::*;
use kernel::graph::{CapturedDelta, replay_captured_deltas_onto};

pub type Check = Arc<dyn Fn(&Graph) -> Result<(), String> + Send + Sync>;

const BATCH: usize = 240 * 1024;
const STEPS_BACK: usize = 64;

pub(crate) fn split(
    base: &Graph,
    steps: Vec<CapturedDelta>,
    check: Option<&Check>,
) -> Result<Vec<Vec<CapturedDelta>>, String> {
    let sizes = steps
        .iter()
        .map(|step| chirograph::wire::encode(step).map(|bytes| bytes.len()))
        .collect::<Result<Vec<_>, _>>()
        .map_err(err)?;
    let mut batches = Vec::new();
    let mut rest = steps.as_slice();
    let mut sizes = sizes.as_slice();
    let mut graph = None;
    while sizes.iter().sum::<usize>() > BATCH && rest.len() > 1 {
        let mut total = 0;
        let fits = sizes.iter().take_while(|size| {
            total += **size;
            total <= BATCH
        });
        let fits = fits.count().clamp(1, rest.len());
        let from = graph.get_or_insert_with(|| base.clone());
        let mut cut = None;
        let back = (1..=fits).rev().take(STEPS_BACK);
        for end in back.chain(fits + 1..=rest.len().min(fits + STEPS_BACK)) {
            let mut next = from.clone();
            replay_captured_deltas_onto(&mut next, rest[..end].to_vec());
            if check.is_none_or(|check| check(&next).is_ok()) {
                cut = Some((end, next));
                break;
            }
        }
        let (end, next) = cut.ok_or("this change is too large to save in parts")?;
        batches.push(rest[..end].to_vec());
        (rest, sizes) = (&rest[end..], &sizes[end..]);
        graph = Some(next);
    }
    if !rest.is_empty() || batches.is_empty() {
        batches.push(rest.to_vec());
    }
    Ok(batches)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn steps(pages: u128, body: usize) -> Vec<CapturedDelta> {
        let pages = (1..=pages).map(|n| uuid::Uuid::from_u128(n).to_string());
        pages
            .flat_map(|id| {
                [
                    CapturedDelta::ReplayAddNodeWithIdIfMissing {
                        id: id.clone(),
                        url: format!("https://page.test/{id}"),
                        position: [0.0, 0.0],
                    },
                    CapturedDelta::ReplaySetNodeFacetById {
                        node_id: id,
                        facet: "page.text".into(),
                        value_json: format!("\"{}\"", "x".repeat(body)),
                    },
                ]
            })
            .collect()
    }

    #[test]
    fn a_large_change_is_cut_only_where_the_graph_is_whole() {
        let whole: Check = Arc::new(|graph| {
            let filled = graph.facets().iter().count();
            (graph.nodes().count() == filled)
                .then_some(())
                .ok_or_else(|| "a page has no text".into())
        });
        for body in [40_000, 90_000, 150_000] {
            let all = steps(12, body);
            let parts = split(&Graph::new(), all.clone(), Some(&whole)).unwrap();
            assert!(parts.len() > 1);
            assert_eq!(parts.concat(), all);
            let mut graph = Graph::new();
            for part in parts {
                assert!(chirograph::wire::encode(&part).unwrap().len() < BATCH + 1024);
                replay_captured_deltas_onto(&mut graph, part);
                whole(&graph).unwrap();
            }
        }
    }

    #[test]
    fn a_small_or_empty_change_stays_whole_and_one_with_no_safe_cut_is_refused() {
        let small = steps(2, 10);
        assert_eq!(split(&Graph::new(), small.clone(), None).unwrap(), [small]);
        assert_eq!(
            split(&Graph::new(), Vec::new(), None).unwrap(),
            [Vec::new()]
        );
        let never: Check = Arc::new(|_| Err("never".into()));
        assert!(split(&Graph::new(), steps(200, 9_000), Some(&never)).is_err());
    }
}
