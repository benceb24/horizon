use objc2::rc::Retained;
use objc2::runtime::{AnyClass, AnyObject, Bool, ProtocolObject, Sel};
use objc2::{Message, msg_send, sel};
use objc2_metal::{MTLCommandBuffer, MTLDevice, MTLPixelFormat, MTLTexture, MTLTextureUsage};

/// The colour MetalFX reads: linear light, which may pass 1.
pub const COLOR_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;
/// The motion vectors MetalFX reads.
pub const MOTION_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rg16Float;
/// The depth MetalFX reads.
pub const DEPTH_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;
/// What MetalFX writes: linear light at the output size.
pub const OUTPUT_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;

/// An Objective-C object kept in the renderer's structures, which wgpu's types make `Send` and
/// `Sync`.
struct Object<T: ?Sized + Message>(Retained<T>);
// SAFETY: the renderer uses these from one thread at a time; Metal's objects (devices, command
// buffers, MetalFX's scalers) may be used from any thread.
unsafe impl<T: ?Sized + Message> Send for Object<T> {}
unsafe impl<T: ?Sized + Message> Sync for Object<T> {}

/// Which MetalFX scaler.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// `MTLFXTemporalScaler`: jittered frames, depth and motion vectors, a history.
    Temporal,
    /// `MTLFXSpatialScaler`: one frame's colour.
    Spatial,
}

/// MetalFX on one device: its classes, and which scalers the device supports.
pub struct Library {
    device: Object<ProtocolObject<dyn MTLDevice>>,
    temporal: Option<&'static AnyClass>,
    spatial: Option<&'static AnyClass>,
    spatial_only: bool,
    scale_range: Option<(f32, f32)>,
}

/// Loads MetalFX into the process; its classes then resolve by name.
fn load_framework() -> Result<(), String> {
    const PATH: &std::ffi::CStr = c"/System/Library/Frameworks/MetalFX.framework/MetalFX";
    // SAFETY: a system framework, loaded once; its initialisers only register classes.
    let handle = unsafe { libc::dlopen(PATH.as_ptr(), libc::RTLD_NOW | libc::RTLD_GLOBAL) };
    if handle.is_null() {
        return Err("MetalFX.framework not found (macOS 13 or later has it)".into());
    }
    Ok(())
}

/// Whether `class` supports `device` (`+supportsDevice:`, macOS 13).
fn supports(class: &AnyClass, device: &ProtocolObject<dyn MTLDevice>) -> bool {
    // SAFETY: both scaler descriptors answer `+supportsDevice:` with a BOOL.
    let ok: Bool = unsafe { msg_send![class, supportsDevice: device] };
    ok.as_bool()
}

/// `+supportedInputContent{Min,Max}ScaleForDevice:` (macOS 14), where this OS has it.
fn class_scale(class: &AnyClass, device: &ProtocolObject<dyn MTLDevice>, max: bool) -> Option<f32> {
    let selector: Sel = if max {
        sel!(supportedInputContentMaxScaleForDevice:)
    } else {
        sel!(supportedInputContentMinScaleForDevice:)
    };
    // SAFETY: `respondsToSelector:` sent to a class object asks about its class methods.
    let has: Bool = unsafe { msg_send![class, respondsToSelector: selector] };
    if !has.as_bool() {
        return None;
    }
    // SAFETY: both take a device and return a float; the class answers them (checked above).
    let value: f32 = unsafe {
        if max {
            msg_send![class, supportedInputContentMaxScaleForDevice: device]
        } else {
            msg_send![class, supportedInputContentMinScaleForDevice: device]
        }
    };
    Some(value)
}

fn mtl_format(format: wgpu::TextureFormat) -> MTLPixelFormat {
    match format {
        wgpu::TextureFormat::Rgba16Float => MTLPixelFormat::RGBA16Float,
        wgpu::TextureFormat::Rg16Float => MTLPixelFormat::RG16Float,
        wgpu::TextureFormat::R16Float => MTLPixelFormat::R16Float,
        wgpu::TextureFormat::Depth32Float => MTLPixelFormat::Depth32Float,
        _ => MTLPixelFormat::Invalid,
    }
}

/// The Metal texture under a wgpu one.
fn raw_texture(
    texture: &wgpu::Texture,
) -> Result<Retained<ProtocolObject<dyn MTLTexture>>, String> {
    // SAFETY: the texture is only read for its handle, which is retained, never destroyed.
    let hal =
        unsafe { texture.as_hal::<wgpu::hal::api::Metal>() }.ok_or("a texture isn't on Metal")?;
    Ok(hal.raw_handle().retain())
}

fn sizes(render: [u32; 2], output: [u32; 2]) -> String {
    format!("{}x{} -> {}x{}", render[0], render[1], output[0], output[1])
}

impl Library {
    /// MetalFX on `device`, its temporal scaler unless `spatial_only` asks for the spatial one
    /// or the device has none; an error says why it can't run.
    pub fn new(device: &wgpu::Device, spatial_only: bool) -> Result<Self, String> {
        // SAFETY: the device is only read for its handle, which is retained.
        let mtl_device = unsafe { device.as_hal::<wgpu::hal::api::Metal>() }
            .map(|d| d.raw_device().clone())
            .ok_or("the renderer is not on Metal")?;
        load_framework()?;
        let temporal =
            AnyClass::get(c"MTLFXTemporalScalerDescriptor").filter(|c| supports(c, &mtl_device));
        let spatial =
            AnyClass::get(c"MTLFXSpatialScalerDescriptor").filter(|c| supports(c, &mtl_device));
        let name = mtl_device.name().to_string();
        if temporal.is_none() && spatial.is_none() {
            return Err(format!("{name} supports neither MetalFX scaler"));
        }
        if temporal.is_none() && !spatial_only {
            log::warn!(
                "Horizon renderer: MetalFX's temporal scaler doesn't support {name}; using the spatial one"
            );
        }
        let spatial_only = spatial_only || temporal.is_none();
        if spatial_only && spatial.is_none() {
            return Err(format!("MetalFX's spatial scaler doesn't support {name}"));
        }
        let scale_range = temporal.and_then(|c| {
            Some((
                class_scale(c, &mtl_device, false)?,
                class_scale(c, &mtl_device, true)?,
            ))
        });
        Ok(Self {
            device: Object(mtl_device),
            temporal,
            spatial,
            spatial_only,
            scale_range,
        })
    }

    /// Whether only the spatial scaler runs (asked for, or the device has no temporal one).
    pub fn spatial_only(&self) -> bool {
        self.spatial_only
    }

    /// The log's line: the scaler and the device, and the temporal scaler's input scale range
    /// where the OS reports it.
    pub fn describe(&self) -> String {
        let scaler = if self.spatial_only {
            "MetalFX spatial (MTLFXSpatialScaler)"
        } else {
            "MetalFX temporal (MTLFXTemporalScaler)"
        };
        let range = self.scale_range.map_or(String::new(), |(min, max)| {
            format!(", input scale {min:.2}..{max:.2}")
        });
        format!("{scaler} on {}{range}", self.device.0.name())
    }

    /// A scaler from `render` to `output`, the temporal one first unless spatial-only, then the
    /// spatial one; `None` (logged) where neither can be made for these sizes.
    pub fn scaler(&self, render: [u32; 2], output: [u32; 2]) -> Option<Scaler> {
        let device = &*self.device.0;
        let w = |s: [u32; 2]| s[0].max(1) as usize;
        let h = |s: [u32; 2]| s[1].max(1) as usize;
        if let Some(class) = self.temporal.filter(|_| !self.spatial_only) {
            // SAFETY: MTLFXTemporalScalerDescriptor's properties and factory (macOS 13), each
            // with its declared type; `new…` hands over a retained object or nil.
            let scaler: Option<Retained<AnyObject>> = unsafe {
                let desc: Retained<AnyObject> = msg_send![class, new];
                let d = &*desc;
                let _: () = msg_send![d, setColorTextureFormat: mtl_format(COLOR_FORMAT)];
                let _: () = msg_send![d, setDepthTextureFormat: mtl_format(DEPTH_FORMAT)];
                let _: () = msg_send![d, setMotionTextureFormat: mtl_format(MOTION_FORMAT)];
                let _: () = msg_send![d, setOutputTextureFormat: mtl_format(OUTPUT_FORMAT)];
                let _: () = msg_send![d, setInputWidth: w(render)];
                let _: () = msg_send![d, setInputHeight: h(render)];
                let _: () = msg_send![d, setOutputWidth: w(output)];
                let _: () = msg_send![d, setOutputHeight: h(output)];
                let _: () = msg_send![d, setAutoExposureEnabled: Bool::NO];
                msg_send![d, newTemporalScalerWithDevice: device]
            };
            if let Some(scaler) = scaler {
                log::info!(
                    "Horizon renderer: MetalFX temporal scaler {}",
                    sizes(render, output)
                );
                return Some(Scaler {
                    kind: Kind::Temporal,
                    object: Object(scaler),
                });
            }
            log::warn!(
                "Horizon renderer: MetalFX's temporal scaler refused {}{}; trying the spatial one",
                sizes(render, output),
                self.scale_range.map_or(String::new(), |(min, max)| format!(
                    " (it takes input scales {min:.2}..{max:.2})"
                ))
            );
        }
        if let Some(class) = self.spatial {
            // SAFETY: MTLFXSpatialScalerDescriptor's properties and factory (macOS 13);
            // colorProcessingMode is an NSInteger, 2 being HDR: linear light that may pass 1.
            let scaler: Option<Retained<AnyObject>> = unsafe {
                let desc: Retained<AnyObject> = msg_send![class, new];
                let d = &*desc;
                let _: () = msg_send![d, setColorTextureFormat: mtl_format(COLOR_FORMAT)];
                let _: () = msg_send![d, setOutputTextureFormat: mtl_format(OUTPUT_FORMAT)];
                let _: () = msg_send![d, setInputWidth: w(render)];
                let _: () = msg_send![d, setInputHeight: h(render)];
                let _: () = msg_send![d, setOutputWidth: w(output)];
                let _: () = msg_send![d, setOutputHeight: h(output)];
                let _: () = msg_send![d, setColorProcessingMode: 2isize];
                msg_send![d, newSpatialScalerWithDevice: device]
            };
            if let Some(scaler) = scaler {
                log::info!(
                    "Horizon renderer: MetalFX spatial scaler {}",
                    sizes(render, output)
                );
                return Some(Scaler {
                    kind: Kind::Spatial,
                    object: Object(scaler),
                });
            }
            log::warn!(
                "Horizon renderer: MetalFX's spatial scaler refused {} too",
                sizes(render, output)
            );
        }
        None
    }
}

/// One frame's textures and numbers for a scaler. The temporal scaler reads all of them; the
/// spatial one `color` and `output` alone.
pub struct Frame<'a> {
    /// Linear light at the render size, `COLOR_FORMAT`.
    pub color: &'a wgpu::Texture,
    /// Reversed depth at the render size, `DEPTH_FORMAT`: the world's own, or a copy of it.
    /// Unread by the spatial scaler.
    pub depth: &'a wgpu::Texture,
    /// Motion vectors at the render size, `MOTION_FORMAT`: where each pixel was last frame,
    /// times `motion_scale` in render pixels.
    pub motion: &'a wgpu::Texture,
    /// 1x1 `R16Float`: the exposure.
    pub exposure: &'a wgpu::Texture,
    /// MetalFX's output, `OUTPUT_FORMAT` at the output size.
    pub output: &'a wgpu::Texture,
    pub render: [u32; 2],
    /// The jitter in render pixels.
    pub jitter: [f32; 2],
    pub motion_scale: [f32; 2],
    /// The history is unusable: a cut, a resize, the first frame.
    pub reset: bool,
}

/// The wgpu usages behind the Metal ones MetalFX asks of each of its textures
/// (`Scaler::usages`): `ShaderRead` is `TEXTURE_BINDING`, `ShaderWrite` `STORAGE_BINDING`,
/// `RenderTarget` `RENDER_ATTACHMENT`, as wgpu's Metal backend maps them back.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Usages {
    pub color: wgpu::TextureUsages,
    pub depth: wgpu::TextureUsages,
    pub motion: wgpu::TextureUsages,
    pub output: wgpu::TextureUsages,
}

impl Default for Usages {
    fn default() -> Self {
        let none = wgpu::TextureUsages::empty();
        Self {
            color: none,
            depth: none,
            motion: none,
            output: none,
        }
    }
}

fn wgpu_usage(usage: MTLTextureUsage) -> wgpu::TextureUsages {
    let mut out = wgpu::TextureUsages::empty();
    out.set(
        wgpu::TextureUsages::TEXTURE_BINDING,
        usage.contains(MTLTextureUsage::ShaderRead),
    );
    out.set(
        wgpu::TextureUsages::STORAGE_BINDING,
        usage.contains(MTLTextureUsage::ShaderWrite),
    );
    out.set(
        wgpu::TextureUsages::RENDER_ATTACHMENT,
        usage.contains(MTLTextureUsage::RenderTarget),
    );
    out
}

/// A MetalFX scaler for one render and output size.
pub struct Scaler {
    kind: Kind,
    object: Object<AnyObject>,
}

/// The GPU time of a scaler's command buffer, read once it has run.
pub struct GpuTime(Object<ProtocolObject<dyn MTLCommandBuffer>>);

/// What [`GpuTime::poll`] found.
pub enum GpuState {
    Pending,
    /// It ran, taking this many milliseconds.
    Done(f32),
    /// The GPU reported an error.
    Failed,
}

impl GpuTime {
    pub fn poll(&self) -> GpuState {
        let buffer = &*self.0.0;
        // SAFETY: MTLCommandBuffer's `status` (an NSUInteger enum), `GPUStartTime` and
        // `GPUEndTime` (CFTimeInterval: doubles).
        let state: usize = unsafe { msg_send![buffer, status] };
        match state {
            // MTLCommandBufferStatusCompleted
            4 => {
                let (start, end): (f64, f64) = unsafe {
                    (
                        msg_send![buffer, GPUStartTime],
                        msg_send![buffer, GPUEndTime],
                    )
                };
                GpuState::Done(((end - start) * 1000.0) as f32)
            }
            // MTLCommandBufferStatusError
            5 => GpuState::Failed,
            _ => GpuState::Pending,
        }
    }
}

impl Scaler {
    pub fn kind(&self) -> Kind {
        self.kind
    }

    /// The usages it asks of its textures, as wgpu's: what the renderer gives them beside its
    /// own, and no more (`ShaderWrite` on a texture it doesn't need costs Apple GPUs' lossless
    /// compression of it). The spatial scaler reads no depth or motion.
    pub fn usages(&self) -> Usages {
        let s = &*self.object.0;
        // SAFETY: the scalers' `*TextureUsage` properties (macOS 13), each an MTLTextureUsage;
        // the spatial scaler has the colour's and the output's alone.
        unsafe {
            let color: MTLTextureUsage = msg_send![s, colorTextureUsage];
            let output: MTLTextureUsage = msg_send![s, outputTextureUsage];
            let (depth, motion): (MTLTextureUsage, MTLTextureUsage) = if self.kind == Kind::Temporal
            {
                (
                    msg_send![s, depthTextureUsage],
                    msg_send![s, motionTextureUsage],
                )
            } else {
                (MTLTextureUsage::Unknown, MTLTextureUsage::Unknown)
            };
            Usages {
                color: wgpu_usage(color),
                depth: wgpu_usage(depth),
                motion: wgpu_usage(motion),
                output: wgpu_usage(output),
            }
        }
    }

    /// The usages MetalFX asks of its textures, against those wgpu gave them; `depth` where
    /// the scaler's own is checked here (the world's is checked as each frame hands it over).
    pub fn check_usages(
        &self,
        color: &wgpu::Texture,
        depth: Option<&wgpu::Texture>,
        motion: &wgpu::Texture,
        output: &wgpu::Texture,
    ) -> Result<(), String> {
        let s = &*self.object.0;
        let check = |what: &str, texture: &wgpu::Texture, need: MTLTextureUsage| {
            let have = raw_texture(texture)?.usage();
            if have.contains(need) {
                Ok(())
            } else {
                Err(format!(
                    "MetalFX's {what} texture needs usage {:#x}, has {:#x}",
                    need.0, have.0
                ))
            }
        };
        // SAFETY: the scalers' `*TextureUsage` properties (macOS 13), each an MTLTextureUsage;
        // the spatial scaler has the colour's and the output's alone.
        unsafe {
            check("colour", color, msg_send![s, colorTextureUsage])?;
            check("output", output, msg_send![s, outputTextureUsage])?;
            if self.kind == Kind::Temporal {
                if let Some(depth) = depth {
                    check("depth", depth, msg_send![s, depthTextureUsage])?;
                }
                check("motion", motion, msg_send![s, motionTextureUsage])?;
            }
        }
        Ok(())
    }

    /// The scaler encoded for `frame` into a command buffer of its own, made on `device`, to
    /// submit after the commands that draw its inputs and before those that read its output
    /// (wgpu doesn't let one encoder mix raw commands with its own); with its GPU time.
    pub fn encode(
        &self,
        device: &wgpu::Device,
        frame: &Frame<'_>,
    ) -> Result<(wgpu::CommandBuffer, GpuTime), String> {
        let color = raw_texture(frame.color)?;
        let output = raw_texture(frame.output)?;
        let s = &*self.object.0;
        let width = frame.render[0].max(1) as usize;
        let height = frame.render[1].max(1) as usize;
        // SAFETY: the scalers' properties (macOS 13), each with its declared type; every
        // texture has the format and size the descriptor named and the usages
        // `check_usages` agreed. The scaler retains what it is given.
        unsafe {
            let _: () = msg_send![s, setColorTexture: &*color];
            let _: () = msg_send![s, setOutputTexture: &*output];
            let _: () = msg_send![s, setInputContentWidth: width];
            let _: () = msg_send![s, setInputContentHeight: height];
            if self.kind == Kind::Temporal {
                let depth = raw_texture(frame.depth)?;
                let motion = raw_texture(frame.motion)?;
                let exposure = raw_texture(frame.exposure)?;
                let _: () = msg_send![s, setDepthTexture: &*depth];
                let _: () = msg_send![s, setMotionTexture: &*motion];
                let _: () = msg_send![s, setExposureTexture: &*exposure];
                let _: () = msg_send![s, setPreExposure: 1.0f32];
                let _: () = msg_send![s, setJitterOffsetX: frame.jitter[0]];
                let _: () = msg_send![s, setJitterOffsetY: frame.jitter[1]];
                let _: () = msg_send![s, setMotionVectorScaleX: frame.motion_scale[0]];
                let _: () = msg_send![s, setMotionVectorScaleY: frame.motion_scale[1]];
                let _: () = msg_send![s, setDepthReversed: Bool::YES];
                let _: () = msg_send![s, setReset: Bool::new(frame.reset)];
            }
        }
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("MetalFX"),
        });
        // SAFETY: the raw command buffer is only encoded into, never ended or committed: wgpu
        // ends it at `finish` and the queue submits it. Nothing else touches the encoder while
        // the closure runs.
        let encoded = unsafe {
            encoder.as_hal_mut::<wgpu::hal::api::Metal, _, _>(|hal| {
                let buffer = hal?.raw_command_buffer()?;
                let _: () = msg_send![s, encodeToCommandBuffer: buffer];
                Some(buffer.retain())
            })
        };
        let buffer = encoded.ok_or("no Metal command buffer to encode into")?;
        Ok((encoder.finish(), GpuTime(Object(buffer))))
    }
}
