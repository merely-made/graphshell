use std::collections::BTreeMap;
use std::sync::Arc;

use kernel::graph::{Graph, GraphInputKey, NodeKey};

const NO_SITE: u32 = u32::MAX;

#[derive(Debug)]
struct Site {
    id: u32,
    pages: u32,
}

#[derive(Debug, Default)]
pub(crate) struct SiteRanks {
    read_from: Option<[GraphInputKey; 2]>,
    site_of: Vec<u32>,
    names: Vec<Arc<str>>,
    free: Vec<u32>,
    sites: BTreeMap<Arc<str>, Site>,
    rank: Vec<u32>,
    revision: u64,
}

impl SiteRanks {
    pub(crate) fn rank(&self, page: NodeKey) -> Option<u32> {
        let site = *self.site_of.get(page.index())?;
        self.rank.get(site as usize).copied()
    }

    pub(crate) fn revision(&self) -> u64 {
        self.revision
    }

    pub(crate) fn refresh(&mut self, graph: &Graph) {
        let now = [
            graph.structural_input_key(),
            graph.url_grouping_input_key(),
        ];
        if self.read_from == Some(now) {
            return;
        }
        let changed = self.read_from.replace(now).and_then(|[shape, urls]| {
            let mut pages = graph.changes_since(shape)?.pages;
            pages.extend(graph.changes_since(urls)?.pages);
            Some(pages)
        });
        let mut moved = changed.is_none();
        match changed {
            Some(pages) => {
                for page in pages {
                    moved |= self.place(graph, page);
                }
            },
            None => {
                self.site_of.clear();
                self.names.clear();
                self.free.clear();
                self.sites.clear();
                for (page, _) in graph.nodes() {
                    self.place(graph, page);
                }
            },
        }
        if moved {
            self.rank.clear();
            self.rank.resize(self.names.len(), NO_SITE);
            for (rank, site) in self.sites.values().enumerate() {
                self.rank[site.id as usize] = rank as u32;
            }
            self.revision += 1;
        }
    }

    fn place(&mut self, graph: &Graph, page: NodeKey) -> bool {
        let row = page.index();
        let held = self.site_of.get(row).filter(|site| **site != NO_SITE);
        let held = held.map(|site| Arc::clone(&self.names[*site as usize]));
        let name = graph
            .get_node(page)
            .map(|node| Graph::url_grouping_key(node.url()));
        if held.as_deref() == name {
            return false;
        }
        let left = held.is_some_and(|name| self.leave(&name));
        let (site, new) = name.map_or((NO_SITE, false), |name| self.join(name));
        if self.site_of.len() <= row {
            self.site_of.resize(row + 1, NO_SITE);
        }
        self.site_of[row] = site;
        left || new
    }

    fn leave(&mut self, name: &str) -> bool {
        let Some(site) = self.sites.get_mut(name) else {
            return false;
        };
        site.pages -= 1;
        if site.pages > 0 {
            return false;
        }
        self.free.push(site.id);
        self.sites.remove(name);
        true
    }

    fn join(&mut self, name: &str) -> (u32, bool) {
        if let Some(site) = self.sites.get_mut(name) {
            site.pages += 1;
            return (site.id, false);
        }
        let name: Arc<str> = name.into();
        let id = match self.free.pop() {
            Some(id) => {
                self.names[id as usize] = Arc::clone(&name);
                id
            },
            None => {
                self.names.push(Arc::clone(&name));
                self.names.len() as u32 - 1
            },
        };
        self.sites.insert(name, Site { id, pages: 1 });
        (id, true)
    }
}

#[cfg(test)]
mod tests {
    use euclid::default::Point2D;
    use kernel::graph::fixtures::GraphFixtures;

    use super::*;

    fn ranks(sites: &SiteRanks, pages: &[NodeKey]) -> Vec<Option<u32>> {
        pages.iter().map(|page| sites.rank(*page)).collect()
    }

    #[test]
    fn sites_rank_by_name_and_an_edit_moves_only_what_it_must() {
        let mut graph = Graph::new();
        let open = |graph: &mut Graph, url: &str| graph.add_node(url.into(), Point2D::zero());
        let first = open(&mut graph, "https://m.test/1");
        let second = open(&mut graph, "https://b.test/1");
        let third = open(&mut graph, "https://m.test/2");
        let mut sites = SiteRanks::default();
        sites.refresh(&graph);
        assert_eq!(
            ranks(&sites, &[first, second, third]),
            [Some(1), Some(0), Some(1)]
        );
        let revision = sites.revision();
        let fourth = open(&mut graph, "https://b.test/2");
        sites.refresh(&graph);
        assert_eq!((sites.rank(fourth), sites.revision()), (Some(0), revision));
        let fifth = open(&mut graph, "https://a.test/");
        sites.refresh(&graph);
        assert_eq!(
            ranks(&sites, &[first, second, third, fourth, fifth]),
            [Some(2), Some(1), Some(2), Some(1), Some(0)]
        );
        assert_eq!(sites.revision(), revision + 1);
        graph.remove_node(second);
        graph.remove_node(fourth);
        sites.refresh(&graph);
        assert_eq!(
            ranks(&sites, &[first, second, third, fifth]),
            [Some(1), None, Some(1), Some(0)]
        );
    }
}
