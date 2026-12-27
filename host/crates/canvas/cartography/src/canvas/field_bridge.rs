use std::collections::HashMap;
use std::hash::Hash;

use fieldbook::field::FieldId;
use fieldbook::field_ast::ScalarField;
use numen::FieldProjection;

use esp::embed::VectorIndex;
use esp::embed::provider::SimilarityMetric;

pub fn build_query_similarity_field<K>(
    query: &[f32],
    index: &VectorIndex<K>,
    node_positions: &HashMap<K, (f32, f32)>,
    sigma: f32,
) -> ScalarField
where
    K: Hash + Eq + Clone,
{
    let metric = index.metric();
    let scores = index
        .iter()
        .map(|(key, vec)| (key.clone(), raw_score(metric, query, vec)));
    build_similarity_field_from_scores(scores, metric, node_positions, sigma)
}

pub fn build_similarity_field_from_scores<K>(
    scores: impl IntoIterator<Item = (K, f32)>,
    metric: SimilarityMetric,
    node_positions: &HashMap<K, (f32, f32)>,
    sigma: f32,
) -> ScalarField
where
    K: Hash + Eq + Clone,
{
    let mut field = ScalarField::Const(0.0);
    for (key, raw) in scores {
        let Some(&(x, y)) = node_positions.get(&key) else {
            continue;
        };
        let weight = if metric.higher_is_better() { raw } else { -raw };
        let term = ScalarField::Scale(Box::new(ScalarField::gaussian_at(x, y, sigma)), weight);
        field = ScalarField::Add(Box::new(field), Box::new(term));
    }
    field
}

pub fn register_query_similarity_field<K>(
    projection: &mut FieldProjection,
    name: &str,
    query: &[f32],
    index: &VectorIndex<K>,
    node_positions: &HashMap<K, (f32, f32)>,
    sigma: f32,
) -> FieldId
where
    K: Hash + Eq + Clone,
{
    let field = build_query_similarity_field(query, index, node_positions, sigma);
    projection.add_scalar(name, field)
}

pub fn register_similarity_field_from_scores<K>(
    projection: &mut FieldProjection,
    name: &str,
    scores: impl IntoIterator<Item = (K, f32)>,
    metric: SimilarityMetric,
    node_positions: &HashMap<K, (f32, f32)>,
    sigma: f32,
) -> FieldId
where
    K: Hash + Eq + Clone,
{
    let field = build_similarity_field_from_scores(scores, metric, node_positions, sigma);
    projection.add_scalar(name, field)
}

fn raw_score(metric: SimilarityMetric, a: &[f32], b: &[f32]) -> f32 {
    match metric {
        SimilarityMetric::Cosine => cosine(a, b),
        SimilarityMetric::DotProduct => dot(a, b),
        SimilarityMetric::Euclidean => euclidean(a, b),
    }
}

fn dot(a: &[f32], b: &[f32]) -> f32 {
    a.iter().zip(b.iter()).map(|(x, y)| x * y).sum()
}

fn cosine(a: &[f32], b: &[f32]) -> f32 {
    let na: f32 = a.iter().map(|x| x * x).sum::<f32>().sqrt();
    let nb: f32 = b.iter().map(|x| x * x).sum::<f32>().sqrt();
    if na <= f32::EPSILON || nb <= f32::EPSILON {
        return 0.0;
    }
    dot(a, b) / (na * nb)
}

fn euclidean(a: &[f32], b: &[f32]) -> f32 {
    a.iter()
        .zip(b.iter())
        .map(|(x, y)| (x - y).powi(2))
        .sum::<f32>()
        .sqrt()
}

#[cfg(test)]
mod tests {
    use super::*;
    use esp::embed::StubEmbeddingProvider;
    use esp::embed::provider::EmbeddingProvider;
    use numen::{FieldRegistry, eval_scalar};

    fn approx(a: f32, b: f32, eps: f32) -> bool {
        (a - b).abs() < eps
    }

    fn populate(
        provider: &StubEmbeddingProvider,
        nodes: &[(u32, &str, (f32, f32))],
    ) -> (VectorIndex<u32>, HashMap<u32, (f32, f32)>) {
        let mut index = VectorIndex::<u32>::new(provider.dimensions(), provider.metric());
        let mut positions = HashMap::new();
        for (id, text, pos) in nodes {
            let v = provider.embed_one(text).unwrap();
            index.insert(*id, v).unwrap();
            positions.insert(*id, *pos);
        }
        (index, positions)
    }

    #[test]
    fn empty_index_yields_zero_field() {
        let index = VectorIndex::<u32>::new(8, SimilarityMetric::Cosine);
        let positions = HashMap::new();
        let registry = FieldRegistry::new();
        let field = build_query_similarity_field(&[1.0; 8], &index, &positions, 50.0);
        let v = eval_scalar(&field, &registry, 100.0, 200.0, 0.0);
        assert!(approx(v, 0.0, 1.0e-6));
    }

    #[test]
    fn peak_lies_at_matching_node_position() {
        let provider = StubEmbeddingProvider::new(32).unwrap();
        let nodes = [
            (1, "rust async", (100.0, 100.0)),
            (2, "python typing", (500.0, 500.0)),
            (3, "haskell monads", (-200.0, 300.0)),
        ];
        let (index, positions) = populate(&provider, &nodes);
        let registry = FieldRegistry::new();

        let query = provider.embed_one("rust async").unwrap();
        let field = build_query_similarity_field(&query, &index, &positions, 80.0);

        let at_one = eval_scalar(&field, &registry, 100.0, 100.0, 0.0);
        let at_two = eval_scalar(&field, &registry, 500.0, 500.0, 0.0);
        let at_three = eval_scalar(&field, &registry, -200.0, 300.0, 0.0);

        assert!(at_one > at_two);
        assert!(at_one > at_three);
        assert!(at_one > 0.9);
    }

    #[test]
    fn missing_node_position_skipped() {
        let provider = StubEmbeddingProvider::new(16).unwrap();
        let mut index = VectorIndex::<u32>::new(provider.dimensions(), provider.metric());
        index.insert(1, provider.embed_one("a").unwrap()).unwrap();
        index.insert(2, provider.embed_one("b").unwrap()).unwrap();
        let mut positions = HashMap::new();
        positions.insert(1, (50.0, 50.0));

        let registry = FieldRegistry::new();
        let query = provider.embed_one("a").unwrap();
        let field = build_query_similarity_field(&query, &index, &positions, 30.0);

        let v = eval_scalar(&field, &registry, 9999.0, 9999.0, 0.0);
        assert!(approx(v, 0.0, 1.0e-3));
    }

    #[test]
    fn register_returns_id_and_inserts_field() {
        let provider = StubEmbeddingProvider::new(16).unwrap();
        let nodes = [(1, "a", (0.0, 0.0)), (2, "b", (100.0, 0.0))];
        let (index, positions) = populate(&provider, &nodes);

        let mut projection = FieldProjection::new();
        let query = provider.embed_one("a").unwrap();
        let id = register_query_similarity_field(
            &mut projection,
            "focus_similarity",
            &query,
            &index,
            &positions,
            50.0,
        );

        assert_eq!(projection.registry.lookup("focus_similarity"), Some(id));
        assert!(projection.registry.get(id).is_some());
    }

    #[test]
    fn euclidean_metric_negates_to_attract_close_nodes() {
        let mut index = VectorIndex::<u32>::new(2, SimilarityMetric::Euclidean);
        index.insert(1, vec![0.0, 0.0]).unwrap();
        index.insert(2, vec![10.0, 0.0]).unwrap();
        let mut positions = HashMap::new();
        positions.insert(1, (0.0, 0.0));
        positions.insert(2, (200.0, 0.0));
        let registry = FieldRegistry::new();
        let query = vec![0.0, 0.0];
        let field = build_query_similarity_field(&query, &index, &positions, 80.0);
        let at_one = eval_scalar(&field, &registry, 0.0, 0.0, 0.0);
        let at_two = eval_scalar(&field, &registry, 200.0, 0.0, 0.0);
        assert!(at_one > at_two);
    }
}
