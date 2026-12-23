use super::data::{Changed, NodeCpuData};
use super::{GpuNodeDevice, GpuNodeTarget};
use crate::canvas::edge_cells::{ARROW_FROM_PX, ARROW_LENGTH};
use crate::canvas::palette;
use crate::canvas::scene_paint::Camera;

const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;
const GLOBALS_BYTES: usize = 64;
const ROW_WORDS: usize = 4;

pub(crate) struct PassInput<'a> {
    pub viewport: (f32, f32),
    pub pixel_scale: f32,
    pub camera: Camera,
    pub quiet: f32,
    pub caption: [u8; 3],
    pub cpu: &'a mut NodeCpuData,
    pub key: u64,
}

pub(crate) struct PassReport {
    pub rendered: bool,
    pub uploaded_bytes: usize,
}

struct Store {
    label: &'static str,
    buffer: wgpu::Buffer,
    capacity: u64,
}

fn words_to_bytes(out: &mut Vec<u8>, words: &[u32]) {
    out.resize(words.len() * 4, 0);
    for (bytes, word) in out.chunks_exact_mut(4).zip(words) {
        bytes.copy_from_slice(&word.to_le_bytes());
    }
}

impl Store {
    fn new(device: &wgpu::Device, label: &'static str) -> Self {
        Self {
            label,
            buffer: Self::alloc(device, label, 16),
            capacity: 16,
        }
    }

    fn alloc(device: &wgpu::Device, label: &str, bytes: u64) -> wgpu::Buffer {
        device.create_buffer(&wgpu::BufferDescriptor {
            label: Some(label),
            size: bytes,
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        })
    }

    fn write(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        scratch: &mut Vec<u8>,
        words: &[u32],
    ) -> (bool, usize) {
        words_to_bytes(scratch, words);
        let need = scratch.len() as u64;
        let grew = need > self.capacity;
        if grew {
            self.capacity = need.next_power_of_two();
            self.buffer = Self::alloc(device, self.label, self.capacity);
        }
        if !scratch.is_empty() {
            queue.write_buffer(&self.buffer, 0, scratch);
        }
        (grew, scratch.len())
    }

    fn write_rows(
        &self,
        queue: &wgpu::Queue,
        scratch: &mut Vec<u8>,
        words: &[u32],
        mut rows: Vec<u32>,
    ) -> usize {
        rows.sort_unstable();
        rows.dedup();
        let mut sent = 0;
        for run in rows.chunk_by(|a, b| a + 1 == *b) {
            let from = run[0] as usize * ROW_WORDS;
            let to = (from + run.len() * ROW_WORDS).min(words.len());
            words_to_bytes(scratch, &words[from.min(to)..to]);
            if !scratch.is_empty() {
                queue.write_buffer(&self.buffer, from as u64 * 4, scratch);
            }
            sent += scratch.len();
        }
        sent
    }
}

pub(crate) struct GpuNodes {
    device: wgpu::Device,
    queue: wgpu::Queue,
    layout: wgpu::BindGroupLayout,
    node_pipeline: wgpu::RenderPipeline,
    link_pipeline: wgpu::RenderPipeline,
    arrow_pipeline: wgpu::RenderPipeline,
    globals: wgpu::Buffer,
    last_globals: [u8; GLOBALS_BYTES],
    positions: Store,
    attrs: Store,
    order: Store,
    links: Store,
    arrows: Store,
    external_positions: Option<wgpu::Buffer>,
    bind_group: Option<wgpu::BindGroup>,
    texture: Option<(wgpu::Texture, wgpu::TextureView, [u32; 2])>,
    generation: u64,
    key: u64,
    drawn: Drawn,
    scratch: Vec<u8>,
}

#[derive(Clone, Copy, Default, PartialEq)]
struct Drawn {
    bodies: u32,
    links: u32,
    arrows: u32,
}

fn storage_entry(binding: u32) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::VERTEX,
        ty: wgpu::BindingType::Buffer {
            ty: wgpu::BufferBindingType::Storage { read_only: true },
            has_dynamic_offset: false,
            min_binding_size: None,
        },
        count: None,
    }
}

impl GpuNodes {
    pub(crate) fn new(handle: GpuNodeDevice) -> Self {
        let GpuNodeDevice { device, queue } = handle;
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("cartography node tier"),
            source: wgpu::ShaderSource::Wgsl(include_str!("nodes.wgsl").into()),
        });
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("cartography node tier layout"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                storage_entry(1),
                storage_entry(2),
                storage_entry(3),
                storage_entry(4),
                storage_entry(5),
            ],
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("cartography node tier pipeline layout"),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let make = |label: &str, vs: &str, fs: &str| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(label),
                layout: Some(&pipeline_layout),
                vertex: wgpu::VertexState {
                    module: &shader,
                    entry_point: Some(vs),
                    buffers: &[],
                    compilation_options: wgpu::PipelineCompilationOptions::default(),
                },
                fragment: Some(wgpu::FragmentState {
                    module: &shader,
                    entry_point: Some(fs),
                    compilation_options: wgpu::PipelineCompilationOptions::default(),
                    targets: &[Some(wgpu::ColorTargetState {
                        format: FORMAT,
                        blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                }),
                primitive: wgpu::PrimitiveState::default(),
                depth_stencil: None,
                multisample: wgpu::MultisampleState::default(),
                multiview_mask: None,
                cache: None,
            })
        };
        let node_pipeline = make("cartography node bodies", "vs_node", "fs_node");
        let link_pipeline = make("cartography node links", "vs_link", "fs_line");
        let arrow_pipeline = make("cartography link arrows", "vs_arrow", "fs_line");
        let globals = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("cartography node tier globals"),
            size: GLOBALS_BYTES as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        Self {
            positions: Store::new(&device, "node positions"),
            attrs: Store::new(&device, "node attributes"),
            order: Store::new(&device, "node draw order"),
            links: Store::new(&device, "node links"),
            arrows: Store::new(&device, "link arrows"),
            device,
            queue,
            layout,
            node_pipeline,
            link_pipeline,
            arrow_pipeline,
            globals,
            last_globals: [0; GLOBALS_BYTES],
            external_positions: None,
            bind_group: None,
            texture: None,
            generation: 0,
            key: 0,
            drawn: Drawn::default(),
            scratch: Vec::new(),
        }
    }

    #[allow(dead_code)]
    pub(crate) fn bind_positions(&mut self, buffer: Option<wgpu::Buffer>) {
        self.external_positions = buffer;
        self.bind_group = None;
    }

    pub(crate) fn target(&self) -> Option<GpuNodeTarget> {
        let (_, view, size) = self.texture.as_ref()?;
        Some(GpuNodeTarget {
            view: view.clone(),
            key: self.key,
            size: *size,
            generation: self.generation,
        })
    }

    pub(crate) fn texture(&self) -> Option<&wgpu::Texture> {
        self.texture.as_ref().map(|(texture, _, _)| texture)
    }

    fn globals_bytes(input: &PassInput) -> [u8; GLOBALS_BYTES] {
        let cam = input.camera;
        let (sin, cos) = cam.yaw.sin_cos();
        let [r, g, b] = palette::unit(input.caption);
        let words: [f32; GLOBALS_BYTES / 4] = [
            cam.offset.0,
            cam.offset.1,
            input.viewport.0,
            input.viewport.1,
            cam.zoom,
            cam.tilt,
            sin,
            cos,
            input.pixel_scale,
            input.quiet,
            0.0,
            0.0,
            r,
            g,
            b,
            1.0,
        ];
        let mut out = [0u8; GLOBALS_BYTES];
        for (chunk, word) in out.chunks_exact_mut(4).zip(words) {
            chunk.copy_from_slice(&word.to_le_bytes());
        }
        out
    }

    fn ensure_texture(&mut self, size: [u32; 2]) -> bool {
        if self
            .texture
            .as_ref()
            .is_some_and(|(_, _, have)| *have == size)
        {
            return false;
        }
        let texture = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("cartography node tier"),
            size: wgpu::Extent3d {
                width: size[0],
                height: size[1],
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                | wgpu::TextureUsages::TEXTURE_BINDING
                | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        self.texture = Some((texture, view, size));
        true
    }

    fn upload(&mut self, cpu: &mut NodeCpuData) -> usize {
        let (device, queue, scratch) = (&self.device, &self.queue, &mut self.scratch);
        let mut sent = 0;
        let mut replaced = false;
        let mut whole = |store: &mut Store, words: &[u32]| {
            let (grew, bytes) = store.write(device, queue, scratch, words);
            replaced |= grew;
            sent += bytes;
        };
        if std::mem::take(&mut cpu.positions_changed) && self.external_positions.is_none() {
            whole(&mut self.positions, &cpu.positions);
        }
        if std::mem::take(&mut cpu.order_changed) {
            whole(&mut self.order, &cpu.order);
        }
        if std::mem::take(&mut cpu.links_changed) {
            whole(&mut self.links, &cpu.links);
            whole(&mut self.arrows, &cpu.arrows);
        }
        let rows = match std::mem::take(&mut cpu.attrs_changed) {
            Changed::Nothing => Vec::new(),
            Changed::Rows(rows) => rows,
            Changed::All => {
                whole(&mut self.attrs, &cpu.attrs);
                Vec::new()
            },
        };
        sent += self.attrs.write_rows(queue, scratch, &cpu.attrs, rows);
        if replaced {
            self.bind_group = None;
        }
        sent
    }

    pub(crate) fn render(&mut self, input: PassInput) -> PassReport {
        let max = self.device.limits().max_texture_dimension_2d as f32;
        let size = [
            (input.viewport.0 * input.pixel_scale).round().clamp(1.0, max) as u32,
            (input.viewport.1 * input.pixel_scale).round().clamp(1.0, max) as u32,
        ];
        let mut stale = self.ensure_texture(size) || self.key != input.key;
        self.key = input.key;
        let globals = Self::globals_bytes(&input);
        let cpu = input.cpu;
        let mut uploaded = self.upload(cpu);
        stale |= uploaded > 0;
        if globals != self.last_globals {
            self.queue.write_buffer(&self.globals, 0, &globals);
            self.last_globals = globals;
            stale = true;
            uploaded += GLOBALS_BYTES;
        }
        let drawn = Drawn {
            bodies: cpu.order.len() as u32,
            links: (cpu.links.len() / ROW_WORDS) as u32,
            arrows: if ARROW_LENGTH * input.camera.zoom >= ARROW_FROM_PX {
                cpu.arrows.len() as u32
            } else {
                0
            },
        };
        stale |= drawn != self.drawn;
        self.drawn = drawn;
        if !stale {
            return PassReport {
                rendered: false,
                uploaded_bytes: 0,
            };
        }
        let group = self.bind_group.get_or_insert_with(|| {
            let positions = self
                .external_positions
                .as_ref()
                .unwrap_or(&self.positions.buffer);
            fn entry(binding: u32, buffer: &wgpu::Buffer) -> wgpu::BindGroupEntry<'_> {
                wgpu::BindGroupEntry {
                    binding,
                    resource: buffer.as_entire_binding(),
                }
            }
            self.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("cartography node tier bind group"),
                layout: &self.layout,
                entries: &[
                    entry(0, &self.globals),
                    entry(1, positions),
                    entry(2, &self.attrs.buffer),
                    entry(3, &self.order.buffer),
                    entry(4, &self.links.buffer),
                    entry(5, &self.arrows.buffer),
                ],
            })
        });
        let (_, view, _) = self.texture.as_ref().expect("texture ensured above");
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("cartography node tier"),
            });
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("cartography node tier"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_bind_group(0, &*group, &[]);
            for (pipeline, vertices, count) in [
                (&self.link_pipeline, 6, drawn.links),
                (&self.arrow_pipeline, 12, drawn.arrows),
                (&self.node_pipeline, 6, drawn.bodies),
            ] {
                if count > 0 {
                    pass.set_pipeline(pipeline);
                    pass.draw(0..vertices, 0..count);
                }
            }
        }
        self.queue.submit([encoder.finish()]);
        self.generation += 1;
        PassReport {
            rendered: true,
            uploaded_bytes: uploaded,
        }
    }
}
