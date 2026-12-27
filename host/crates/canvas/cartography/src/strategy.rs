use crate::projection::Projection;
use crate::request::ProjectionRequest;

pub trait LayoutStrategy {
    fn projection_id(&self) -> &'static str;

    fn project(&self, request: &ProjectionRequest<'_>) -> Projection;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::projection::ProjectionMetadata;
    use crate::request::ViewIntent;
    use crate::signals::IntelligenceSignals;

    struct NoopStrategy;

    impl LayoutStrategy for NoopStrategy {
        fn projection_id(&self) -> &'static str {
            "noop.test"
        }

        fn project(&self, _request: &ProjectionRequest<'_>) -> Projection {
            Projection {
                metadata: ProjectionMetadata {
                    strategy_id: Some(self.projection_id().to_string()),
                    settled: true,
                    faults: Vec::new(),
                    coverage: Default::default(),
                },
                ..Projection::empty()
            }
        }
    }

    #[test]
    fn noop_strategy_returns_strategy_id_in_metadata() {
        let graph = kernel::graph::Graph::new();
        let signals = IntelligenceSignals::default();
        let intent = ViewIntent::default();
        let request = ProjectionRequest {
            graph: &graph,
            signals: &signals,
            intent,
        };
        let strategy = NoopStrategy;
        let projection = strategy.project(&request);
        assert_eq!(
            projection.metadata.strategy_id.as_deref(),
            Some("noop.test")
        );
        assert!(projection.metadata.settled);
    }
}
