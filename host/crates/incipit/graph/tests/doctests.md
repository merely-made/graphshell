```compile_fail
use kernel::graph::{Graph, ResourceEdgeKey};
fn surface_read(graph: &Graph, resource: ResourceEdgeKey) {
    graph.get_edge(resource);
}
```
