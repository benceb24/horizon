//! Apple's MetalFX upscalers (macOS 13 and later), the macOS engine of Anti-aliasing's FSR 3.1
//! setting (`upscaler.rs`): `MTLFXTemporalScaler` takes the jittered world with its depth and
//! motion vectors, as FSR 3.1 does, and `MTLFXSpatialScaler` stands in where the temporal one
//! can't be made (no jitter then).
//!
//! The frame goes through three steps:
//! 1. `fs_inputs_colour` (`metalfx.wgsl`, a wgpu pass at the render size): the world's colour
//!    decoded to linear light and the camera's motion vectors (an entity's own where
//!    `frame_gen::motion` drew one). MetalFX reads the world's depth texture itself; only a
//!    depth it can't take (a shader pack's merged one) is copied, by `fs_inputs`, into one of
//!    its formats and usages.
//! 2. The frame's encoder is finished, then a command buffer wgpu made for MetalFX alone
//!    (`CommandEncoder::as_hal_mut`; wgpu doesn't let one encoder mix its own commands with
//!    raw ones), and the frame carries on in a new encoder. Both are kept (`take_ahead`) and
//!    submitted ahead of the rest of the frame, all in one submission, so the GPU runs them
//!    back to back and F3's GPU time holds no wait for the CPU between them.
//! 3. `fs_output` (a wgpu pass at the output size): MetalFX's linear light sharpened by RCAS
//!    at the Upscaling Sharpness and encoded in the frame's gamma again (docs/hdr-passes.md
//!    rule 4), straight onto the frame's target in its format (`upscaler::Onto`); the hand
//!    may draw in the same pass.
//!
//! The textures MetalFX reads and writes get the usages the scaler asks for
//! (`Scaler::usages`) beside the renderer's own, no more: a texture Metal may write from a
//! shader (`ShaderWrite`) loses Apple GPUs' lossless compression.
//!
//! MetalFX is loaded at run time (`dlopen`), not linked, so the game still starts on macOS
//! releases without it, and its classes are reached through the Objective-C runtime.
//!
//! `HORIZON_METALFX_JITTER=sx,sy` and `HORIZON_METALFX_MOTION=sx,sy` multiply the jitter
//! and the motion vector scale handed to MetalFX (default `1,1`: FSR's conventions, render
//! pixels with y down, motion from this frame to the last), in case a frame shows the
//! jitter's shimmer or smears when the camera turns.

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use horizon_metalfx::{GpuState, GpuTime, Kind, Library, Scaler, Usages};

use super::upscaler::{Onto, OutputPipelines, Staged};

/// Light the world's frame stores is in vanilla's gamma.
const GAMMA: f32 = 2.2;
const LINEAR_FORMAT: wgpu::TextureFormat = horizon_metalfx::COLOR_FORMAT;
const MOTION_FORMAT: wgpu::TextureFormat = horizon_metalfx::MOTION_FORMAT;
const DEPTH_FORMAT: wgpu::TextureFormat = horizon_metalfx::DEPTH_FORMAT;
const OUTPUT_FORMAT: wgpu::TextureFormat = horizon_metalfx::OUTPUT_FORMAT;
/// How long a scaler replaced by a resize is kept, in case the GPU still runs its last frame.
const RETIRE_AFTER: Duration = Duration::from_secs(2);

/// `metalfx.wgsl`'s `Params`.
#[repr(C)]
#[derive(Clone, Copy, Debug, bytemuck::Pod, bytemuck::Zeroable)]
struct Params {
    reproject: [[f32; 4]; 4],
    render_size: [f32; 2],
    jitter: [f32; 2],
    gamma: f32,
    sharpness: f32,
    has_object_motion: u32,
    _pad: u32,
}

/// Which MetalFX scaler a size runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Path {
    Temporal,
    Spatial,
    /// Neither could be made for these sizes: a bilinear stretch.
    Stretch,
}

impl Path {
    fn name(self) -> &'static str {
        match self {
            Path::Temporal => "MetalFX temporal",
            Path::Spatial => "MetalFX spatial",
            Path::Stretch => "MetalFX unavailable, bilinear stretch",
        }
    }
}

/// The F3 line's numbers, from the last frames.
#[derive(Default)]
struct Status {
    /// The last MetalFX command buffer, read once it has run.
    pending: Option<GpuTime>,
    /// MetalFX's GPU time, smoothed, in milliseconds.
    gpu_ms: Option<f32>,
    /// A failure already logged, so a standing one logs once.
    logged: Option<String>,
}

pub(super) struct MetalFx {
    device: wgpu::Device,
    library: Library,
    /// The inputs with the depth copied, and without.
    inputs: wgpu::RenderPipeline,
    inputs_colour: wgpu::RenderPipeline,
    output: OutputPipelines,
    output_layout: wgpu::BindGroupLayout,
    stretch: OutputPipelines,
    stretch_layout: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
    params: wgpu::Buffer,
    /// What stands in for the entities' motion vectors where none were drawn.
    no_motion: wgpu::TextureView,
    /// MetalFX's exposure: 1, as paper white is (docs/hdr-passes.md rule 4).
    exposure: wgpu::Texture,
    jitter_sign: [f32; 2],
    motion_sign: [f32; 2],
    status: Mutex<Status>,
    /// Scalers of sizes no longer drawn, dropped once `RETIRE_AFTER` has passed.
    retired: Arc<Mutex<Vec<(Instant, Scaler)>>>,
    /// This frame's command buffers so far (the frame up to MetalFX's inputs, then MetalFX's),
    /// for the renderer to submit ahead of the rest of the frame (`take_ahead`).
    ahead: Mutex<Vec<wgpu::CommandBuffer>>,
}

/// MetalFX's resources for one render and output size.
pub(super) struct Targets {
    pub render: [u32; 2],
    pub output: [u32; 2],
    color: wgpu::Texture,
    color_view: wgpu::TextureView,
    motion: wgpu::Texture,
    motion_view: wgpu::TextureView,
    /// A depth texture of MetalFX's, for a depth it can't read itself; made when first needed.
    depth: std::sync::OnceLock<(wgpu::Texture, wgpu::TextureView)>,
    /// MetalFX's output, linear light at the output size.
    upscaled: wgpu::Texture,
    output_group: wgpu::BindGroup,
    /// The output in the frame's encoding, where something reads it as a texture.
    pub(super) staged: Staged,
    /// The usages the scaler asks of its textures.
    usages: Usages,
    /// The inputs pass's bindings for the last colour, depth and entity motion it read.
    input_group: Mutex<Option<(InputKey, wgpu::BindGroup)>>,
    path: Path,
    scaler: Option<Scaler>,
    retired: Arc<Mutex<Vec<(Instant, Scaler)>>>,
}

impl Drop for Targets {
    fn drop(&mut self) {
        if let Some(scaler) = self.scaler.take() {
            let mut retired = self.retired.lock().unwrap_or_else(|e| e.into_inner());
            retired.push((Instant::now(), scaler));
        }
    }
}

/// `HORIZON_METALFX_JITTER` or `HORIZON_METALFX_MOTION`: two factors, `1,1` when unset.
fn signs(var: &str) -> [f32; 2] {
    let Ok(value) = std::env::var(var) else {
        return [1.0, 1.0];
    };
    let parsed: Vec<f32> = value
        .split(',')
        .filter_map(|v| v.trim().parse().ok())
        .collect();
    match parsed[..] {
        [x, y] => {
            log::info!("Horizon renderer: {var}={x},{y}");
            [x, y]
        }
        _ => {
            log::warn!("Horizon renderer: {var}={value} is not two numbers (x,y); using 1,1");
            [1.0, 1.0]
        }
    }
}

/// A wgpu texture of MetalFX's.
fn texture(
    device: &wgpu::Device,
    label: &str,
    size: [u32; 2],
    format: wgpu::TextureFormat,
    usage: wgpu::TextureUsages,
) -> wgpu::Texture {
    device.create_texture(&wgpu::TextureDescriptor {
        label: Some(label),
        size: wgpu::Extent3d {
            width: size[0].max(1),
            height: size[1].max(1),
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage,
        view_formats: &[],
    })
}

fn pipeline(
    device: &wgpu::Device,
    module: &wgpu::ShaderModule,
    entry: &str,
    targets: &[Option<wgpu::ColorTargetState>],
    depth: bool,
) -> wgpu::RenderPipeline {
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some(entry),
        layout: None,
        vertex: wgpu::VertexState {
            module,
            entry_point: Some("vs_full"),
            compilation_options: Default::default(),
            buffers: &[],
        },
        primitive: Default::default(),
        depth_stencil: depth.then(|| wgpu::DepthStencilState {
            format: DEPTH_FORMAT,
            depth_write_enabled: Some(true),
            depth_compare: Some(wgpu::CompareFunction::Always),
            stencil: Default::default(),
            bias: Default::default(),
        }),
        multisample: Default::default(),
        fragment: Some(wgpu::FragmentState {
            module,
            entry_point: Some(entry),
            compilation_options: Default::default(),
            targets,
        }),
        multiview_mask: None,
        cache: None,
    })
}

fn target(format: wgpu::TextureFormat) -> Option<wgpu::ColorTargetState> {
    Some(wgpu::ColorTargetState {
        format,
        blend: None,
        write_mask: wgpu::ColorWrites::ALL,
    })
}

/// What the inputs pass's bindings read: the world's colour and depth, the entities' motion.
#[derive(Clone, PartialEq, Eq)]
struct InputKey {
    color: wgpu::TextureView,
    depth: wgpu::TextureView,
    motion: Option<wgpu::TextureView>,
    /// `fs_inputs` (the depth copied) rather than `fs_inputs_colour`: their layouts differ.
    copies_depth: bool,
}

/// A fragment-stage binding of `ty`.
fn layout_entry(binding: u32, ty: wgpu::BindingType) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::FRAGMENT,
        ty,
        count: None,
    }
}

fn uniform() -> wgpu::BindingType {
    wgpu::BindingType::Buffer {
        ty: wgpu::BufferBindingType::Uniform,
        has_dynamic_offset: false,
        min_binding_size: None,
    }
}

fn texture_binding(filterable: bool) -> wgpu::BindingType {
    wgpu::BindingType::Texture {
        sample_type: wgpu::TextureSampleType::Float { filterable },
        view_dimension: wgpu::TextureViewDimension::D2,
        multisampled: false,
    }
}

impl MetalFx {
    /// MetalFX on this device, its temporal scaler unless `spatial_only` asks for the spatial
    /// one or the device has none; an error says why it can't run.
    pub(super) fn new(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        spatial_only: bool,
    ) -> Result<Self, String> {
        let library = Library::new(device, spatial_only)?;

        let validation = device.push_error_scope(wgpu::ErrorFilter::Validation);
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("MetalFX inputs and output"),
            source: wgpu::ShaderSource::Wgsl(include_str!("metalfx.wgsl").into()),
        });
        let inputs = pipeline(
            device,
            &module,
            "fs_inputs",
            &[target(LINEAR_FORMAT), target(MOTION_FORMAT)],
            true,
        );
        let inputs_colour = pipeline(
            device,
            &module,
            "fs_inputs_colour",
            &[target(LINEAR_FORMAT), target(MOTION_FORMAT)],
            false,
        );
        let output_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("MetalFX output"),
            entries: &[
                layout_entry(0, uniform()),
                layout_entry(4, texture_binding(false)),
            ],
        });
        let stretch_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("MetalFX stretch"),
            entries: &[
                layout_entry(0, uniform()),
                layout_entry(4, texture_binding(false)),
                layout_entry(5, texture_binding(true)),
                layout_entry(
                    6,
                    wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                ),
            ],
        });
        let output = OutputPipelines::new(device, &module, &output_layout, "fs_output");
        let stretch = OutputPipelines::new(device, &module, &stretch_layout, "fs_stretch");
        // One made now, so a pass that fails to build shows here; the others as frames need them.
        output.get(device, wgpu::TextureFormat::Rgba16Float, None);
        if let Some(e) = pollster::block_on(validation.pop()) {
            return Err(format!("its passes failed to build: {e}"));
        }
        let no_motion = texture(
            device,
            "MetalFX no motion",
            [1, 1],
            wgpu::TextureFormat::Rgba16Float,
            wgpu::TextureUsages::TEXTURE_BINDING,
        )
        .create_view(&Default::default());
        let exposure = texture(
            device,
            "MetalFX exposure",
            [1, 1],
            wgpu::TextureFormat::R16Float,
            wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        );
        queue.write_texture(
            exposure.as_image_copy(),
            &half::f16::from_f32(1.0).to_le_bytes(),
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(2),
                rows_per_image: None,
            },
            exposure.size(),
        );
        Ok(Self {
            device: device.clone(),
            library,
            inputs,
            inputs_colour,
            output,
            output_layout,
            stretch,
            stretch_layout,
            sampler: device.create_sampler(&wgpu::SamplerDescriptor {
                label: Some("MetalFX stretch"),
                mag_filter: wgpu::FilterMode::Linear,
                min_filter: wgpu::FilterMode::Linear,
                ..Default::default()
            }),
            params: device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("MetalFX constants"),
                size: std::mem::size_of::<Params>() as u64,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            }),
            no_motion,
            exposure,
            jitter_sign: signs("HORIZON_METALFX_JITTER"),
            motion_sign: signs("HORIZON_METALFX_MOTION"),
            status: Mutex::new(Status::default()),
            retired: Arc::new(Mutex::new(Vec::new())),
            ahead: Mutex::new(Vec::new()),
        })
    }

    /// The log's line for it.
    pub(super) fn describe(&self) -> String {
        self.library.describe()
    }

    pub(super) fn device(&self) -> &wgpu::Device {
        &self.device
    }

    pub(super) fn name(&self) -> &'static str {
        if self.library.spatial_only() {
            "MetalFX spatial"
        } else {
            "MetalFX temporal"
        }
    }

    /// The spatial scaler upscales single frames: the world stays still for it.
    pub(super) fn jitters(&self) -> bool {
        !self.library.spatial_only()
    }

    /// The command buffers this frame finished so far, in order: the frame up to MetalFX's
    /// inputs, then MetalFX's own.
    pub(super) fn take_ahead(&self) -> Vec<wgpu::CommandBuffer> {
        std::mem::take(&mut *self.ahead.lock().unwrap_or_else(|e| e.into_inner()))
    }

    /// The F3 screen's upscaler line.
    pub(super) fn status(&self, target: Option<&Targets>) -> String {
        let status = self.status.lock().unwrap_or_else(|e| e.into_inner());
        let time = status
            .gpu_ms
            .map_or(String::new(), |ms| format!(", {ms:.2} ms GPU"));
        match target {
            Some(t) => format!(
                "Upscaler: {} {}x{} -> {}x{}{time}",
                t.path.name(),
                t.render[0],
                t.render[1],
                t.output[0],
                t.output[1]
            ),
            None => format!("Upscaler: {}", self.name()),
        }
    }

    /// Logs `message` once while it stands.
    fn log_once(&self, message: String) {
        let mut status = self.status.lock().unwrap_or_else(|e| e.into_inner());
        if status.logged.as_ref() != Some(&message) {
            log::warn!("Horizon renderer: {message}");
            status.logged = Some(message);
        }
    }

    /// MetalFX's resources for the world drawn at `render` and shown at `output`.
    pub(super) fn targets(&self, render: [u32; 2], output: [u32; 2]) -> Targets {
        use wgpu::TextureUsages as U;
        let device = &self.device;
        // The scaler first: its textures get the usages it asks for.
        let mut scaler = self.library.scaler(render, output);
        let usages = scaler.as_ref().map(Scaler::usages).unwrap_or_default();
        let input = U::RENDER_ATTACHMENT | U::TEXTURE_BINDING;
        let color = texture(
            device,
            "MetalFX colour",
            render,
            LINEAR_FORMAT,
            input | usages.color,
        );
        let motion = texture(
            device,
            "MetalFX motion",
            render,
            MOTION_FORMAT,
            input | usages.motion,
        );
        // Read by `fs_output` (and `fs_stretch` for its size); written by MetalFX as it asks.
        let upscaled = texture(
            device,
            "MetalFX output",
            output,
            OUTPUT_FORMAT,
            U::TEXTURE_BINDING | usages.output,
        );
        let v = |t: &wgpu::Texture| t.create_view(&Default::default());
        let (color_view, motion_view, upscaled_view) = (v(&color), v(&motion), v(&upscaled));
        if let Some(s) = &scaler
            && let Err(e) = s.check_usages(&color, None, &motion, &upscaled)
        {
            log::warn!("Horizon renderer: {e}; stretching the world");
            scaler = None;
        }
        let path = match scaler.as_ref().map(Scaler::kind) {
            Some(Kind::Temporal) => Path::Temporal,
            Some(Kind::Spatial) => Path::Spatial,
            None => {
                log::warn!(
                    "Horizon renderer: no MetalFX scaler for these sizes; stretching the world"
                );
                Path::Stretch
            }
        };
        let output_group = match path {
            Path::Stretch => device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("MetalFX stretch"),
                layout: &self.stretch_layout,
                entries: &[
                    entry(0, self.params.as_entire_binding()),
                    entry(4, wgpu::BindingResource::TextureView(&upscaled_view)),
                    entry(5, wgpu::BindingResource::TextureView(&color_view)),
                    entry(6, wgpu::BindingResource::Sampler(&self.sampler)),
                ],
            }),
            _ => device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("MetalFX output"),
                layout: &self.output_layout,
                entries: &[
                    entry(0, self.params.as_entire_binding()),
                    entry(4, wgpu::BindingResource::TextureView(&upscaled_view)),
                ],
            }),
        };
        Targets {
            render,
            output,
            color,
            color_view,
            motion,
            motion_view,
            depth: std::sync::OnceLock::new(),
            upscaled,
            output_group,
            staged: Staged::default(),
            usages,
            input_group: Mutex::new(None),
            path,
            scaler,
            retired: self.retired.clone(),
        }
    }

    /// Reads the last frame's MetalFX GPU time once its command buffer has run, and drops
    /// scalers retired long enough ago.
    fn collect(&self) {
        {
            let mut retired = self.retired.lock().unwrap_or_else(|e| e.into_inner());
            retired.retain(|(at, _)| at.elapsed() < RETIRE_AFTER);
        }
        let mut status = self.status.lock().unwrap_or_else(|e| e.into_inner());
        let Some(pending) = &status.pending else {
            return;
        };
        match pending.poll() {
            GpuState::Pending => {}
            GpuState::Done(ms) => {
                if ms.is_finite() && ms >= 0.0 {
                    status.gpu_ms = Some(status.gpu_ms.map_or(ms, |m| m * 0.9 + ms * 0.1));
                }
                status.pending = None;
            }
            GpuState::Failed => {
                status.pending = None;
                drop(status);
                self.log_once("MetalFX's command buffer failed on the GPU".into());
            }
        }
    }

    /// The world's own depth texture where MetalFX can read it as it is (`Depth32Float` at
    /// the render size, one sample, the usages it asks for): no copy of it is drawn then.
    fn world_depth<'a>(
        &self,
        t: &Targets,
        depth: &'a wgpu::TextureView,
    ) -> Option<&'a wgpu::Texture> {
        let texture = depth.texture();
        (texture.format() == DEPTH_FORMAT
            && texture.sample_count() == 1
            && [texture.width(), texture.height()] == t.render
            && texture.usage().contains(t.usages.depth))
        .then_some(texture)
    }

    /// This frame through MetalFX onto `onto`: its inputs drawn, the frame's encoder finished
    /// and MetalFX's command buffer made after it (both kept for `take_ahead`), and its output
    /// encoded onto `onto` in a new encoder.
    pub(super) fn resolve(
        &self,
        uploads: &mut super::super::upload::Uploads,
        encoder: &mut wgpu::CommandEncoder,
        frame: &super::UpscaleFrame<'_>,
        t: &Targets,
        mut timing: Option<&mut super::super::pack_timing::PassTiming>,
        onto: Onto<'_, '_>,
    ) {
        self.collect();
        let device = &self.device;
        let jitter = [0, 1].map(|i| frame.jitter_pixels[i] * self.jitter_sign[i]);
        let params = Params {
            reproject: frame.reproject,
            render_size: t.render.map(|v| v as f32),
            jitter: frame.jitter_pixels,
            gamma: GAMMA,
            sharpness: frame.sharpness.map_or(0.0, super::sharpening_strength),
            has_object_motion: u32::from(frame.object_motion.is_some()),
            _pad: 0,
        };
        uploads.buffer(encoder, &self.params, 0, bytemuck::bytes_of(&params));
        // The spatial scaler reads no depth; the temporal one the world's own where it can.
        let world_depth = (t.path == Path::Temporal)
            .then(|| self.world_depth(t, frame.depth))
            .flatten();
        let own_depth = (t.path == Path::Temporal && world_depth.is_none()).then(|| {
            t.depth.get_or_init(|| {
                let usage = wgpu::TextureUsages::RENDER_ATTACHMENT
                    | wgpu::TextureUsages::TEXTURE_BINDING
                    | t.usages.depth;
                let depth = texture(device, "MetalFX depth", t.render, DEPTH_FORMAT, usage);
                let view = depth.create_view(&Default::default());
                (depth, view)
            })
        });
        let key = InputKey {
            color: frame.color.clone(),
            depth: frame.depth.clone(),
            motion: frame.object_motion.cloned(),
            copies_depth: own_depth.is_some(),
        };
        let pipeline = if key.copies_depth {
            &self.inputs
        } else {
            &self.inputs_colour
        };
        let inputs = {
            let mut cached = t.input_group.lock().unwrap_or_else(|e| e.into_inner());
            if cached.as_ref().is_none_or(|(k, _)| *k != key) {
                let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
                    label: Some("MetalFX inputs"),
                    layout: &pipeline.get_bind_group_layout(0),
                    entries: &[
                        entry(0, self.params.as_entire_binding()),
                        entry(1, wgpu::BindingResource::TextureView(frame.color)),
                        entry(2, wgpu::BindingResource::TextureView(frame.depth)),
                        entry(
                            3,
                            wgpu::BindingResource::TextureView(
                                frame.object_motion.unwrap_or(&self.no_motion),
                            ),
                        ),
                    ],
                });
                *cached = Some((key, group));
            }
            cached.as_ref().expect("set above").1.clone()
        };
        {
            let attachment = |view| {
                Some(wgpu::RenderPassColorAttachment {
                    view,
                    resolve_target: None,
                    depth_slice: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                        store: wgpu::StoreOp::Store,
                    },
                })
            };
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("MetalFX inputs"),
                color_attachments: &[attachment(&t.color_view), attachment(&t.motion_view)],
                depth_stencil_attachment: own_depth.map(|(_, view)| {
                    wgpu::RenderPassDepthStencilAttachment {
                        view,
                        depth_ops: Some(wgpu::Operations {
                            load: wgpu::LoadOp::Clear(0.0),
                            store: wgpu::StoreOp::Store,
                        }),
                        stencil_ops: None,
                    }
                }),
                timestamp_writes: timing
                    .as_deref_mut()
                    .and_then(|t| t.writes("MetalFX inputs")),
                ..Default::default()
            });
            pass.set_pipeline(pipeline);
            pass.set_bind_group(0, &inputs, &[]);
            pass.draw(0..3, 0..1);
        }
        if let Some(scaler) = &t.scaler {
            // The spatial scaler reads neither; the temporal one the depth checked above.
            let depth = world_depth
                .or(own_depth.map(|(d, _)| d))
                .unwrap_or(&t.color);
            let fx_frame = horizon_metalfx::Frame {
                color: &t.color,
                depth,
                motion: &t.motion,
                exposure: &self.exposure,
                output: &t.upscaled,
                render: t.render,
                jitter,
                // The motion vectors are in UV: MetalFX's are in render pixels.
                motion_scale: [0, 1].map(|i| t.render[i] as f32 * self.motion_sign[i]),
                reset: frame.reset,
            };
            match scaler.encode(device, &fx_frame) {
                Ok((commands, time)) => {
                    let world = std::mem::replace(
                        encoder,
                        device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
                            label: Some("Horizon frame after MetalFX"),
                        }),
                    );
                    uploads.finish(&world);
                    let mut ahead = self.ahead.lock().unwrap_or_else(|e| e.into_inner());
                    ahead.push(world.finish());
                    ahead.push(commands);
                    drop(ahead);
                    let mut status = self.status.lock().unwrap_or_else(|e| e.into_inner());
                    status.pending = Some(time);
                }
                Err(e) => self.log_once(format!("MetalFX failed to encode ({e})")),
            }
        }
        let (pipelines, label) = match t.path {
            Path::Stretch => (&self.stretch, "MetalFX stretch"),
            _ => (&self.output, "MetalFX output"),
        };
        pipelines.draw(device, encoder, onto, &t.output_group, label, timing);
    }
}

fn entry(binding: u32, resource: wgpu::BindingResource<'_>) -> wgpu::BindGroupEntry<'_> {
    wgpu::BindGroupEntry { binding, resource }
}
