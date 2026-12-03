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

    /// Whether it submits the frame's encoder part way (MetalFX's own command buffer goes
    /// between the frame's halves): what must run ahead of the frame is submitted first.
    pub(super) fn splits_frame(&self) -> bool {
        !matches!(self, Self::Fsr(_))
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
        show: impl FnOnce(&wgpu::TextureView) -> wgpu::BindGroup,
    ) -> EngineTargets {
        match self {
            Self::Fsr(f) => EngineTargets::Fsr(f.targets(render, output, format, show)),
            #[cfg(target_os = "macos")]
            Self::MetalFx(m) => EngineTargets::MetalFx(m.targets(render, output, show)),
        }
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

    /// The upscaled world in the frame's encoding, `Rgba16Float` at the output size.
    pub(super) fn output_view(&self) -> &wgpu::TextureView {
        match self {
            Self::Fsr(t) => &t.output_view,
            #[cfg(target_os = "macos")]
            Self::MetalFx(t) => &t.output_view,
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

impl super::UpscalerBackend for Engine {
    type Target = EngineTargets;

    fn name(&self) -> &'static str {
        match self {
            Self::Fsr(f) => f.name(),
            #[cfg(target_os = "macos")]
            Self::MetalFx(m) => m.name(),
        }
    }

    fn resolve<'t>(
        &self,
        uploads: &mut super::super::upload::Uploads,
        encoder: &mut wgpu::CommandEncoder,
        frame: &super::UpscaleFrame<'_>,
        target: &'t EngineTargets,
        timing: Option<&mut super::super::pack_timing::PassTiming>,
    ) -> &'t wgpu::BindGroup {
        match (self, target) {
            (Self::Fsr(f), EngineTargets::Fsr(t)) => f.resolve(uploads, encoder, frame, t, timing),
            #[cfg(target_os = "macos")]
            (Self::MetalFx(m), EngineTargets::MetalFx(t)) => {
                m.resolve(uploads, encoder, frame, t, timing)
            }
            #[cfg(target_os = "macos")]
            _ => unreachable!("targets are made by the engine that resolves them"),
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
