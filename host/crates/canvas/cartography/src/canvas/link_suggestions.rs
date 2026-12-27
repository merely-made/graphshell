use std::collections::{BTreeMap, HashMap, HashSet};

use kernel::geometry::PortablePoint;
use kernel::graph::NodeKey;

use euclid::default::Point2D;
use kernel::graph::apply::{self as graph_apply, GraphDelta, apply_graph_delta};
use mere::model::RelationSelector;
use mere::profile::core::{self as core_pack, ids};

use super::Canvas;
use super::build::hyperlink;

pub const LINK_SOURCE: &str = "links";
const SEED_RADIUS: f32 = 90.0;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KeptLink {
    pub member: uuid::Uuid,
    pub url: String,
    pub origin: Option<uuid::Uuid>,
}

pub(crate) struct LinkOffer {
    pub(crate) member: uuid::Uuid,
    url: String,
    pages: Vec<uuid::Uuid>,
}

#[derive(Clone, Debug)]
struct Derived {
    url: String,
    kept: bool,
}

#[derive(Clone, Debug, Default)]
pub(crate) struct LinkSuggestions {
    offers: Vec<(uuid::Uuid, String)>,
    pages: std::collections::BTreeSet<uuid::Uuid>,
    derived: BTreeMap<uuid::Uuid, Derived>,
    kept: Vec<KeptLink>,
}

impl LinkSuggestions {
    pub(crate) fn is_derived(&self, member: uuid::Uuid) -> bool {
        self.derived.contains_key(&member)
    }
}

fn link_member(url: &str) -> uuid::Uuid {
    let hash = |salt: u64| {
        url.bytes().fold(0xcbf2_9ce4_8422_2325 ^ salt, |h, b| {
            (h ^ u64::from(b)).wrapping_mul(0x0000_0100_0000_01b3)
        })
    };
    let mut bytes = [0; 16];
    bytes[..8].copy_from_slice(&hash(0x6d65_7265).to_be_bytes());
    bytes[8..].copy_from_slice(&hash(0x6c69_6e6b).to_be_bytes());
    uuid::Builder::from_custom_bytes(bytes).into_uuid()
}

impl Canvas {
    pub fn offer_page_links(&mut self, page: uuid::Uuid, links: impl IntoIterator<Item = String>) {
        self.grammar.links.pages.insert(page);
        let held = self.held_urls();
        let mut fresh: Vec<(uuid::Uuid, String)> = Vec::new();
        for url in links {
            if !held.contains(&url) && !fresh.iter().any(|(_, u)| *u == url) {
                fresh.push((page, url));
            }
        }
        let offers = &mut self.grammar.links.offers;
        let before: Vec<_> = offers.iter().filter(|(p, _)| *p == page).cloned().collect();
        if before == fresh {
            return;
        }
        offers.retain(|(p, _)| *p != page);
        offers.extend(fresh);
        self.admit_suggestions();
    }

    pub fn has_offered_links(&self, page: uuid::Uuid) -> bool {
        self.grammar.links.pages.contains(&page)
    }

    pub fn is_derived_member(&self, member: uuid::Uuid) -> bool {
        self.grammar.links.is_derived(member)
    }

    pub fn derived_members(&self) -> Vec<uuid::Uuid> {
        self.grammar.links.derived.keys().copied().collect()
    }

    pub fn take_kept_links(&mut self) -> Vec<KeptLink> {
        std::mem::take(&mut self.grammar.links.kept)
    }

    fn held_urls(&self) -> HashSet<String> {
        self.graph
            .nodes()
            .filter(|(_, node)| !self.grammar.links.is_derived(node.id))
            .map(|(_, node)| node.url().to_string())
            .collect()
    }

    pub(crate) fn prune_derived(&mut self) {
        let graph = &self.graph;
        self.grammar
            .links
            .derived
            .retain(|id, _| graph.get_node_key_by_id(*id).is_some());
    }

    pub(crate) fn link_candidates(&self) -> Vec<LinkOffer> {
        let held = self.held_urls();
        let links = &self.grammar.links;
        let kept: HashSet<&str> = links
            .derived
            .values()
            .filter(|d| d.kept)
            .map(|d| d.url.as_str())
            .collect();
        let mut index: HashMap<&str, usize> = HashMap::new();
        let mut out: Vec<LinkOffer> = Vec::new();
        for (page, url) in &links.offers {
            if held.contains(url)
                || kept.contains(url.as_str())
                || self.graph.get_node_key_by_id(*page).is_none()
            {
                continue;
            }
            let at = *index.entry(url).or_insert_with(|| {
                out.push(LinkOffer {
                    member: link_member(url),
                    url: url.clone(),
                    pages: Vec::new(),
                });
                out.len() - 1
            });
            if !out[at].pages.contains(page) {
                out[at].pages.push(*page);
            }
        }
        out
    }

    pub(crate) fn sync_link_members(&mut self, offers: &[LinkOffer], admitted: &[uuid::Uuid]) {
        let admitted: HashSet<uuid::Uuid> = admitted.iter().copied().collect();
        let offers: Vec<&LinkOffer> = offers
            .iter()
            .filter(|offer| admitted.contains(&offer.member))
            .collect();
        let live: HashSet<uuid::Uuid> = offers.iter().map(|offer| offer.member).collect();
        let stale: Vec<uuid::Uuid> = self
            .grammar
            .links
            .derived
            .iter()
            .filter(|(id, d)| !d.kept && !live.contains(*id))
            .map(|(id, _)| *id)
            .collect();
        let mut changed = !stale.is_empty();
        for id in stale {
            if let Some(key) = self.graph.get_node_key_by_id(id) {
                let _ = apply_graph_delta(&mut self.graph, GraphDelta::RemoveNode { key });
            }
            self.grammar.links.derived.remove(&id);
        }
        let mut seeds = Vec::new();
        for offer in offers {
            let pages: Vec<NodeKey> = offer
                .pages
                .iter()
                .filter_map(|page| self.graph.get_node_key_by_id(*page))
                .collect();
            let Some(first) = pages.first().copied() else {
                continue;
            };
            let key = match self.graph.get_node_key_by_id(offer.member) {
                Some(key) if self.grammar.links.is_derived(offer.member) => key,
                _ => {
                    let (key, at) = self.mint_link(offer, first);
                    seeds.push((key, at));
                    changed = true;
                    key
                },
            };
            changed |= self.sync_link_relations(key, &pages);
        }
        if changed {
            self.reconcile_derived();
            for (key, at) in &seeds {
                self.view.set_position(*key, *at);
            }
            self.physics.seed(seeds);
        }
    }

    fn mint_link(&mut self, offer: &LinkOffer, first: NodeKey) -> (NodeKey, Point2D<f32>) {
        let center = self
            .view
            .position_of(first)
            .map_or(sceno::Vec2::ZERO, |p| sceno::Vec2::new(p.x, p.y));
        let at = scenograph::seed::identity_seed(&offer.url, center, SEED_RADIUS);
        let key = graph_apply::add_node(
            &mut self.graph,
            Some(offer.member),
            offer.url.clone(),
            PortablePoint::new(at.x, at.y),
        );
        let derived = Derived {
            url: offer.url.clone(),
            kept: false,
        };
        self.grammar.links.derived.insert(offer.member, derived);
        (key, Point2D::new(at.x, at.y))
    }

    fn sync_link_relations(&mut self, member: NodeKey, pages: &[NodeKey]) -> bool {
        let mut holders = self.link_holders(member);
        let mut changed = false;
        for page in pages {
            if !holders.contains(page) {
                changed |=
                    graph_apply::assert_relation(&mut self.graph, *page, member, hyperlink())
                        .is_some();
            }
        }
        holders.retain(|holder| !pages.contains(holder));
        for holder in holders {
            let offered = self
                .graph
                .get_node(holder)
                .is_some_and(|node| self.grammar.links.pages.contains(&node.id));
            if offered {
                let selector = RelationSelector::predicate(core_pack::iri(ids::REL_HYPERLINK));
                let _ = apply_graph_delta(
                    &mut self.graph,
                    GraphDelta::RetractRelations {
                        from: holder,
                        to: member,
                        selector,
                    },
                );
                changed = true;
            }
        }
        changed
    }

    fn link_holders(&self, member: NodeKey) -> Vec<NodeKey> {
        let hyperlink = RelationSelector::predicate(core_pack::iri(ids::REL_HYPERLINK));
        self.graph
            .projected_incoming_relations(member)
            .filter(|(_, _, payload)| payload.has_relation(&hyperlink))
            .map(|(from, _, _)| from)
            .collect()
    }

    pub(crate) fn tend_link_suggestions(&mut self) {
        let selected: Vec<NodeKey> = self.selected.iter().copied().collect();
        let mut kept_any = false;
        for key in selected {
            let Some(id) = self.graph.get_node(key).map(|node| node.id) else {
                continue;
            };
            let url = match self.grammar.links.derived.get(&id) {
                Some(derived) if !derived.kept => derived.url.clone(),
                _ => continue,
            };
            let origin = self.link_origin(key);
            if let Some(derived) = self.grammar.links.derived.get_mut(&id) {
                derived.kept = true;
            }
            self.grammar.links.offers.retain(|(_, u)| *u != url);
            self.grammar.links.kept.push(KeptLink {
                member: id,
                url,
                origin,
            });
            kept_any = true;
        }
        let graph = &self.graph;
        let lost = self
            .grammar
            .links
            .derived
            .keys()
            .any(|id| graph.get_node_key_by_id(*id).is_none());
        if kept_any || lost {
            self.admit_suggestions();
        }
    }

    fn link_origin(&self, member: NodeKey) -> Option<uuid::Uuid> {
        self.link_holders(member)
            .into_iter()
            .filter_map(|page| self.graph.get_node(page).map(|node| node.id))
            .min()
    }
}
