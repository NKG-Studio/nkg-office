use super::{LIQUID, POPUP, TINT};
use egui::{epaint::RectShape, layers::ShapeIdx, *};
use egui_wgpu::{
    RenderState, ScreenDescriptor,
    wgpu::{self, TextureFormat, TextureView},
};

/// Register once during eframe initialization. Draw the scene in the background
/// layer before the first glass frame. All panes sample that same unoccluded scene.
pub fn enable_frost(ctx: &Context, rs: &RenderState) {
    ctx.add_plugin(Frost::new(rs));
}

struct Targets {
    size: [u32; 2],
    output_size: [u32; 2],
    scene: TextureView,
    blurred: TextureView,
    material: TextureView,
    group: wgpu::BindGroup,
    glass_group: wgpu::BindGroup,
    id: TextureId,
    popup_id: TextureId,
}

// Bounds, corner radius, liquid flag and viewport in logical points.
type Surface = [f32; 8];

struct Frost {
    rs: RenderState,
    pipeline: wgpu::RenderPipeline,
    glass: wgpu::RenderPipeline,
    surfaces: Vec<Surface>,
    instances: wgpu::Buffer,
    targets: Option<Targets>,
}
impl Frost {
    fn new(rs: &RenderState) -> Self {
        let pipeline = |source, buffers: &[Option<wgpu::VertexBufferLayout<'_>>], topology| {
            let shader = rs.device.create_shader_module(source);
            rs.device
                .create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                    label: Some("Resa glass"),
                    layout: None,
                    vertex: wgpu::VertexState {
                        module: &shader,
                        entry_point: Some("vs"),
                        buffers,
                        compilation_options: Default::default(),
                    },
                    fragment: Some(wgpu::FragmentState {
                        module: &shader,
                        entry_point: Some("fs"),
                        targets: &[Some(TextureFormat::Rgba8Unorm.into())],
                        compilation_options: Default::default(),
                    }),
                    primitive: wgpu::PrimitiveState {
                        topology,
                        ..Default::default()
                    },
                    multisample: Default::default(),
                    depth_stencil: None,
                    multiview_mask: None,
                    cache: None,
                })
        };
        let blur = pipeline(
            wgpu::include_wgsl!("frost.wgsl"),
            &[],
            wgpu::PrimitiveTopology::TriangleList,
        );
        let glass = pipeline(
            wgpu::include_wgsl!("glass.wgsl"),
            &[Some(wgpu::VertexBufferLayout {
                array_stride: size_of::<Surface>() as u64,
                step_mode: wgpu::VertexStepMode::Instance,
                attributes: &wgpu::vertex_attr_array![0 => Float32x4, 1 => Float32x4],
            })],
            wgpu::PrimitiveTopology::TriangleStrip,
        );
        Self {
            rs: rs.clone(),
            pipeline: blur,
            glass,
            surfaces: Vec::new(),
            instances: Self::instance_buffer(&rs.device, 4),
            targets: None,
        }
    }

    fn instance_buffer(device: &wgpu::Device, count: usize) -> wgpu::Buffer {
        device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("Glass surfaces"),
            size: (count * size_of::<Surface>()) as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        })
    }

    fn resize(&mut self, size: [u32; 2], output_size: [u32; 2]) {
        if self
            .targets
            .as_ref()
            .is_some_and(|t| t.size == size && t.output_size == output_size)
        {
            return;
        }
        let device = &self.rs.device;
        let surface = |format, size: [u32; 2]| {
            device
                .create_texture(&wgpu::TextureDescriptor {
                    label: Some("Frost backdrop"),
                    size: wgpu::Extent3d {
                        width: size[0],
                        height: size[1],
                        depth_or_array_layers: 1,
                    },
                    mip_level_count: 1,
                    sample_count: 1,
                    dimension: wgpu::TextureDimension::D2,
                    format,
                    usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                        | wgpu::TextureUsages::TEXTURE_BINDING,
                    view_formats: &[],
                })
                .create_view(&Default::default())
        };
        let scene = surface(self.rs.target_format, size);
        let blurred = surface(TextureFormat::Rgba8Unorm, size);
        let material = surface(TextureFormat::Rgba8Unorm, output_size);
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("Frost input"),
            layout: &self.pipeline.get_bind_group_layout(0),
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&scene),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(&sampler),
                },
            ],
        });
        let glass_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("Glass lighting"),
            layout: &self.glass.get_bind_group_layout(0),
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&blurred),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(&scene),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::Sampler(&sampler),
                },
            ],
        });
        let mut renderer = self.rs.renderer.write();
        let mut register = |view: &TextureView, previous| {
            if let Some(id) = previous {
                renderer.update_egui_texture_from_wgpu_texture(
                    device,
                    view,
                    wgpu::FilterMode::Linear,
                    id,
                );
                id
            } else {
                renderer.register_native_texture(device, view, wgpu::FilterMode::Linear)
            }
        };
        let id = register(&material, self.targets.as_ref().map(|t| t.id));
        let popup_id = register(&blurred, self.targets.as_ref().map(|t| t.popup_id));
        self.targets = Some(Targets {
            size,
            output_size,
            scene,
            blurred,
            material,
            group,
            glass_group,
            id,
            popup_id,
        });
    }
}

// Shadowed frames contain the shadow followed by the frame rectangle. Dock
// panes can be grouped under another Shape::Vec behind a single paint slot.
fn pane(shape: &Shape) -> Option<&RectShape> {
    let Shape::Vec(parts) = shape else {
        return None;
    };
    match parts.last()? {
        Shape::Rect(r) if [TINT, LIQUID, POPUP].contains(&r.fill) && r.brush.is_none() => Some(r),
        _ => None,
    }
}

#[derive(Clone, Copy)]
struct Slot {
    layer: LayerId,
    index: ShapeIdx,
    child: Option<usize>,
}

impl Plugin for Frost {
    fn debug_name(&self) -> &'static str {
        "NKG glass"
    }

    fn on_end_pass(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx();
        if ctx.will_discard() || ctx.viewport_id() != ViewportId::ROOT {
            return;
        }
        let screen = ctx.viewport_rect();
        let scale = 0.2;
        let size = [
            (screen.width() * scale).ceil() as u32,
            (screen.height() * scale).ceil() as u32,
        ];
        if size.contains(&0) {
            return;
        }
        let background = LayerId::background();
        let mut layers = vec![background];
        ctx.memory(|m| layers.extend(m.layer_ids().filter(|id| *id != background)));
        self.surfaces.clear();
        let mut panels = Vec::new();
        let mut popups = Vec::new();
        let mut end = usize::MAX;
        ctx.graphics(|g| {
            for layer in layers {
                let Some(list) = g.get(layer) else { continue };
                for (i, s) in list.all_entries().enumerate() {
                    let mut record = |frame: &RectShape, child| {
                        let slot = Slot {
                            layer,
                            index: ShapeIdx(i),
                            child,
                        };
                        if frame.fill == POPUP {
                            if layer != background {
                                popups.push(slot);
                            }
                            return;
                        }
                        if layer == background {
                            end = end.min(i);
                        }
                        let rect = frame.rect.translate(-screen.min.to_vec2());
                        self.surfaces.push([
                            rect.min.x,
                            rect.min.y,
                            rect.max.x,
                            rect.max.y,
                            frame.corner_radius.nw as f32,
                            if frame.fill == LIQUID { 1. } else { 0. },
                            screen.width(),
                            screen.height(),
                        ]);
                        panels.push(slot);
                    };
                    if let Some(frame) = pane(&s.shape) {
                        record(frame, None);
                    } else if let Shape::Vec(parts) = &s.shape {
                        for (child, part) in parts.iter().enumerate() {
                            if let Some(frame) = pane(part) {
                                record(frame, Some(child));
                            }
                        }
                    }
                }
            }
        });
        if panels.is_empty() && popups.is_empty() {
            return;
        }

        let density = ctx.pixels_per_point().min(1.5);
        let limit = self.rs.device.limits().max_texture_dimension_2d;
        let output = |extent: f32| ((extent * density).ceil() as u32).min(limit);
        self.resize(size, [output(screen.width()), output(screen.height())]);
        let bytes = bytemuck::cast_slice(&self.surfaces);
        if bytes.len() as u64 > self.instances.size() {
            self.instances =
                Self::instance_buffer(&self.rs.device, self.surfaces.len().next_power_of_two());
        }
        if !panels.is_empty() {
            self.rs.queue.write_buffer(&self.instances, 0, bytes);
            self.composite(ctx, screen, scale, end, &panels, false);
        }
        // Only a floating surface needs a second pass over the populated workspace.
        if !popups.is_empty() {
            self.composite(ctx, screen, scale, usize::MAX, &popups, true);
        }
    }
}

impl Frost {
    fn composite(
        &self,
        ctx: &Context,
        screen: Rect,
        scale: f32,
        end: usize,
        slots: &[Slot],
        popup: bool,
    ) {
        let background = LayerId::background();
        let shapes = ctx.graphics(|g| {
            g.get(background)
                .map(|list| {
                    list.all_entries()
                        .take(end)
                        .filter(|s| !matches!(s.shape, Shape::Callback(_)))
                        .cloned()
                        .collect::<Vec<_>>()
                })
                .unwrap_or_default()
        });
        if shapes.is_empty() {
            return;
        }
        let jobs = ctx.tessellate(shapes, scale);
        // Managed images are uploaded by eframe after end_pass. Never render
        // missing textures or replay custom GPU callbacks in a second pass.
        {
            let renderer = self.rs.renderer.read();
            for job in &jobs {
                let epaint::Primitive::Mesh(mesh) = &job.primitive else {
                    return;
                };
                if renderer.texture(&mesh.texture_id).is_none() {
                    if matches!(mesh.texture_id, TextureId::Managed(_)) {
                        ctx.request_repaint();
                    }
                    return;
                }
            }
        }
        let t = self.targets.as_ref().unwrap();
        let rs = &self.rs;
        let mut encoder = rs.device.create_command_encoder(&Default::default());
        let descriptor = ScreenDescriptor {
            size_in_pixels: t.size,
            pixels_per_point: scale,
        };
        let mut renderer = rs.renderer.write();
        let buffers =
            renderer.update_buffers(&rs.device, &rs.queue, &mut encoder, &jobs, &descriptor);
        let attachment = |view| {
            Some(wgpu::RenderPassColorAttachment {
                view,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                    store: wgpu::StoreOp::Store,
                },
            })
        };
        {
            let mut pass = encoder
                .begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("Glass scene"),
                    color_attachments: &[attachment(&t.scene)],
                    ..Default::default()
                })
                .forget_lifetime();
            renderer.render(&mut pass, &jobs, &descriptor);
        }
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("Glass diffusion"),
                color_attachments: &[attachment(&t.blurred)],
                ..Default::default()
            });
            pass.set_pipeline(&self.pipeline);
            pass.set_bind_group(0, &t.group, &[]);
            pass.draw(0..3, 0..1);
        }
        if !popup {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("Resa glass surfaces"),
                color_attachments: &[attachment(&t.material)],
                ..Default::default()
            });
            pass.set_pipeline(&self.glass);
            pass.set_bind_group(0, &t.glass_group, &[]);
            pass.set_vertex_buffer(0, self.instances.slice(..));
            pass.draw(0..4, 0..self.surfaces.len() as u32);
        }
        rs.queue
            .submit(buffers.into_iter().chain([encoder.finish()]));
        drop(renderer);
        ctx.graphics_mut(|g| {
            for &Slot {
                layer,
                index,
                child,
            } in slots
            {
                g.entry(layer).mutate_shape(index, |s| {
                    let shape = match (&mut s.shape, child) {
                        (Shape::Vec(parts), Some(i)) => &mut parts[i],
                        (shape, _) => shape,
                    };
                    let Some(frame) = pane(shape) else { return };
                    let rect = frame.rect;
                    let uv = Rect::from_min_max(
                        ((rect.min - screen.min) / screen.size()).to_pos2(),
                        ((rect.max - screen.min) / screen.size()).to_pos2(),
                    );
                    let glass = RectShape::filled(rect, frame.corner_radius, Color32::WHITE)
                        .with_texture(if popup { t.popup_id } else { t.id }, uv);
                    if let Shape::Vec(parts) = shape {
                        parts.insert(parts.len() - 1, Shape::Rect(glass));
                    }
                });
            }
        });
    }
}

impl Drop for Frost {
    fn drop(&mut self) {
        if let Some(targets) = &self.targets {
            let mut renderer = self.rs.renderer.write();
            renderer.free_texture(&targets.id);
            renderer.free_texture(&targets.popup_id);
        }
    }
}
