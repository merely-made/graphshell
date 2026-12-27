use super::*;

impl Graph {
    pub(crate) fn get_edge_mut(&mut self, key: EdgeKey) -> Option<&mut SurfaceEdge> {
        self.note_relation_handles(RelationKey::Surface(key));
        self.inner.edge_mut(key).map(|v| &mut **v)
    }

    pub fn get_edge(&self, key: EdgeKey) -> Option<&SurfaceEdge> {
        self.inner.edge(key).map(|v| &**v)
    }

    pub fn find_edge_key(&self, from: NodeKey, to: NodeKey) -> Option<EdgeKey> {
        self.inner.inner().find_edge(from, to)
    }

    pub fn edges_between_undirected(
        &self,
        a: NodeKey,
        b: NodeKey,
    ) -> impl Iterator<Item = (EdgeKey, &SurfaceEdge)> + '_ {
        use petgraph::visit::EdgeRef;
        let inner = self.inner.inner();
        let forward = inner.edges_connecting(a, b);
        let backward = inner.edges_connecting(b, a).filter(move |_| a != b);
        forward
            .chain(backward)
            .map(|edge| (edge.id(), &**edge.weight()))
    }
}
