//! Apple's MetalFX upscalers (macOS 13 and later), the macOS engine of Anti-aliasing's FSR 3.1
//! setting (`upscaler.rs`): `MTLFXTemporalScaler` takes the jittered world with its depth and
//! motion vectors, as FSR 3.1 does, and `MTLFXSpatialScaler` stands in where the temporal one
//! can't be made (no jitter then).
//!
//! The frame goes through three steps:
//! 1. `fs_inputs` (`metalfx.wgsl`, a wgpu pass at the render size): the world's colour decoded
//!    to linear light, the camera's motion vectors (an entity's own where `frame_gen::motion`
//!    drew one) and the depth copied into a depth texture of MetalFX's formats and usages.
//! 2. The frame's encoder is submitted, then a command buffer wgpu made for MetalFX alone
//!    (`CommandEncoder::as_hal_mut`; wgpu doesn't let one encoder mix its own commands with
//!    raw ones), then the frame carries on in a new encoder: the queue runs them in order.
//! 3. `fs_output` (a wgpu pass at the output size): MetalFX's linear light sharpened by RCAS
//!    at the Upscaling Sharpness and encoded in the frame's gamma again (docs/hdr-passes.md
//!    rule 4), into `output_view`, which the post pass shows as FSR's output.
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

use horizon_metalfx::{GpuState, GpuTime, Kind, Library, Scaler};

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
    queue: wgpu::Queue,
    library: Library,
    inputs: wgpu::RenderPipeline,
    output: wgpu::RenderPipeline,
    stretch: wgpu::RenderPipeline,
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
}

/// MetalFX's resources for one render and output size.
pub(super) struct Targets {
    pub render: [u32; 2],
    pub output: [u32; 2],
    color: wgpu::Texture,
    color_view: wgpu::TextureView,
    motion: wgpu::Texture,
    motion_view: wgpu::TextureView,
    depth: wgpu::Texture,
    depth_view: wgpu::TextureView,
    /// MetalFX's output, linear light at the output size.
    upscaled: wgpu::Texture,
    /// The upscaled world in the frame's encoding: `Rgba16Float` at the output size.
    pub output_view: wgpu::TextureView,
    output_group: wgpu::BindGroup,
    /// Bindings that show `output_view` (`Post::bind`).
    show: wgpu::BindGroup,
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
        let output = pipeline(
            device,
            &module,
            "fs_output",
            &[target(OUTPUT_FORMAT)],
            false,
        );
        let stretch = pipeline(
            device,
            &module,
            "fs_stretch",
            &[target(OUTPUT_FORMAT)],
            false,
        );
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
            queue: queue.clone(),
            library,
            inputs,
            output,
            stretch,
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

    /// MetalFX's resources for the world drawn at `render` and shown at `output`; `show`
    /// binds the output for `Post::draw_onto`.
    pub(super) fn targets(
        &self,
        render: [u32; 2],
        output: [u32; 2],
        show: impl FnOnce(&wgpu::TextureView) -> wgpu::BindGroup,
    ) -> Targets {
        use wgpu::TextureUsages as U;
        let device = &self.device;
        let input = U::RENDER_ATTACHMENT | U::TEXTURE_BINDING;
        let color = texture(device, "MetalFX colour", render, LINEAR_FORMAT, input);
        let motion = texture(device, "MetalFX motion", render, MOTION_FORMAT, input);
        let depth = texture(device, "MetalFX depth", render, DEPTH_FORMAT, input);
        let upscaled = texture(
            device,
            "MetalFX output",
            output,
            OUTPUT_FORMAT,
            U::STORAGE_BINDING | U::TEXTURE_BINDING | U::RENDER_ATTACHMENT,
        );
        // COPY_SRC: captures and a native pack's output may copy the output.
        let shown = texture(
            device,
            "MetalFX output, the frame's encoding",
            output,
            OUTPUT_FORMAT,
            U::RENDER_ATTACHMENT | U::TEXTURE_BINDING | U::COPY_SRC,
        );
        let v = |t: &wgpu::Texture| t.create_view(&Default::default());
        let (color_view, motion_view, depth_view, upscaled_view) =
            (v(&color), v(&motion), v(&depth), v(&upscaled));
        let output_view = v(&shown);
        let mut scaler = self.library.scaler(render, output);
        if let Some(s) = &scaler
            && let Err(e) = s.check_usages(&color, &depth, &motion, &upscaled)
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
                layout: &self.stretch.get_bind_group_layout(0),
                entries: &[
                    entry(4, wgpu::BindingResource::TextureView(&upscaled_view)),
                    entry(5, wgpu::BindingResource::TextureView(&color_view)),
                    entry(6, wgpu::BindingResource::Sampler(&self.sampler)),
                ],
            }),
            _ => device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("MetalFX output"),
                layout: &self.output.get_bind_group_layout(0),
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
            depth,
            depth_view,
            upscaled,
            show: show(&output_view),
            output_view,
            output_group,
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

    /// This frame through MetalFX: its inputs drawn, the frame's encoder submitted, MetalFX's
    /// command buffer after it, and its output encoded into `output_view` in a new encoder.
    pub(super) fn resolve<'t>(
        &self,
        uploads: &mut super::super::upload::Uploads,
        encoder: &mut wgpu::CommandEncoder,
        frame: &super::UpscaleFrame<'_>,
        t: &'t Targets,
        mut timing: Option<&mut super::super::pack_timing::PassTiming>,
    ) -> &'t wgpu::BindGroup {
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
        let inputs = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("MetalFX inputs"),
            layout: &self.inputs.get_bind_group_layout(0),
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
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &t.depth_view,
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Clear(0.0),
                        store: wgpu::StoreOp::Store,
                    }),
                    stencil_ops: None,
                }),
                timestamp_writes: timing
                    .as_deref_mut()
                    .and_then(|t| t.writes("MetalFX inputs")),
                ..Default::default()
            });
            pass.set_pipeline(&self.inputs);
            pass.set_bind_group(0, &inputs, &[]);
            pass.draw(0..3, 0..1);
        }
        if let Some(scaler) = &t.scaler {
            let fx_frame = horizon_metalfx::Frame {
                color: &t.color,
                depth: &t.depth,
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
                        device.create_command_encoder(&Default::default()),
                    );
                    uploads.finish(&world);
                    self.queue.submit([world.finish(), commands]);
                    let mut status = self.status.lock().unwrap_or_else(|e| e.into_inner());
                    status.pending = Some(time);
                }
                Err(e) => self.log_once(format!("MetalFX failed to encode ({e})")),
            }
        }
        let pipeline = match t.path {
            Path::Stretch => &self.stretch,
            _ => &self.output,
        };
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("MetalFX output"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &t.output_view,
                resolve_target: None,
                depth_slice: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                    store: wgpu::StoreOp::Store,
                },
            })],
            timestamp_writes: timing.and_then(|t| t.writes("MetalFX output")),
            ..Default::default()
        });
        pass.set_pipeline(pipeline);
        pass.set_bind_group(0, &t.output_group, &[]);
        pass.draw(0..3, 0..1);
        drop(pass);
        &t.show
    }
}

fn entry(binding: u32, resource: wgpu::BindingResource<'_>) -> wgpu::BindGroupEntry<'_> {
    wgpu::BindGroupEntry { binding, resource }
}
