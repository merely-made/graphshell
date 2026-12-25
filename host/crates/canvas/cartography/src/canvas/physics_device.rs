pub use seiche::gpu::PhysicsDevice;
use seiche::{LaggedStats, Physics};

use super::Canvas;

pub fn physics_device_for(handles: &netrender::WgpuHandles) -> PhysicsDevice {
    PhysicsDevice::from_wgpu(
        handles.instance.clone(),
        handles.adapter.clone(),
        handles.device.clone(),
        handles.queue.clone(),
    )
}

pub(crate) fn install(physics: &mut Physics, device: Option<&PhysicsDevice>) {
    match device {
        Some(device) => physics.set_lagged_repulsion(
            Some(Box::new(device.repulsion())),
            device.threshold(),
            device.max_stale_steps(),
        ),
        None => physics.set_lagged_repulsion(None, 0, 1),
    }
}

impl Canvas {
    pub fn set_physics_device(&mut self, device: Option<PhysicsDevice>) {
        install(&mut self.physics, device.as_ref());
        self.physics_device = device;
    }

    pub fn physics_device(&self) -> Option<&PhysicsDevice> {
        self.physics_device.as_ref()
    }

    pub fn repulsion_stats(&self) -> Option<LaggedStats> {
        self.physics.repulsion_stats()
    }
}
