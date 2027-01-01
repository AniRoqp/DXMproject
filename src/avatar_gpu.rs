//! Draws the avatar on the graphics card, into a picture that egui then shows like any other.
//!
//! The older painter sorted whole triangles by distance, which cannot be right for clothes worn
//! over clothes: skin showed through shirts and layers swapped places. A depth buffer decides for
//! every pixel instead. Nothing is drawn while the view stays the same.

use eframe::egui::{Color32, TextureId};
use eframe::egui_wgpu::RenderState;
use eframe::wgpu::{self, util::DeviceExt};

use crate::avatar_3d::{Avatar3DModel, LoadedTexture};

const COLOR: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;
const DEPTH: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;
const SAMPLES: u32 = 4;
const VERTEX: usize = 9 * 4;

/// Where the camera is. Also says whether the last picture is still the right one.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct View {
    pub yaw: f32,
    pub pitch: f32,
    pub zoom: f32,
    /// In pixels.
    pub size: [u32; 2],
}

struct Batch {
    from: u32,
    to: u32,
    texture: wgpu::BindGroup,
}

struct Scene {
    vertices: wgpu::Buffer,
    batches: Vec<Batch>,
}

struct Target {
    size: [u32; 2],
    color: wgpu::TextureView,
    picture: wgpu::TextureView,
    depth: wgpu::TextureView,
    id: TextureId,
}

pub struct AvatarGpu {
    state: RenderState,
    solid: wgpu::RenderPipeline,
    soft: wgpu::RenderPipeline,
    camera: wgpu::Buffer,
    camera_group: wgpu::BindGroup,
    texture_layout: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
    scene: Option<Scene>,
    target: Option<Target>,
    drawn: Option<View>,
}

/// The value of a future that does not need to wait, which wgpu's are outside of browsers.
fn ready<T>(f: impl Future<Output = T>) -> Option<T> {
    let mut cx = std::task::Context::from_waker(std::task::Waker::noop());
    match std::pin::pin!(f).poll(&mut cx) {
        std::task::Poll::Ready(v) => Some(v),
        std::task::Poll::Pending => None,
    }
}

impl AvatarGpu {
    /// Nothing when this graphics driver refuses it. The caller then draws without it; without the
    /// check, a refusal would take the whole window down.
    pub fn new(state: &RenderState) -> Option<Self> {
        let scope = state.device.push_error_scope(wgpu::ErrorFilter::Validation);
        let made = Self::build(state);
        match ready(scope.pop()) {
            Some(None) => Some(made),
            Some(Some(e)) => {
                crate::auth::log(&format!("The avatar view draws without the graphics card: {e}"));
                None
            }
            None => None,
        }
    }

    fn build(state: &RenderState) -> Self {
        let device = &state.device;
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("avatar"),
            source: wgpu::ShaderSource::Wgsl(SHADER.into()),
        });
        let camera_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("avatar camera"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            }],
        });
        let texture_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("avatar texture"),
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
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("avatar"),
            bind_group_layouts: &[Some(&camera_layout), Some(&texture_layout)],
            immediate_size: 0,
        });
        let pipeline = |entry: &str, solid: bool| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(entry),
                layout: Some(&layout),
                vertex: wgpu::VertexState {
                    module: &shader,
                    entry_point: Some("vertex"),
                    compilation_options: Default::default(),
                    buffers: &[Some(wgpu::VertexBufferLayout {
                        array_stride: VERTEX as u64,
                        step_mode: wgpu::VertexStepMode::Vertex,
                        attributes: &wgpu::vertex_attr_array![
                            0 => Float32x3, 1 => Float32x3, 2 => Float32x2, 3 => Unorm8x4
                        ],
                    })],
                },
                // Both sides are drawn: sleeves, hoods and skirts are often a single sheet.
                primitive: wgpu::PrimitiveState::default(),
                depth_stencil: Some(wgpu::DepthStencilState {
                    format: DEPTH,
                    depth_write_enabled: Some(solid),
                    depth_compare: Some(wgpu::CompareFunction::LessEqual),
                    stencil: wgpu::StencilState::default(),
                    bias: wgpu::DepthBiasState::default(),
                }),
                multisample: wgpu::MultisampleState { count: SAMPLES, ..Default::default() },
                fragment: Some(wgpu::FragmentState {
                    module: &shader,
                    entry_point: Some(entry),
                    compilation_options: Default::default(),
                    targets: &[Some(wgpu::ColorTargetState {
                        format: COLOR,
                        blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                }),
                multiview_mask: None,
                cache: None,
            })
        };
        let (solid, soft) = (pipeline("solid", true), pipeline("soft", false));
        let camera = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("avatar camera"),
            size: 48,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let camera_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("avatar camera"),
            layout: &camera_layout,
            entries: &[wgpu::BindGroupEntry { binding: 0, resource: camera.as_entire_binding() }],
        });
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("avatar"),
            // Models repeat their textures past the 0..1 range.
            address_mode_u: wgpu::AddressMode::Repeat,
            address_mode_v: wgpu::AddressMode::Repeat,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::MipmapFilterMode::Linear,
            ..Default::default()
        });
        Self {
            state: state.clone(),
            solid,
            soft,
            camera,
            camera_group,
            texture_layout,
            sampler,
            scene: None,
            target: None,
            drawn: None,
        }
    }

    /// Takes over a new avatar. Call once per model.
    pub fn load(&mut self, model: &Avatar3DModel, textures: &[LoadedTexture]) {
        let plain = self.upload(1, 1, &[255; 4]);
        let pictures: Vec<Option<wgpu::BindGroup>> = textures
            .iter()
            .map(|t| t.pixels.as_ref().map(|p| self.upload(p.width(), p.height(), p.as_raw())))
            .collect();
        let mut order: Vec<usize> = (0..model.triangles.len()).collect();
        let picture = |i: usize| {
            let wanted = model.triangles[i].texture_index;
            wanted.filter(|t| pictures.get(*t).is_some_and(Option::is_some))
        };
        order.sort_by_key(|i| picture(*i));

        let mut bytes = Vec::with_capacity(order.len() * 3 * VERTEX);
        let mut batches: Vec<Batch> = Vec::new();
        let mut current = None;
        for (n, i) in order.iter().enumerate() {
            let (tri, tex) = (&model.triangles[*i], picture(*i));
            if current != Some(tex) {
                current = Some(tex);
                let group = tex.and_then(|t| pictures[t].clone()).unwrap_or_else(|| plain.clone());
                batches.push(Batch { from: n as u32 * 3, to: 0, texture: group });
            }
            if let Some(b) = batches.last_mut() {
                b.to = n as u32 * 3 + 3;
            }
            for v in &tri.v {
                let paint = match tex {
                    // The picture already holds the colour; only see-through parts matter.
                    Some(_) => Color32::from_rgba_unmultiplied(255, 255, 255, 255),
                    None if v.color != Color32::WHITE => v.color,
                    None => tri.base_color,
                };
                let [r, g, b, _] = paint.to_srgba_unmultiplied();
                let p: [f32; 3] = std::array::from_fn(|k| (v.pos[k] - model.center[k]) * model.scale);
                for f in p.iter().chain(&v.normal).chain(&[v.uv[0], 1.0 - v.uv[1]]) {
                    bytes.extend_from_slice(&f.to_le_bytes());
                }
                bytes.extend_from_slice(&[r, g, b, tri.base_color.a()]);
            }
        }
        let vertices = self.state.device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("avatar"),
            contents: &bytes,
            usage: wgpu::BufferUsages::VERTEX,
        });
        self.scene = Some(Scene { vertices, batches });
        self.drawn = None;
    }

    fn upload(&self, width: u32, height: u32, rgba: &[u8]) -> wgpu::BindGroup {
        let (device, queue) = (&self.state.device, &self.state.queue);
        let levels = mip_levels(width, height, rgba);
        let size = wgpu::Extent3d { width, height, depth_or_array_layers: 1 };
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("avatar texture"),
            size,
            mip_level_count: levels.len() as u32 + 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: COLOR,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        let all = std::iter::once((width, height, rgba)).chain(levels.iter().map(|l| (l.0, l.1, l.2.as_slice())));
        for (level, (w, h, data)) in all.enumerate() {
            queue.write_texture(
                wgpu::TexelCopyTextureInfo {
                    texture: &texture,
                    mip_level: level as u32,
                    origin: wgpu::Origin3d::ZERO,
                    aspect: wgpu::TextureAspect::All,
                },
                data,
                wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(w * 4), rows_per_image: None },
                wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
            );
        }
        device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("avatar texture"),
            layout: &self.texture_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&texture.create_view(&Default::default())),
                },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(&self.sampler) },
            ],
        })
    }

    /// The avatar seen from `view`, drawn again only when something changed.
    pub fn picture(&mut self, view: View) -> Option<TextureId> {
        self.scene.as_ref()?;
        if view.size.contains(&0) {
            return None;
        }
        if self.target.as_ref().is_none_or(|t| t.size != view.size) {
            self.resize(view.size);
        }
        if self.drawn != Some(view) {
            self.draw(view);
            self.drawn = Some(view);
        }
        self.target.as_ref().map(|t| t.id)
    }

    fn resize(&mut self, size: [u32; 2]) {
        let device = &self.state.device;
        let texture = |samples, format, usage| {
            let made = device.create_texture(&wgpu::TextureDescriptor {
                label: Some("avatar picture"),
                size: wgpu::Extent3d { width: size[0], height: size[1], depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: samples,
                dimension: wgpu::TextureDimension::D2,
                format,
                usage,
                view_formats: &[],
            });
            made.create_view(&Default::default())
        };
        let attach = wgpu::TextureUsages::RENDER_ATTACHMENT;
        let color = texture(SAMPLES, COLOR, attach);
        let depth = texture(SAMPLES, DEPTH, attach);
        let picture = texture(1, COLOR, attach | wgpu::TextureUsages::TEXTURE_BINDING);
        let mut egui = self.state.renderer.write();
        let id = match self.target.take() {
            Some(old) => {
                egui.update_egui_texture_from_wgpu_texture(device, &picture, wgpu::FilterMode::Linear, old.id);
                old.id
            }
            None => egui.register_native_texture(device, &picture, wgpu::FilterMode::Linear),
        };
        drop(egui);
        self.target = Some(Target { size, color, picture, depth, id });
        self.drawn = None;
    }

    fn draw(&self, view: View) {
        let (Some(scene), Some(target)) = (&self.scene, &self.target) else { return };
        let (w, h) = (view.size[0] as f32, view.size[1] as f32);
        let reach = h * 0.49 * view.zoom;
        let camera: [f32; 12] = [
            view.yaw.cos(),
            view.yaw.sin(),
            view.pitch.cos(),
            view.pitch.sin(),
            reach / (w / 2.0),
            reach / (h / 2.0),
            -0.04,
            CAMERA_DISTANCE,
            0.0,
            0.0,
            0.0,
            0.0,
        ];
        let bytes: Vec<u8> = camera.iter().flat_map(|f| f.to_le_bytes()).collect();
        self.state.queue.write_buffer(&self.camera, 0, &bytes);

        let mut encoder = self.state.device.create_command_encoder(&Default::default());
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("avatar"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &target.color,
                    depth_slice: None,
                    resolve_target: Some(&target.picture),
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                        store: wgpu::StoreOp::Discard,
                    },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &target.depth,
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Clear(1.0),
                        store: wgpu::StoreOp::Discard,
                    }),
                    stencil_ops: None,
                }),
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_bind_group(0, &self.camera_group, &[]);
            pass.set_vertex_buffer(0, scene.vertices.slice(..));
            // Everything you can't see through first, then glass, lace and soft edges over it.
            for pipeline in [&self.solid, &self.soft] {
                pass.set_pipeline(pipeline);
                for b in &scene.batches {
                    pass.set_bind_group(1, &b.texture, &[]);
                    pass.draw(b.from..b.to, 0..1);
                }
            }
        }
        self.state.queue.submit([encoder.finish()]);
    }
}

impl Drop for AvatarGpu {
    fn drop(&mut self) {
        if let Some(t) = &self.target {
            self.state.renderer.write().free_texture(&t.id);
        }
    }
}

/// How far the camera stands from the avatar, in avatar half-heights.
const CAMERA_DISTANCE: f32 = 4.8;

/// Half-size copies down to one pixel, so that fine patterns don't flicker while turning.
fn mip_levels(width: u32, height: u32, rgba: &[u8]) -> Vec<(u32, u32, Vec<u8>)> {
    let mut out: Vec<(u32, u32, Vec<u8>)> = Vec::new();
    let (mut w, mut h) = (width, height);
    while w > 1 || h > 1 {
        let from = out.last().map_or(rgba, |l| l.2.as_slice());
        let (nw, nh) = ((w / 2).max(1), (h / 2).max(1));
        let mut next = Vec::with_capacity((nw * nh * 4) as usize);
        for y in 0..nh {
            for x in 0..nw {
                let (x0, y0) = (x * 2, y * 2);
                let (x1, y1) = ((x0 + 1).min(w - 1), (y0 + 1).min(h - 1));
                let four = [(x0, y0), (x1, y0), (x0, y1), (x1, y1)].map(|(x, y)| ((y * w + x) * 4) as usize);
                for c in 0..4 {
                    next.push((four.iter().map(|i| u32::from(from[i + c])).sum::<u32>() / 4) as u8);
                }
            }
        }
        out.push((nw, nh, next));
        (w, h) = (nw, nh);
    }
    out
}

const SHADER: &str = r"
struct Camera {
    turn: vec4f,   // cos yaw, sin yaw, cos pitch, sin pitch
    frame: vec4f,  // x and y scale, y shift, distance
    spare: vec4f,
}
@group(0) @binding(0) var<uniform> camera: Camera;
@group(1) @binding(0) var picture: texture_2d<f32>;
@group(1) @binding(1) var smooth_repeat: sampler;

struct Point {
    @builtin(position) clip: vec4f,
    @location(0) view: vec3f,
    @location(1) normal: vec3f,
    @location(2) uv: vec2f,
    @location(3) paint: vec4f,
}

fn turned(p: vec3f) -> vec3f {
    let c = camera.turn;
    let x = p.x * c.x + p.z * c.y;
    let z = -p.x * c.y + p.z * c.x;
    return vec3f(x, p.y * c.z - z * c.w, p.y * c.w + z * c.z);
}

@vertex
fn vertex(@location(0) pos: vec3f, @location(1) normal: vec3f, @location(2) uv: vec2f, @location(3) paint: vec4f) -> Point {
    var out: Point;
    let v = turned(pos);
    let f = camera.frame;
    let w = (f.w + v.z) / f.w;
    let near_to_far = clamp((v.z + 3.0) / 6.0, 0.0, 1.0);
    out.clip = vec4f(-v.x * f.x, v.y * f.y + f.z * w, near_to_far * w, w);
    out.view = v;
    out.normal = turned(normal);
    out.uv = uv;
    out.paint = paint;
    return out;
}

// A soft studio: white light from the front left, a little from the right, and a faint rim.
// The lights carry no tint, so skin and clothes keep the colours the player picked.
fn lit(p: Point, front: bool, color: vec3f) -> vec3f {
    let to_eye = normalize(vec3f(0.0, 0.0, -camera.frame.w) - p.view);
    var n = normalize(p.normal);
    if (dot(n, to_eye) < 0.0 && !front) { n = -n; }
    let key = clamp((dot(n, normalize(vec3f(-0.46, 0.68, -0.72))) + 0.30) / 1.30, 0.0, 1.0);
    let fill = clamp((dot(n, normalize(vec3f(0.78, 0.14, -0.50))) + 0.34) / 1.34, 0.0, 1.0);
    let sky = mix(0.36, 0.46, clamp(n.y * 0.5 + 0.5, 0.0, 1.0));
    let light = sky + 0.46 * key + 0.16 * fill;
    let rim = pow(1.0 - clamp(dot(n, to_eye), 0.0, 1.0), 3.0) * 0.10;
    return clamp(color * light + vec3f(rim), vec3f(0.0), vec3f(1.0));
}

@fragment
fn solid(p: Point, @builtin(front_facing) front: bool) -> @location(0) vec4f {
    let c = textureSample(picture, smooth_repeat, p.uv) * p.paint;
    if (c.a < 0.5) { discard; }
    return vec4f(lit(p, front, c.rgb), 1.0);
}

@fragment
fn soft(p: Point, @builtin(front_facing) front: bool) -> @location(0) vec4f {
    let c = textureSample(picture, smooth_repeat, p.uv) * p.paint;
    if (c.a >= 0.5 || c.a < 0.02) { discard; }
    return vec4f(lit(p, front, c.rgb) * c.a, c.a);
}
";

#[cfg(test)]
mod tests {
    use super::*;

    /// Runs the real pipelines and shader, on Windows' software renderer so any PC can do it.
    #[test]
    #[cfg(windows)]
    fn the_graphics_driver_accepts_everything() {
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
            backends: wgpu::Backends::DX12,
            ..wgpu::InstanceDescriptor::new_without_display_handle()
        });
        let want = wgpu::RequestAdapterOptions { force_fallback_adapter: true, ..Default::default() };
        let adapter = ready(instance.request_adapter(&want)).unwrap().unwrap();
        let (device, queue) = ready(adapter.request_device(&Default::default())).unwrap().unwrap();
        let format = wgpu::TextureFormat::Bgra8Unorm;
        let renderer = eframe::egui_wgpu::Renderer::new(&device, format, Default::default());
        let state = RenderState {
            adapter,
            available_adapters: Vec::new(),
            instance,
            device,
            queue,
            target_format: format,
            renderer: std::sync::Arc::new(eframe::egui::mutex::RwLock::new(renderer)),
        };
        let mut gpu = AvatarGpu::new(&state).expect("pipelines");
        let scope = state.device.push_error_scope(wgpu::ErrorFilter::Validation);
        let size = crate::types::AvatarScales { height: 1.0, width: 1.0, head: 1.0, depth: 1.0, proportion: 0.0, body_type: 0.0 };
        let look = crate::types::AvatarState {
            avatar_type: "R15".to_owned(),
            scales: size,
            colors: crate::types::BodyColors([[200, 90, 60]; 6]),
            wearing: Vec::new(),
        };
        let crate::avatar_3d::Loaded::New { model, textures, .. } = crate::avatar_3d::demo_figure(&look) else {
            panic!("no figure")
        };
        gpu.load(&model, &textures);
        let view = View { yaw: 0.4, pitch: 0.1, zoom: 1.0, size: [320, 480] };
        assert!(gpu.picture(view).is_some());
        let problem = ready(scope.pop()).unwrap();
        assert!(problem.is_none(), "{problem:?}");
    }

    #[test]
    fn mip_levels_average_and_end_at_one_pixel() {
        let rgba = [[0u8; 4], [100; 4], [200; 4], [100; 4]].concat();
        assert_eq!(mip_levels(2, 2, &rgba), vec![(1, 1, vec![100; 4])]);
        let sizes: Vec<_> = mip_levels(5, 2, &[7; 40]).iter().map(|l| (l.0, l.1)).collect();
        assert_eq!(sizes, [(2, 1), (1, 1)]);
        assert!(mip_levels(1, 1, &[1; 4]).is_empty());
    }
}
