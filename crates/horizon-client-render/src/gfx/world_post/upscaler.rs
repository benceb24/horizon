//! The engine behind Anti-aliasing's FSR 3.1 setting: AMD's FSR 3.1 (`fsr.rs`) everywhere,
//! Apple's MetalFX (`metalfx.rs`) by default on macOS, where FSR's compute passes run slowly.
//!
//! `HORIZON_UPSCALER` picks one: `fsr` (FSR 3.1), `metalfx` (MetalFX's temporal scaler, the
//! macOS default), `metalfx-spatial` (MetalFX's spatial scaler: no jitter, no history). An
//! engine the device can't run falls back to the next (temporal, spatial, FSR 3.1), and the
//! log says which runs and why.

use super::fsr;
#[cfg(target_os = "macos")]
use super::metalfx;

/// What `HORIZON_UPSCALER` asks for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Choice {
    Fsr,
    MetalFxTemporal,
    MetalFxSpatial,
}

impl Choice {
    /// The engine this platform uses when `HORIZON_UPSCALER` is unset.
    fn platform_default() -> Self {
        if cfg!(target_os = "macos") {
            Self::MetalFxTemporal
        } else {
            Self::Fsr
        }
    }

    /// `HORIZON_UPSCALER`'s value; `None` for an unknown one.
    fn parse(value: &str) -> Option<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "fsr" | "fsr3" | "fsr3.1" => Some(Self::Fsr),
            "metalfx" | "metalfx-temporal" => Some(Self::MetalFxTemporal),
            "metalfx-spatial" => Some(Self::MetalFxSpatial),
            _ => None,
        }
    }

    /// The choice from `HORIZON_UPSCALER` (`var`), or the platform's.
    fn from_env(var: Option<&str>) -> Self {
        match var {
            None => Self::platform_default(),
            Some(value) => Self::parse(value).unwrap_or_else(|| {
                log::warn!(
                    "Horizon renderer: HORIZON_UPSCALER={value} is not fsr, metalfx or metalfx-spatial; using the default"
                );
                Self::platform_default()
            }),
        }
    }
}

/// Where an upscaler's last pass draws: `view`, in `format`, at the output size. The pass
/// clears it and writes every pixel, so the picture lands on the frame's target with no copy
/// after it; `extra` draws in the same pass after it.
pub(in crate::gfx) struct Onto<'a, 'x> {
    pub view: &'a wgpu::TextureView,
    pub format: wgpu::TextureFormat,
    pub extra: Option<OutputExtra<'x>>,
}

/// What draws in the upscaler's output pass after the picture: the first-person hand, over a
/// depth attachment the pass clears (as the hand's own pass did), without a pass of its own.
pub(in crate::gfx) struct OutputExtra<'a> {
    pub depth: &'a wgpu::TextureView,
    pub depth_store: wgpu::StoreOp,
    pub draw: &'a mut dyn FnMut(&mut wgpu::RenderPass<'_>),
}

type OutputKey = (wgpu::TextureFormat, Option<wgpu::TextureFormat>);

/// A full-screen fragment pass's pipelines (`vs_full` and `entry`), one per target format and
/// depth attachment, each made the first time a frame draws onto that pair.
pub(super) struct OutputPipelines {
    module: wgpu::ShaderModule,
    layout: wgpu::PipelineLayout,
    entry: &'static str,
    made: std::sync::Mutex<Vec<(OutputKey, wgpu::RenderPipeline)>>,
}

impl OutputPipelines {
    pub(super) fn new(
        device: &wgpu::Device,
        module: &wgpu::ShaderModule,
        group: &wgpu::BindGroupLayout,
        entry: &'static str,
    ) -> Self {
        Self {
            module: module.clone(),
            layout: device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some(entry),
                bind_group_layouts: &[Some(group)],
                ..Default::default()
            }),
            entry,
            made: std::sync::Mutex::new(Vec::new()),
        }
    }

    /// The pipeline drawing onto `format`, with a `depth` attachment it neither tests nor
    /// writes.
    pub(super) fn get(
        &self,
        device: &wgpu::Device,
        format: wgpu::TextureFormat,
        depth: Option<wgpu::TextureFormat>,
    ) -> wgpu::RenderPipeline {
        let mut made = self.made.lock().unwrap_or_else(|e| e.into_inner());
        if let Some((_, pipeline)) = made.iter().find(|(key, _)| *key == (format, depth)) {
            return pipeline.clone();
        }
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some(self.entry),
            layout: Some(&self.layout),
            vertex: wgpu::VertexState {
                module: &self.module,
                entry_point: Some("vs_full"),
                compilation_options: Default::default(),
                buffers: &[],
            },
            primitive: Default::default(),
            depth_stencil: depth.map(|format| wgpu::DepthStencilState {
                format,
                depth_write_enabled: Some(false),
                depth_compare: Some(wgpu::CompareFunction::Always),
                stencil: Default::default(),
                bias: Default::default(),
            }),
            multisample: Default::default(),
            fragment: Some(wgpu::FragmentState {
                module: &self.module,
                entry_point: Some(self.entry),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend: None,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            multiview_mask: None,
            cache: None,
        });
        made.push(((format, depth), pipeline.clone()));
        pipeline
    }

    /// The output pass onto `onto`: `group` through this entry over the whole target, then
    /// what `onto.extra` draws.
    pub(super) fn draw(
        &self,
        device: &wgpu::Device,
        encoder: &mut wgpu::CommandEncoder,
        onto: Onto<'_, '_>,
        group: &wgpu::BindGroup,
        label: &str,
        timing: Option<&mut super::super::pack_timing::PassTiming>,
    ) {
        let Onto {
            view,
            format,
            extra,
        } = onto;
        let depth_format = extra.as_ref().map(|e| e.depth.texture().format());
        let pipeline = self.get(device, format, depth_format);
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some(label),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view,
                resolve_target: None,
                depth_slice: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: extra.as_ref().map(|e| {
                wgpu::RenderPassDepthStencilAttachment {
                    view: e.depth,
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Clear(0.0),
                        store: e.depth_store,
                    }),
                    stencil_ops: None,
                }
            }),
            timestamp_writes: timing.and_then(|t| t.writes(label)),
            ..Default::default()
        });
        pass.set_pipeline(&pipeline);
        pass.set_bind_group(0, group, &[]);
        pass.draw(0..3, 0..1);
        if let Some(extra) = extra {
            (extra.draw)(&mut pass);
        }
    }
}

/// What an engine resolves into when the frame can't take its output straight (a native pack
/// reads the world resolved, or the output isn't the target's size): the output in the
/// frame's encoding, `Rgba16Float` at the output size, made the first time it is asked for.
#[derive(Default)]
pub(super) struct Staged(std::sync::OnceLock<wgpu::TextureView>);

/// `Staged`'s format.
pub(super) const STAGED_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;

impl Staged {
    pub(super) fn view(&self, device: &wgpu::Device, size: [u32; 2]) -> &wgpu::TextureView {
        self.0.get_or_init(|| {
            device
                .create_texture(&wgpu::TextureDescriptor {
                    label: Some("Upscaler output"),
                    size: wgpu::Extent3d {
                        width: size[0].max(1),
                        height: size[1].max(1),
                        depth_or_array_layers: 1,
                    },
                    mip_level_count: 1,
                    sample_count: 1,
                    dimension: wgpu::TextureDimension::D2,
                    format: STAGED_FORMAT,
                    // COPY_SRC: captures and a native pack's output may copy the output.
                    usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                        | wgpu::TextureUsages::TEXTURE_BINDING
                        | wgpu::TextureUsages::COPY_SRC,
                    view_formats: &[],
                })
                .create_view(&Default::default())
        })
    }
}

/// The upscaler that runs in FSR 3.1's place.
pub(super) enum Engine {
    Fsr(fsr::Fsr),
    #[cfg(target_os = "macos")]
    MetalFx(metalfx::MetalFx),
}

/// An engine's resources for one render and output size.
pub(super) enum EngineTargets {
    Fsr(fsr::Targets),
    #[cfg(target_os = "macos")]
    MetalFx(metalfx::Targets),
}

impl Engine {
    /// The engine `HORIZON_UPSCALER` or the platform asks for, falling back to FSR 3.1 where the
    /// device can't run it; `None` (logged) where FSR can't be built either.
    pub(super) fn new(device: &wgpu::Device, queue: &wgpu::Queue) -> Option<Self> {
        let choice = Choice::from_env(std::env::var("HORIZON_UPSCALER").ok().as_deref());
        #[cfg(target_os = "macos")]
        if choice != Choice::Fsr {
            match metalfx::MetalFx::new(device, queue, choice == Choice::MetalFxSpatial) {
                Ok(fx) => {
                    log::info!("Horizon renderer: upscaler {}", fx.describe());
                    return Some(Self::MetalFx(fx));
                }
                Err(e) => log::warn!(
                    "Horizon renderer: MetalFX unavailable ({e}); upscaling with FSR 3.1"
                ),
            }
        }
        #[cfg(not(target_os = "macos"))]
        if choice != Choice::Fsr {
            log::warn!("Horizon renderer: MetalFX runs on macOS only; upscaling with FSR 3.1");
        }
        let _ = queue;
        let fsr = fsr::Fsr::new(device)?;
        log::info!(
            "Horizon renderer: upscaler FSR 3.1 (compute, {:?})",
            device.adapter_info().backend
        );
        Some(Self::Fsr(fsr))
    }

    pub(super) fn device(&self) -> &wgpu::Device {
        match self {
            Self::Fsr(f) => f.device(),
            #[cfg(target_os = "macos")]
            Self::MetalFx(m) => m.device(),
        }
    }

    /// The command buffers it finished part way through this frame (MetalFX: the frame up to
    /// its inputs, then its own), to submit in order ahead of the rest of the frame, together.
    pub(super) fn take_ahead(&self) -> Vec<wgpu::CommandBuffer> {
        match self {
            Self::Fsr(_) => Vec::new(),
            #[cfg(target_os = "macos")]
            Self::MetalFx(m) => m.take_ahead(),
        }
    }

    /// Whether the world is jittered for it: MetalFX's spatial scaler keeps no history.
    pub(super) fn jitters(&self) -> bool {
        match self {
            Self::Fsr(_) => true,
            #[cfg(target_os = "macos")]
            Self::MetalFx(m) => m.jitters(),
        }
    }

    /// The F3 screen's upscaler line: the engine, its sizes and, where known, its GPU time.
    pub(super) fn status(&self, target: Option<&EngineTargets>) -> String {
        match (self, target) {
            (Self::Fsr(_), Some(EngineTargets::Fsr(t))) => format!(
                "Upscaler: FSR 3.1 {}x{} -> {}x{}",
                t.render[0], t.render[1], t.output[0], t.output[1]
            ),
            (Self::Fsr(_), _) => "Upscaler: FSR 3.1".into(),
            #[cfg(target_os = "macos")]
            (Self::MetalFx(m), Some(EngineTargets::MetalFx(t))) => m.status(Some(t)),
            #[cfg(target_os = "macos")]
            (Self::MetalFx(m), _) => m.status(None),
        }
    }

    /// Resources for the world drawn at `render` in `format` and shown at `output`.
    pub(super) fn targets(
        &self,
        render: [u32; 2],
        output: [u32; 2],
        format: wgpu::TextureFormat,
    ) -> EngineTargets {
        match self {
            Self::Fsr(f) => EngineTargets::Fsr(f.targets(render, output, format)),
            #[cfg(target_os = "macos")]
            Self::MetalFx(m) => EngineTargets::MetalFx(m.targets(render, output)),
        }
    }

    /// This frame upscaled onto `onto` (its size the output's).
    pub(super) fn resolve(
        &self,
        uploads: &mut super::super::upload::Uploads,
        encoder: &mut wgpu::CommandEncoder,
        frame: &super::UpscaleFrame<'_>,
        target: &EngineTargets,
        timing: Option<&mut super::super::pack_timing::PassTiming>,
        onto: Onto<'_, '_>,
    ) {
        match (self, target) {
            (Self::Fsr(f), EngineTargets::Fsr(t)) => {
                f.resolve(uploads, encoder, frame, t, timing, onto);
            }
            #[cfg(target_os = "macos")]
            (Self::MetalFx(m), EngineTargets::MetalFx(t)) => {
                m.resolve(uploads, encoder, frame, t, timing, onto);
            }
            #[cfg(target_os = "macos")]
            _ => unreachable!("targets are made by the engine that resolves them"),
        }
    }

    /// This frame upscaled into the target's staged output (`Staged`), which it returns.
    pub(super) fn resolve_staged(
        &self,
        uploads: &mut super::super::upload::Uploads,
        encoder: &mut wgpu::CommandEncoder,
        frame: &super::UpscaleFrame<'_>,
        target: &EngineTargets,
        timing: Option<&mut super::super::pack_timing::PassTiming>,
    ) -> wgpu::TextureView {
        let view = target.staged().view(self.device(), target.output()).clone();
        let onto = Onto {
            view: &view,
            format: STAGED_FORMAT,
            extra: None,
        };
        self.resolve(uploads, encoder, frame, target, timing, onto);
        view
    }
}

impl EngineTargets {
    pub(super) fn output(&self) -> [u32; 2] {
        match self {
            Self::Fsr(t) => t.output,
            #[cfg(target_os = "macos")]
            Self::MetalFx(t) => t.output,
        }
    }

    fn staged(&self) -> &Staged {
        match self {
            Self::Fsr(t) => &t.staged,
            #[cfg(target_os = "macos")]
            Self::MetalFx(t) => &t.staged,
        }
    }

    /// Whether it reads a copy of the world before translucent things (FSR's reactive mask).
    pub(super) fn wants_opaque(&self) -> bool {
        matches!(self, Self::Fsr(_))
    }

    // The only variant off macOS.
    #[allow(irrefutable_let_patterns)]
    pub(super) fn copy_opaque(&self, encoder: &mut wgpu::CommandEncoder, color: &wgpu::Texture) {
        if let Self::Fsr(t) = self {
            t.copy_opaque(encoder, color);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `HORIZON_UPSCALER` names each engine in any case; unset or unknown is the platform's.
    #[test]
    fn the_upscaler_override_picks_an_engine_or_the_platform_default() {
        assert_eq!(Choice::from_env(Some("FSR")), Choice::Fsr);
        assert_eq!(Choice::from_env(Some("metalfx")), Choice::MetalFxTemporal);
        assert_eq!(
            Choice::from_env(Some(" metalfx-spatial ")),
            Choice::MetalFxSpatial
        );
        let default = if cfg!(target_os = "macos") {
            Choice::MetalFxTemporal
        } else {
            Choice::Fsr
        };
        assert_eq!(Choice::from_env(None), default);
        assert_eq!(Choice::from_env(Some("dlss")), default);
    }

    /// The passes around MetalFX are valid WGSL on every platform.
    #[test]
    fn metalfx_passes_validate() {
        let module = naga::front::wgsl::parse_str(include_str!("metalfx.wgsl")).unwrap();
        naga::valid::Validator::new(
            naga::valid::ValidationFlags::all(),
            naga::valid::Capabilities::empty(),
        )
        .validate(&module)
        .unwrap();
    }
}
