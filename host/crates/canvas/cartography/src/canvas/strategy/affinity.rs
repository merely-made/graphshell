use super::*;

impl Canvas {
    pub fn set_content_affinity(&mut self, pairs: Option<Vec<(NodeKey, NodeKey, f32)>>) {
        self.content_affinity = pairs;
        self.content_affinity_dirty = true;
    }

    pub fn has_content_affinity(&self) -> bool {
        self.content_affinity.is_some()
    }

    pub fn set_affinity_blend(&mut self, mode: AffinityBlend) {
        if self.affinity_blend == mode {
            return;
        }
        self.affinity_blend = mode;
        self.installed_affinity_revision = None;
        self.content_affinity_dirty = true;
    }

    pub fn affinity_blend(&self) -> AffinityBlend {
        self.affinity_blend
    }

    #[cfg(test)]
    pub(crate) fn affinity_pair_count(&self) -> usize {
        self.physics.affinity_pair_count()
    }

    pub(crate) fn ensure_affinity_fresh(&mut self) {
        self.channels
            .structural_affinity(&self.graph, AFFINITY_MIN_SIMILARITY);
    }

    pub(crate) fn sync_affinity_force(&mut self) {
        if self.cluster_by_affinity {
            let revision = self.graph.structural_input_key();
            let has_content = self.content_affinity.is_some();
            let (use_structural, use_content) = match self.affinity_blend {
                AffinityBlend::StructuralOnly => (true, false),
                AffinityBlend::ContentOnly => (!has_content, has_content),
                AffinityBlend::Blend => (true, has_content),
            };
            if use_structural {
                self.ensure_affinity_fresh();
            }
            let structural_changed =
                use_structural && self.installed_affinity_revision != Some(revision);
            let content_changed = use_content && self.content_affinity_dirty;
            if self.affinity_force_installed && !structural_changed && !content_changed {
            } else {
                let structural = use_structural
                    .then(|| {
                        self.channels
                            .structural_affinity_fresh(&self.graph, AFFINITY_MIN_SIMILARITY)
                    })
                    .flatten();
                let content = use_content
                    .then(|| self.content_affinity.as_deref())
                    .flatten();
                let pairs = blend_affinity_pairs(structural, content);
                let force = (!pairs.is_empty()).then(|| AffinitySpring::new(pairs));
                self.affinity_force_installed = force.is_some();
                self.physics.set_affinity_force(force);
                self.physics.settle(SETTLE_TICKS / 2);
                self.installed_affinity_revision = use_structural.then_some(revision);
                self.content_affinity_dirty = false;
            }
        } else if self.affinity_force_installed {
            self.physics.set_affinity_force(None);
            self.physics.settle(SETTLE_TICKS / 2);
            self.affinity_force_installed = false;
            self.installed_affinity_revision = None;
            self.content_affinity_dirty = true;
        }
    }
}
