mod data;
mod frame;
mod pool;

#[cfg(feature = "gpu-nodes")]
mod gpu;

#[cfg(all(test, feature = "gpu-nodes"))]
mod gpu_tests;
#[cfg(test)]
mod tests;

pub(crate) use data::{NodeCpuData, ShownPages};
type SlotAssigner = scenery::choice::Seats<sceno::InstanceId>;
pub(crate) use pool::PoolDom;

use super::Canvas;

pub const DEFAULT_MAX_DOM_GNODES: usize = 64;

pub const DEFAULT_MIN_DOM_SIDE_PX: f32 = 12.0;

pub const DEFAULT_MIN_FACE_SIDE_PX: f32 = 8.0;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct NodeTierStats {
    pub nodes: usize,
    pub links: usize,
    pub dom_nodes: usize,
    pub uploaded_bytes: usize,
    pub rendered: bool,
    pub cpu_ms: f64,
}

#[cfg(feature = "gpu-nodes")]
#[derive(Clone, Debug)]
pub struct GpuNodeTarget {
    pub view: wgpu::TextureView,
    pub key: u64,
    pub size: [u32; 2],
    pub generation: u64,
}

#[cfg(feature = "gpu-nodes")]
#[derive(Clone)]
pub struct GpuNodeDevice {
    pub device: wgpu::Device,
    pub queue: wgpu::Queue,
}

#[cfg(feature = "gpu-nodes")]
impl GpuNodeDevice {
    pub fn lacking(handles: &netrender::WgpuHandles) -> Option<&'static str> {
        lacking(
            handles.adapter.get_downlevel_capabilities().flags,
            &handles.device.limits(),
        )
    }
}

#[cfg(feature = "gpu-nodes")]
fn lacking(flags: wgpu::DownlevelFlags, limits: &wgpu::Limits) -> Option<&'static str> {
    if !flags.contains(wgpu::DownlevelFlags::VERTEX_STORAGE) {
        Some("it cannot read stored lists while it places shapes")
    } else if limits.max_storage_buffers_per_shader_stage < gpu::STORED_LISTS {
        Some("it cannot read enough stored lists at once")
    } else {
        None
    }
}

#[cfg(feature = "gpu-nodes")]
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
    pub(crate) min_dom_side: f32,
    pub(crate) min_face_side: f32,
    pub(crate) adaptive_detail: bool,
    pub(crate) label_budget: usize,
    pub(crate) labels_all_when_few: bool,
    pub(crate) assigner: SlotAssigner,
    pub(crate) dom: Vec<PoolDom>,
    pub(crate) cpu: NodeCpuData,
    pub(crate) stats: NodeTierStats,
    #[cfg(feature = "gpu-nodes")]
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
            min_dom_side: DEFAULT_MIN_DOM_SIDE_PX,
            min_face_side: DEFAULT_MIN_FACE_SIDE_PX,
            adaptive_detail: false,
            label_budget: crate::canvas::frame::labels::DEFAULT_LABEL_BUDGET,
            labels_all_when_few: true,
            assigner: SlotAssigner::default(),
            dom: Vec::new(),
            cpu: NodeCpuData::default(),
            stats: NodeTierStats::default(),
            #[cfg(feature = "gpu-nodes")]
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
        #[cfg(feature = "gpu-nodes")]
        {
            self.enabled && self.gpu.is_some()
        }
        #[cfg(not(feature = "gpu-nodes"))]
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

    pub fn set_min_dom_side_px(&mut self, side: f32) {
        self.node_tier.min_dom_side = side.max(0.0);
    }

    pub fn min_dom_side_px(&self) -> f32 {
        self.node_tier.min_dom_side
    }

    pub fn set_min_face_side_px(&mut self, side: f32) {
        self.node_tier.min_face_side = side.max(0.0);
    }

    pub fn min_face_side_px(&self) -> f32 {
        self.node_tier.min_face_side
    }

    /// When there are more items in view than DOM seats, use just the
    /// existing body for distant items below the DOM size threshold.
    /// Focus keeps its face even below the normal icon threshold.
    /// This is a paint choice: neither the scene nor hit targets change.
    pub fn set_adaptive_detail(&mut self, on: bool) {
        self.node_tier.adaptive_detail = on;
    }

    pub fn adaptive_detail(&self) -> bool {
        self.node_tier.adaptive_detail
    }

    pub fn gpu_node_stats(&self) -> NodeTierStats {
        self.node_tier.stats
    }
}
