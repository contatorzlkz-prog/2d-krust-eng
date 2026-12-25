//! WGPU renderer for offscreen capture and native window presentation.

use std::collections::HashMap;
use std::sync::mpsc;

use bytemuck::{Pod, Zeroable};
use wgpu::util::DeviceExt;

use crate::{Camera2D, FrameSize, RenderBatch, RenderError, Renderer, SpriteDraw};
use krust_math::Vec2;

const MAX_CAPTURE_BYTES: u64 = 256 * 1024 * 1024;

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct GpuVertex {
    position: [f32; 2],
    uv: [f32; 2],
    tint: [f32; 4],
}

struct GpuTexture {
    _texture: wgpu::Texture,
    bind_group: wgpu::BindGroup,
}

pub struct CapturedFrame {
    pub size: FrameSize,
    /// Top-to-bottom, tightly packed RGBA8 pixels.
    pub pixels: Vec<u8>,
}

struct SurfaceState {
    surface: wgpu::Surface<'static>,
    config: wgpu::SurfaceConfiguration,
}

pub struct WgpuRenderer {
    _instance: wgpu::Instance,
    surface: Option<SurfaceState>,
    target_format: wgpu::TextureFormat,
    device: wgpu::Device,
    queue: wgpu::Queue,
    pipeline: wgpu::RenderPipeline,
    texture_layout: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
    textures: HashMap<u64, GpuTexture>,
    target: wgpu::Texture,
    target_view: wgpu::TextureView,
    size: FrameSize,
    camera: Camera2D,
    batches: Vec<RenderBatch>,
    frame_open: bool,
    rendered: bool,
}

impl WgpuRenderer {
    pub fn new_blocking(size: FrameSize) -> Result<Self, RenderError> {
        pollster::block_on(Self::new(size))
    }

    pub async fn new(size: FrameSize) -> Result<Self, RenderError> {
        Self::new_internal(size, wgpu::Instance::default(), None).await
    }

    /// Creates a renderer that presents frames to a native window surface.
    pub async fn new_for_surface(
        instance: wgpu::Instance,
        surface: wgpu::Surface<'static>,
        size: FrameSize,
    ) -> Result<Self, RenderError> {
        Self::new_internal(size, instance, Some(surface)).await
    }

    async fn new_internal(
        size: FrameSize,
        instance: wgpu::Instance,
        surface: Option<wgpu::Surface<'static>>,
    ) -> Result<Self, RenderError> {
        validate_size(size)?;
        let adapter = instance
            .request_adapter(&wgpu::RequestAdapterOptions {
                power_preference: wgpu::PowerPreference::LowPower,
                compatible_surface: surface.as_ref(),
                force_fallback_adapter: false,
            })
            .await
            .ok_or_else(|| RenderError::Backend("no compatible wgpu adapter found".into()))?;

        let (device, queue) = adapter
            .request_device(
                &wgpu::DeviceDescriptor {
                    label: Some("Krust 2D device"),
                    required_features: wgpu::Features::empty(),
                    required_limits: wgpu::Limits::downlevel_defaults(),
                },
                None,
            )
            .await
            .map_err(|error| RenderError::Backend(error.to_string()))?;

        let surface = if let Some(surface) = surface {
            let capabilities = surface.get_capabilities(&adapter);
            let format = capabilities
                .formats
                .iter()
                .copied()
                .find(|format| *format == wgpu::TextureFormat::Rgba8Unorm)
                .or_else(|| capabilities.formats.first().copied())
                .ok_or_else(|| {
                    RenderError::Backend("surface exposes no supported formats".into())
                })?;
            let alpha_mode = capabilities
                .alpha_modes
                .first()
                .copied()
                .ok_or_else(|| RenderError::Backend("surface exposes no alpha modes".into()))?;
            let config = wgpu::SurfaceConfiguration {
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
                format,
                width: size.width,
                height: size.height,
                present_mode: wgpu::PresentMode::Fifo,
                alpha_mode,
                view_formats: vec![],
                desired_maximum_frame_latency: 2,
            };
            surface.configure(&device, &config);
            Some(SurfaceState { surface, config })
        } else {
            None
        };
        let target_format = surface
            .as_ref()
            .map_or(wgpu::TextureFormat::Rgba8Unorm, |state| state.config.format);

        let texture_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("Krust sprite texture layout"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("Krust nearest sampler"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Nearest,
            min_filter: wgpu::FilterMode::Nearest,
            mipmap_filter: wgpu::FilterMode::Nearest,
            ..Default::default()
        });
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("Krust 2D sprite shader"),
            source: wgpu::ShaderSource::Wgsl(SHADER.into()),
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("Krust 2D pipeline layout"),
            bind_group_layouts: &[&texture_layout],
            push_constant_ranges: &[],
        });
        let attributes = wgpu::vertex_attr_array![
            0 => Float32x2,
            1 => Float32x2,
            2 => Float32x4
        ];
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("Krust 2D sprite pipeline"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: "vs_main",
                buffers: &[wgpu::VertexBufferLayout {
                    array_stride: std::mem::size_of::<GpuVertex>() as wgpu::BufferAddress,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &attributes,
                }],
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: "fs_main",
                targets: &[Some(wgpu::ColorTargetState {
                    format: target_format,
                    blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                ..Default::default()
            },
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview: None,
        });

        let (target, target_view) = create_target(&device, size, target_format);
        let mut renderer = Self {
            _instance: instance,
            surface,
            target_format,
            device,
            queue,
            pipeline,
            texture_layout,
            sampler,
            textures: HashMap::new(),
            target,
            target_view,
            size,
            camera: Camera2D::new(Vec2::new(size.width as f32, size.height as f32)),
            batches: Vec::new(),
            frame_open: false,
            rendered: false,
        };
        renderer.register_texture_rgba8(0, 1, 1, &[255, 255, 255, 255])?;
        Ok(renderer)
    }

    pub fn set_camera(&mut self, camera: Camera2D) {
        self.camera = camera;
    }

    /// Exposes the device for native editor integrations sharing this renderer.
    pub fn device(&self) -> &wgpu::Device {
        &self.device
    }

    /// Exposes the queue for native editor integrations sharing this renderer.
    pub fn queue(&self) -> &wgpu::Queue {
        &self.queue
    }

    /// Returns the format used by the active output surface.
    pub fn output_format(&self) -> wgpu::TextureFormat {
        self.target_format
    }

    /// Ends the current frame after allowing a UI renderer to draw over the game frame.
    ///
    /// The callback records its commands into the same encoder and may return additional
    /// command buffers produced by the UI backend.
    pub fn end_frame_with_overlay<F>(&mut self, overlay: F) -> Result<(), RenderError>
    where
        F: FnOnce(
            &wgpu::Device,
            &wgpu::Queue,
            &wgpu::TextureView,
            &mut wgpu::CommandEncoder,
        ) -> Result<Vec<wgpu::CommandBuffer>, String>,
    {
        if !self.frame_open {
            return Err(RenderError::Backend("begin_frame was not called".into()));
        }
        let result = self.render_with_overlay(overlay);
        self.frame_open = false;
        result
    }

    pub fn register_texture_rgba8(
        &mut self,
        id: u64,
        width: u32,
        height: u32,
        pixels: &[u8],
    ) -> Result<(), RenderError> {
        if width == 0 || height == 0 {
            return Err(RenderError::Backend(
                "texture dimensions must be positive".into(),
            ));
        }
        let expected = u64::from(width)
            .checked_mul(u64::from(height))
            .and_then(|value| value.checked_mul(4))
            .ok_or_else(|| RenderError::Backend("texture dimensions overflow".into()))?;
        if expected > MAX_CAPTURE_BYTES || pixels.len() as u64 != expected {
            return Err(RenderError::Backend(
                "invalid RGBA8 texture byte length".into(),
            ));
        }

        let texture = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("Krust sprite texture"),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        self.queue.write_texture(
            wgpu::ImageCopyTexture {
                texture: &texture,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            pixels,
            wgpu::ImageDataLayout {
                offset: 0,
                bytes_per_row: Some(width * 4),
                rows_per_image: Some(height),
            },
            wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
        );
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        let bind_group = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("Krust sprite texture bind group"),
            layout: &self.texture_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(&self.sampler),
                },
            ],
        });
        self.textures.insert(
            id,
            GpuTexture {
                _texture: texture,
                bind_group,
            },
        );
        Ok(())
    }

    pub fn capture_rgba8(&self) -> Result<CapturedFrame, RenderError> {
        if !self.rendered {
            return Err(RenderError::Backend(
                "no rendered frame is available".into(),
            ));
        }
        let unpadded_bytes_per_row = self.size.width * 4;
        let alignment = wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
        let padded_bytes_per_row = unpadded_bytes_per_row
            .div_ceil(alignment)
            .checked_mul(alignment)
            .ok_or_else(|| RenderError::Backend("capture row size overflow".into()))?;
        let buffer_size = u64::from(padded_bytes_per_row)
            .checked_mul(u64::from(self.size.height))
            .ok_or_else(|| RenderError::Backend("capture size overflow".into()))?;
        if buffer_size > MAX_CAPTURE_BYTES {
            return Err(RenderError::Backend("capture exceeds 256 MiB limit".into()));
        }

        let buffer = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("Krust viewport capture buffer"),
            size: buffer_size,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("Krust viewport capture encoder"),
            });
        encoder.copy_texture_to_buffer(
            wgpu::ImageCopyTexture {
                texture: &self.target,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            wgpu::ImageCopyBuffer {
                buffer: &buffer,
                layout: wgpu::ImageDataLayout {
                    offset: 0,
                    bytes_per_row: Some(padded_bytes_per_row),
                    rows_per_image: Some(self.size.height),
                },
            },
            wgpu::Extent3d {
                width: self.size.width,
                height: self.size.height,
                depth_or_array_layers: 1,
            },
        );
        self.queue.submit(Some(encoder.finish()));

        let slice = buffer.slice(..);
        let (sender, receiver) = mpsc::channel();
        slice.map_async(wgpu::MapMode::Read, move |result| {
            let _ = sender.send(result);
        });
        self.device.poll(wgpu::Maintain::Wait);
        receiver
            .recv()
            .map_err(|error| RenderError::Backend(error.to_string()))?
            .map_err(|error| RenderError::Backend(error.to_string()))?;

        let mapped = slice.get_mapped_range();
        let mut pixels =
            vec![0; (u64::from(unpadded_bytes_per_row) * u64::from(self.size.height)) as usize];
        for row in 0..self.size.height as usize {
            let source_start = row * padded_bytes_per_row as usize;
            let target_start = row * unpadded_bytes_per_row as usize;
            pixels[target_start..target_start + unpadded_bytes_per_row as usize].copy_from_slice(
                &mapped[source_start..source_start + unpadded_bytes_per_row as usize],
            );
        }
        drop(mapped);
        buffer.unmap();
        match self.target_format {
            wgpu::TextureFormat::Rgba8Unorm | wgpu::TextureFormat::Rgba8UnormSrgb => {}
            wgpu::TextureFormat::Bgra8Unorm | wgpu::TextureFormat::Bgra8UnormSrgb => {
                for pixel in pixels.as_chunks_mut::<4>().0 {
                    pixel.swap(0, 2);
                }
            }
            _ => {
                return Err(RenderError::Backend(
                    "viewport capture requires an RGBA8-compatible surface format".into(),
                ));
            }
        }
        Ok(CapturedFrame {
            size: self.size,
            pixels,
        })
    }

    fn resize(&mut self, size: FrameSize) -> Result<(), RenderError> {
        validate_size(size)?;
        if self.size != size {
            let (target, view) = create_target(&self.device, size, self.target_format);
            self.target = target;
            self.target_view = view;
            if let Some(surface) = &mut self.surface {
                surface.config.width = size.width;
                surface.config.height = size.height;
                surface.surface.configure(&self.device, &surface.config);
            }
            self.size = size;
            self.camera.viewport = Vec2::new(size.width as f32, size.height as f32);
            self.rendered = false;
        }
        Ok(())
    }

    fn render(&mut self) -> Result<(), RenderError> {
        self.render_with_overlay(|_, _, _, _| Ok(Vec::new()))
    }

    fn render_with_overlay<F>(&mut self, overlay: F) -> Result<(), RenderError>
    where
        F: FnOnce(
            &wgpu::Device,
            &wgpu::Queue,
            &wgpu::TextureView,
            &mut wgpu::CommandEncoder,
        ) -> Result<Vec<wgpu::CommandBuffer>, String>,
    {
        let mut draw_calls = Vec::with_capacity(self.batches.len());
        for batch in &self.batches {
            if !self.textures.contains_key(&batch.texture) {
                return Err(RenderError::Backend(format!(
                    "texture {} is not registered",
                    batch.texture
                )));
            }
            let (vertices, indices) = build_geometry(&batch.sprites, self.camera, self.size)?;
            if indices.is_empty() {
                continue;
            }
            let vertex_buffer = self
                .device
                .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                    label: Some("Krust sprite vertices"),
                    contents: bytemuck::cast_slice(&vertices),
                    usage: wgpu::BufferUsages::VERTEX,
                });
            let index_buffer = self
                .device
                .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                    label: Some("Krust sprite indices"),
                    contents: bytemuck::cast_slice(&indices),
                    usage: wgpu::BufferUsages::INDEX,
                });
            draw_calls.push((
                batch.texture,
                vertex_buffer,
                index_buffer,
                indices.len() as u32,
            ));
        }

        let surface_frame = if let Some(surface) = &mut self.surface {
            let frame = match surface.surface.get_current_texture() {
                Ok(frame) => frame,
                Err(wgpu::SurfaceError::Lost | wgpu::SurfaceError::Outdated) => {
                    surface.surface.configure(&self.device, &surface.config);
                    surface
                        .surface
                        .get_current_texture()
                        .map_err(|error| RenderError::Backend(error.to_string()))?
                }
                Err(error) => return Err(RenderError::Backend(error.to_string())),
            };
            Some(frame)
        } else {
            None
        };
        let surface_view = surface_frame.as_ref().map(|frame| {
            frame
                .texture
                .create_view(&wgpu::TextureViewDescriptor::default())
        });
        let output_view = surface_view.as_ref().unwrap_or(&self.target_view);

        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("Krust 2D frame encoder"),
            });
        if surface_view.is_some() {
            let mut capture_pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("Krust offscreen viewport capture pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &self.target_view,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color {
                            r: 0.075,
                            g: 0.085,
                            b: 0.105,
                            a: 1.0,
                        }),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                occlusion_query_set: None,
                timestamp_writes: None,
            });
            capture_pass.set_pipeline(&self.pipeline);
            for (texture_id, vertex_buffer, index_buffer, index_count) in &draw_calls {
                let texture = self.textures.get(texture_id).ok_or_else(|| {
                    RenderError::Backend(format!("texture {texture_id} is not registered"))
                })?;
                capture_pass.set_bind_group(0, &texture.bind_group, &[]);
                capture_pass.set_vertex_buffer(0, vertex_buffer.slice(..));
                capture_pass.set_index_buffer(index_buffer.slice(..), wgpu::IndexFormat::Uint32);
                capture_pass.draw_indexed(0..*index_count, 0, 0..1);
            }
        }

        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("Krust 2D sprite pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: output_view,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color {
                            r: 0.075,
                            g: 0.085,
                            b: 0.105,
                            a: 1.0,
                        }),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                occlusion_query_set: None,
                timestamp_writes: None,
            });
            pass.set_pipeline(&self.pipeline);
            for (texture_id, vertex_buffer, index_buffer, index_count) in &draw_calls {
                let texture = self.textures.get(texture_id).ok_or_else(|| {
                    RenderError::Backend(format!("texture {texture_id} is not registered"))
                })?;
                pass.set_bind_group(0, &texture.bind_group, &[]);
                pass.set_vertex_buffer(0, vertex_buffer.slice(..));
                pass.set_index_buffer(index_buffer.slice(..), wgpu::IndexFormat::Uint32);
                pass.draw_indexed(0..*index_count, 0, 0..1);
            }
        }
        let overlay_commands = overlay(&self.device, &self.queue, output_view, &mut encoder)
            .map_err(|error| RenderError::Backend(format!("overlay renderer: {error}")))?;
        self.queue
            .submit(std::iter::once(encoder.finish()).chain(overlay_commands));
        if let Some(frame) = surface_frame {
            frame.present();
        }
        self.rendered = true;
        Ok(())
    }
}

impl Renderer for WgpuRenderer {
    fn begin_frame(&mut self, size: FrameSize) -> Result<(), RenderError> {
        self.resize(size)?;
        self.batches.clear();
        self.frame_open = true;
        Ok(())
    }

    fn submit(&mut self, batches: &[RenderBatch]) -> Result<(), RenderError> {
        if !self.frame_open {
            return Err(RenderError::Backend("begin_frame was not called".into()));
        }
        self.batches.extend_from_slice(batches);
        Ok(())
    }

    fn end_frame(&mut self) -> Result<(), RenderError> {
        if !self.frame_open {
            return Err(RenderError::Backend("begin_frame was not called".into()));
        }
        let result = self.render();
        self.frame_open = false;
        result
    }
}

fn validate_size(size: FrameSize) -> Result<(), RenderError> {
    if size.width == 0 || size.height == 0 {
        return Err(RenderError::InvalidFrameSize);
    }
    let bytes = u64::from(size.width)
        .checked_mul(u64::from(size.height))
        .and_then(|value| value.checked_mul(4))
        .ok_or_else(|| RenderError::Backend("frame dimensions overflow".into()))?;
    if bytes > MAX_CAPTURE_BYTES {
        return Err(RenderError::Backend("frame exceeds 256 MiB limit".into()));
    }
    Ok(())
}

fn create_target(
    device: &wgpu::Device,
    size: FrameSize,
    format: wgpu::TextureFormat,
) -> (wgpu::Texture, wgpu::TextureView) {
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("Krust offscreen viewport"),
        size: wgpu::Extent3d {
            width: size.width,
            height: size.height,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    });
    let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
    (texture, view)
}

fn build_geometry(
    sprites: &[SpriteDraw],
    camera: Camera2D,
    size: FrameSize,
) -> Result<(Vec<GpuVertex>, Vec<u32>), RenderError> {
    let mut vertices = Vec::with_capacity(sprites.len().saturating_mul(4));
    let mut indices = Vec::with_capacity(sprites.len().saturating_mul(6));
    for sprite in sprites {
        if !sprite.position.is_finite()
            || !sprite.size.is_finite()
            || !sprite.rotation_radians.is_finite()
            || !sprite.source.min.is_finite()
            || !sprite.source.size.is_finite()
            || !sprite.tint.r.is_finite()
            || !sprite.tint.g.is_finite()
            || !sprite.tint.b.is_finite()
            || !sprite.tint.a.is_finite()
        {
            return Err(RenderError::Backend(
                "sprite contains non-finite values".into(),
            ));
        }
        if sprite.size.x <= 0.0 || sprite.size.y <= 0.0 {
            continue;
        }
        let base = u32::try_from(vertices.len())
            .map_err(|_| RenderError::Backend("too many sprite vertices".into()))?;
        let half = sprite.size * 0.5;
        let sin = sprite.rotation_radians.sin();
        let cos = sprite.rotation_radians.cos();
        let corners = [
            Vec2::new(-half.x, -half.y),
            Vec2::new(half.x, -half.y),
            Vec2::new(half.x, half.y),
            Vec2::new(-half.x, half.y),
        ];
        let uvs = [
            sprite.source.min,
            Vec2::new(
                sprite.source.min.x + sprite.source.size.x,
                sprite.source.min.y,
            ),
            Vec2::new(
                sprite.source.min.x + sprite.source.size.x,
                sprite.source.min.y + sprite.source.size.y,
            ),
            Vec2::new(
                sprite.source.min.x,
                sprite.source.min.y + sprite.source.size.y,
            ),
        ];
        let center = sprite.position + half;
        for (corner, uv) in corners.into_iter().zip(uvs) {
            let rotated = Vec2::new(
                corner.x * cos - corner.y * sin,
                corner.x * sin + corner.y * cos,
            );
            let screen = camera.world_to_screen(center + rotated);
            let ndc = [
                screen.x / size.width as f32 * 2.0 - 1.0,
                1.0 - screen.y / size.height as f32 * 2.0,
            ];
            vertices.push(GpuVertex {
                position: ndc,
                uv: [uv.x, uv.y],
                tint: [sprite.tint.r, sprite.tint.g, sprite.tint.b, sprite.tint.a],
            });
        }
        indices.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
    }
    Ok((vertices, indices))
}

const SHADER: &str = r#"
struct VertexInput {
    @location(0) position: vec2<f32>,
    @location(1) uv: vec2<f32>,
    @location(2) tint: vec4<f32>,
};

struct VertexOutput {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) tint: vec4<f32>,
};

@group(0) @binding(0) var sprite_texture: texture_2d<f32>;
@group(0) @binding(1) var sprite_sampler: sampler;

@vertex
fn vs_main(input: VertexInput) -> VertexOutput {
    var output: VertexOutput;
    output.position = vec4<f32>(input.position, 0.0, 1.0);
    output.uv = input.uv;
    output.tint = input.tint;
    return output;
}

@fragment
fn fs_main(input: VertexOutput) -> @location(0) vec4<f32> {
    return textureSample(sprite_texture, sprite_sampler, input.uv) * input.tint;
}
"#;

#[cfg(test)]
mod geometry_tests {
    use super::*;
    use crate::Color;

    fn sprite() -> SpriteDraw {
        SpriteDraw {
            texture: 1,
            position: Vec2::new(10.0, 20.0),
            size: Vec2::new(20.0, 10.0),
            rotation_radians: 0.0,
            source: krust_math::Rect::new(Vec2::new(0.25, 0.5), Vec2::new(0.5, 0.25)),
            tint: Color::WHITE,
            layer: 0,
            z_index: 0,
            insertion_order: 0,
        }
    }

    #[test]
    fn geometry_maps_top_left_sprite_to_expected_ndc_and_uv() {
        let camera = Camera2D::new(Vec2::new(100.0, 100.0));
        let (vertices, indices) = build_geometry(
            &[sprite()],
            camera,
            FrameSize {
                width: 100,
                height: 100,
            },
        )
        .expect("geometry");
        assert_eq!(vertices.len(), 4);
        assert_eq!(indices, vec![0, 1, 2, 0, 2, 3]);
        let expected_positions = [[0.2, -0.4], [0.6, -0.4], [0.6, -0.6], [0.2, -0.6]];
        for (vertex, expected) in vertices.iter().zip(expected_positions) {
            assert!((vertex.position[0] - expected[0]).abs() < 1e-5);
            assert!((vertex.position[1] - expected[1]).abs() < 1e-5);
        }
        assert_eq!(vertices[0].uv, [0.25, 0.5]);
        assert_eq!(vertices[1].uv, [0.75, 0.5]);
        assert_eq!(vertices[2].uv, [0.75, 0.75]);
        assert_eq!(vertices[3].uv, [0.25, 0.75]);
    }

    #[test]
    fn geometry_applies_camera_zoom_and_sprite_rotation() {
        let mut camera = Camera2D::new(Vec2::new(100.0, 100.0));
        camera.position = Vec2::new(10.0, 20.0);
        camera.zoom = Vec2::new(2.0, 2.0);
        let mut draw = sprite();
        draw.rotation_radians = std::f32::consts::FRAC_PI_2;
        let (vertices, _) = build_geometry(
            &[draw],
            camera,
            FrameSize {
                width: 100,
                height: 100,
            },
        )
        .expect("geometry");
        assert!((vertices[0].position[0] - 0.6).abs() < 1e-5);
        assert!((vertices[0].position[1] - 0.2).abs() < 1e-5);
    }

    #[test]
    fn geometry_rejects_non_finite_sprite_values() {
        let mut draw = sprite();
        draw.position.x = f32::NAN;
        let result = build_geometry(
            &[draw],
            Camera2D::new(Vec2::new(100.0, 100.0)),
            FrameSize {
                width: 100,
                height: 100,
            },
        );
        assert!(
            matches!(result, Err(RenderError::Backend(message)) if message.contains("non-finite"))
        );
    }

    #[test]
    fn geometry_skips_non_positive_sprite_sizes() {
        let mut draw = sprite();
        draw.size.x = 0.0;
        let (vertices, indices) = build_geometry(
            &[draw],
            Camera2D::new(Vec2::new(100.0, 100.0)),
            FrameSize {
                width: 100,
                height: 100,
            },
        )
        .expect("empty geometry");
        assert!(vertices.is_empty());
        assert!(indices.is_empty());
    }
}
