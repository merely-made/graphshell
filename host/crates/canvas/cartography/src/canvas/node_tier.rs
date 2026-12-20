mod data;
mod frame;
mod lod;
mod pool;

#[cfg(feature = "gpu")]
mod gpu;

#[cfg(all(test, feature = "gpu"))]
mod gpu_tests;
#[cfg(test)]
mod tests;

pub(crate) use data::NodeCpuData;
pub(crate) use lod::{Candidate, SlotAssigner, select_dom};
pub(crate) use pool::{DomMode, PoolDom};

use super::Canvas;

pub const DEFAULT_MAX_DOM_GNODES: usize = 64;

pub const DOM_MIN_SIDE_PX: f32 = 12.0;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct NodeTierStats {
    pub nodes: usize,
    pub links: usize,
    pub dom_nodes: usize,
    pub uploaded_bytes: usize,
    pub rendered: bool,
    pub cpu_ms: f64,
}

#[cfg(feature = "gpu")]
#[derive(Clone, Debug)]
pub struct GpuNodeTarget {
    pub view: wgpu::TextureView,
    pub key: u64,
    pub size: [u32; 2],
    pub generation: u64,
}

#[cfg(feature = "gpu")]
#[derive(Clone)]
pub struct GpuNodeDevice {
    pub device: wgpu::Device,
    pub queue: wgpu::Queue,
}

#[cfg(feature = "gpu")]
pub fn gpu_node_device_for(handles: &netrender::WgpuHandles) -> GpuNodeDevice {
    GpuNodeDevice {
        device: handles.device.clone(),
        queue: handles.queue.clone(),
    }
}

pub(crate) struct NodeTier {
    pub(crate) enabled: bool,
    pub(crate) producer_key: u64,
    pub(crate) pixel_scale: f32,
    pub(crate) max_dom: usize,
    pub(crate) label_budget: usize,
    pub(crate) assigner: SlotAssigner,
    pub(crate) dom: Vec<PoolDom>,
    pub(crate) mode: DomMode,
    pub(crate) cpu: NodeCpuData,
    pub(crate) stats: NodeTierStats,
    #[cfg(feature = "gpu")]
    pub(crate) gpu: Option<gpu::GpuNodes>,
    #[cfg(test)]
    pub(crate) forced: bool,
}

impl NodeTier {
    pub(crate) fn new() -> Self {
        Self {
            enabled: false,
            producer_key: 0,
            pixel_scale: 1.0,
            max_dom: DEFAULT_MAX_DOM_GNODES,
            label_budget: crate::canvas::frame::labels::DEFAULT_LABEL_BUDGET,
            assigner: SlotAssigner::default(),
            dom: Vec::new(),
            mode: DomMode::Full,
            cpu: NodeCpuData::default(),
            stats: NodeTierStats::default(),
            #[cfg(feature = "gpu")]
            gpu: None,
            #[cfg(test)]
            forced: false,
        }
    }

    pub(crate) fn active(&self) -> bool {
        #[cfg(test)]
        if self.forced {
            return true;
        }
        #[cfg(feature = "gpu")]
        {
            self.enabled && self.gpu.is_some()
        }
        #[cfg(not(feature = "gpu"))]
        {
            false
        }
    }
}

impl Canvas {
    pub fn set_gpu_node_tier(&mut self, on: bool) {
        self.node_tier.enabled = on;
    }

    pub fn gpu_node_tier_active(&self) -> bool {
        !self.render_gnodes_as_dom && self.node_tier.active()
    }

    pub fn set_gpu_node_target(&mut self, key: u64, pixel_scale: f32) {
        self.node_tier.producer_key = key;
        self.node_tier.pixel_scale = if pixel_scale.is_finite() && pixel_scale > 0.0 {
            pixel_scale
        } else {
            1.0
        };
    }

    pub fn set_max_dom_gnodes(&mut self, max: usize) {
        self.node_tier.max_dom = max.max(1);
    }

    pub fn max_dom_gnodes(&self) -> usize {
        self.node_tier.max_dom
    }

    pub fn gpu_node_stats(&self) -> NodeTierStats {
        self.node_tier.stats
    }
}
