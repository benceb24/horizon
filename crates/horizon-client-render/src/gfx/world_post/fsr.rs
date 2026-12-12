// This file is part of the FidelityFX SDK.
//
// Copyright (C) 2024 Advanced Micro Devices, Inc.
//
// Permission is hereby granted, free of charge, to any person obtaining a copy
// of this software and associated documentation files(the "Software"), to deal
// in the Software without restriction, including without limitation the rights
// to use, copy, modify, merge, publish, distribute, sublicense, and /or sell
// copies of the Software, and to permit persons to whom the Software is
// furnished to do so, subject to the following conditions :
//
// The above copyright notice and this permission notice shall be included in
// all copies or substantial portions of the Software.
//
// THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
// IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
// FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
// AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
// LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
// OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN
// THE SOFTWARE.

//! FSR 3.1's upscaler (AMD FidelityFX SDK 1.1.4, `ffx_fsr3upscaler*`, MIT), ported to WGSL
//! (`fsr.wgsl`): the second upscaler backend beside TAA (`super::TaaResources`), chosen by
//! Anti-aliasing's FSR 3.1.
//!
//! The passes and their order are `fsr3upscalerDispatch`'s, after the auto-generated
//! reactive mask (`ffxFsr3UpscalerContextGenerateReactiveMask`): prepare the inputs (dilate
//! the depth and motion vectors, reconstruct the previous frame's depth, the farthest depth
//! and the luma), the luminance pyramid, the shading change pyramid and the shading change,
//! the reactivity (disocclusion, motion divergence, accumulation, new locks), the luma
//! instability, the accumulation (Lanczos upsampling, rectification, locks), and RCAS.
//!
//! Horizon dispatches it as an engine with HDR input does (docs/hdr-passes.md rule 4): the
//! frame's gamma is decoded to linear light first and encoded again after, the exposure is
//! 1 at paper white, and the history keeps float light. What differs from AMD's, all forced
//! by WGSL or by Horizon:
//! - the motion vectors are the camera's, from the depth and the reprojection TAA uses,
//!   except where `frame_gen::motion` drew an entity's own (mobs and dropped items);
//! - images AMD updates with atomics, or reads and writes in one pass, are storage buffers
//!   (the reconstructed previous depth, the new locks);
//! - SPD's single-pass pyramids are a pass per level, and the luminance pyramid keeps only
//!   the farthest depth's half-size level, the one a fixed exposure reads: no auto exposure;
//! - no transparency and composition mask; the reactive mask is generated from a copy of
//!   the world before translucent terrain, particles, clouds and weather where the renderer
//!   made one this frame (`copy_opaque`), and is 0 elsewhere;
//! - textures are sized to the frame, so a change of size, like a camera cut, starts the
//!   history over instead of rescaling it;
//! - RCAS sharpens the tone-mapped history, so it keeps its limits above paper white, and
//!   runs a pixel a fragment in the output pass (`fs_output`), which draws straight onto the
//!   frame's target in its format with the gamma encoded, sharpened or not: no copy after;
//! - the world's colour is decoded to linear light once, at the render size, as the inputs
//!   are prepared, not in each of the accumulation's taps; the history's reprojection uses
//!   FSR1's Lanczos 2 approximation (AMD's `REPROJECT_USE_LANCZOS_TYPE` 2), not `sin`.
//! - the Upscaling Sharpness reaches RCAS in even steps (`super::sharpening_strength`), 0
//!   being no RCAS, 1 AMD's strongest, not through AMD's remap to stops.

use std::cell::{Cell, RefCell};

use super::upscaler::{Onto, OutputPipelines, Staged};

/// `fsr.wgsl`'s `Params`.
#[repr(C)]
#[derive(Clone, Copy, Debug, bytemuck::Pod, bytemuck::Zeroable)]
struct Params {
    reproject: [[f32; 4]; 4],
    device_to_view: [f32; 4],
    render_size: [i32; 2],
    upscale_size: [i32; 2],
    jitter: [f32; 2],
    previous_jitter: [f32; 2],
    downscale_factor: [f32; 2],
    jitter_sequence_length: f32,
    frame_index: f32,
    rcas_sharpness: f32,
    gamma: f32,
    reset: u32,
    has_reactive: u32,
}

/// The images of one or two channels, by the variable `fsr.wgsl` writes them through, and
/// how many channels each holds. `fsr.wgsl` declares them `rgba16float`, which every device
/// can write from a shader; where this one writes `r16float` and `rg16float` too (an adapter
/// specific format feature: Vulkan and Metal desktop GPUs have it), they get those instead,
/// at a half or a quarter of the memory traffic, the values the same.
const NARROW: [(&str, u32); 6] = [
    ("dilated_mv_out", 2),
    ("luma_out", 1),
    ("farthest_mip1_out", 1),
    ("spd_out", 2),
    ("shading_change_out", 1),
    ("luma_instability_out", 1),
];

/// The formats of the images `NARROW` lists: one channel's and two channels'.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Narrow {
    one: wgpu::TextureFormat,
    two: wgpu::TextureFormat,
}

impl Narrow {
    const WIDE: Self = Self {
        one: wgpu::TextureFormat::Rgba16Float,
        two: wgpu::TextureFormat::Rgba16Float,
    };
    const NARROW: Self = Self {
        one: wgpu::TextureFormat::R16Float,
        two: wgpu::TextureFormat::Rg16Float,
    };

    /// The narrow formats where `device` can write them from a shader, else `rgba16float`.
    fn of(device: &wgpu::Device) -> Self {
        if !(device.features()).contains(wgpu::Features::TEXTURE_ADAPTER_SPECIFIC_FORMAT_FEATURES) {
            return Self::WIDE;
        }
        let scope = device.push_error_scope(wgpu::ErrorFilter::Validation);
        for format in [Self::NARROW.one, Self::NARROW.two] {
            let _ = texture(device, "FSR 3.1 format probe", [1, 1], format, 1);
        }
        match pollster::block_on(scope.pop()) {
            None => Self::NARROW,
            Some(_) => Self::WIDE,
        }
    }

    /// `fsr.wgsl` with its `NARROW` images declared in these formats.
    fn source(self) -> String {
        let mut source = include_str!("fsr.wgsl").to_owned();
        if self == Self::WIDE {
            return source;
        }
        for (name, channels) in NARROW {
            let format = if channels == 1 {
                "r16float"
            } else {
                "rg16float"
            };
            let wide = format!("var {name}: texture_storage_2d<rgba16float, write>;");
            let narrow = format!("var {name}: texture_storage_2d<{format}, write>;");
            debug_assert!(source.contains(&wide), "{name}");
            source = source.replace(&wide, &narrow);
        }
        source
    }
}

/// The shading change pyramid's levels the shading change pass samples.
const SPD_LEVELS: u32 = 3;
/// Light the world's frame stores is in vanilla's gamma.
const GAMMA: f32 = 2.2;

struct Pipelines {
    autogen_reactive: wgpu::ComputePipeline,
    prepare_inputs: wgpu::ComputePipeline,
    luma_pyramid: wgpu::ComputePipeline,
    shading_change_pyramid_first: wgpu::ComputePipeline,
    shading_change_pyramid: wgpu::ComputePipeline,
    shading_change: wgpu::ComputePipeline,
    prepare_reactivity: wgpu::ComputePipeline,
    luma_instability: wgpu::ComputePipeline,
    accumulate: wgpu::ComputePipeline,
}

/// FSR 3.1's GPU resources, absent where the device can't compile its passes.
pub(super) struct Fsr {
    device: wgpu::Device,
    pipelines: Pipelines,
    /// `fs_output` onto the frame's target, and its bindings' layout.
    output: OutputPipelines,
    output_layout: wgpu::BindGroupLayout,
    /// The formats of its one- and two-channel images.
    narrow: Narrow,
    sampler: wgpu::Sampler,
    params: wgpu::Buffer,
}

/// What FSR keeps for one render and output size, beside the world's target: AMD's
/// internal resources, the ping-ponged ones in pairs written in turn.
pub(super) struct Targets {
    pub render: [u32; 2],
    pub output: [u32; 2],
    /// A copy of the world before translucent things, for the reactive mask.
    opaque: wgpu::Texture,
    opaque_view: wgpu::TextureView,
    /// `copy_opaque` ran since the last resolve.
    opaque_copied: Cell<bool>,
    reactive: wgpu::TextureView,
    /// What stands in for the entities' own motion vectors where none were drawn.
    no_motion: wgpu::TextureView,
    dilated_depth: wgpu::TextureView,
    dilated_mv: wgpu::TextureView,
    farthest_depth: wgpu::TextureView,
    farthest_mip1: wgpu::TextureView,
    luma: [wgpu::TextureView; 2],
    spd_all: wgpu::TextureView,
    spd_levels: Vec<(wgpu::TextureView, [u32; 2])>,
    shading_change: wgpu::TextureView,
    shading_change_size: [u32; 2],
    accumulation: [wgpu::TextureView; 2],
    reactive_masks: wgpu::TextureView,
    luma_history: [wgpu::TextureView; 2],
    luma_instability: wgpu::TextureView,
    upscaled: [wgpu::TextureView; 2],
    /// The world's colour in linear light at the render size, its alpha kept.
    linear: wgpu::TextureView,
    /// The output in the frame's encoding, where something reads it as a texture.
    pub(super) staged: Staged,
    rec_prev_depth: wgpu::Buffer,
    new_locks: wgpu::Buffer,
    /// The bindings of the last inputs resolved, a set for each history slot: made again only
    /// when the world's colour, depth or entity motion is another texture.
    groups: RefCell<Option<(GroupKey, [Option<Groups>; 2])>>,
}

/// What a frame's bindings depend on beyond the targets: the world's colour and depth, and the
/// entities' motion.
#[derive(Clone, PartialEq, Eq)]
struct GroupKey {
    color: wgpu::TextureView,
    depth: wgpu::TextureView,
    motion: wgpu::TextureView,
}

/// One history slot's bindings, a group per stage.
struct Groups {
    autogen: wgpu::BindGroup,
    prepare: wgpu::BindGroup,
    luma_pyramid: wgpu::BindGroup,
    pyramid: Vec<wgpu::BindGroup>,
    shading_change: wgpu::BindGroup,
    reactivity: wgpu::BindGroup,
    instability: wgpu::BindGroup,
    accumulate: wgpu::BindGroup,
    output: wgpu::BindGroup,
}

/// `ffxFsr3UpscalerGetJitterPhaseCount`: the jitter's phases for this ratio.
pub(super) fn jitter_phase_count(render_width: u32, display_width: u32) -> u32 {
    let ratio = display_width as f32 / render_width.max(1) as f32;
    ((8.0 * ratio * ratio) as u32).max(1)
}

/// `fsr3upscalerDispatch`'s `jitterPhaseCount` tracking: the length the locks fade over
/// moves toward `phases` by one a frame, and starts there after a reset.
pub(super) fn next_sequence_length(current: u32, phases: u32, reset: bool) -> u32 {
    if reset || current == 0 {
        phases
    } else {
        match phases.cmp(&current) {
            std::cmp::Ordering::Greater => current + 1,
            std::cmp::Ordering::Less => current - 1,
            std::cmp::Ordering::Equal => current,
        }
    }
}

/// `setupDeviceDepthToViewSpaceDepthParams` for inverted, finite depth, in blocks
/// (`viewSpaceToMetersFactor` 1).
pub(super) fn device_to_view(near: f32, far: f32, fov_y: f32, aspect: f32) -> [f32; 4] {
    let (f_min, f_max) = (near.max(far), near.min(far));
    let q = f_max / (f_min - f_max);
    let cot_half_fov = (0.5 * fov_y).cos() / (0.5 * fov_y).sin();
    [-q, q * f_min, aspect / cot_half_fov, 1.0 / cot_half_fov]
}

fn texture(
    device: &wgpu::Device,
    label: &str,
    size: [u32; 2],
    format: wgpu::TextureFormat,
    levels: u32,
) -> wgpu::Texture {
    device.create_texture(&wgpu::TextureDescriptor {
        label: Some(label),
        size: wgpu::Extent3d {
            width: size[0].max(1),
            height: size[1].max(1),
            depth_or_array_layers: 1,
        },
        mip_level_count: levels,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        // COPY_SRC: captures and a native pack's output may copy the output.
        usage: wgpu::TextureUsages::STORAGE_BINDING
            | wgpu::TextureUsages::TEXTURE_BINDING
            | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    })
}

fn storage(device: &wgpu::Device, label: &str, size: u64) -> wgpu::Buffer {
    device.create_buffer(&wgpu::BufferDescriptor {
        label: Some(label),
        size: size.max(4),
        usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    })
}

fn view(v: &wgpu::TextureView) -> wgpu::BindingResource<'_> {
    wgpu::BindingResource::TextureView(v)
}

fn whole(b: &wgpu::Buffer) -> wgpu::BindingResource<'_> {
    b.as_entire_binding()
}

impl Fsr {
    /// FSR's pipelines, or `None` (logged) where the device can't build them.
    pub(super) fn new(device: &wgpu::Device) -> Option<Self> {
        let narrow = Narrow::of(device);
        let validation = device.push_error_scope(wgpu::ErrorFilter::Validation);
        let internal = device.push_error_scope(wgpu::ErrorFilter::Internal);
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("FSR 3.1 upscaler"),
            source: wgpu::ShaderSource::Wgsl(narrow.source().into()),
        });
        let pipeline = |entry: &str| {
            device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                label: Some(entry),
                layout: None,
                module: &module,
                entry_point: Some(entry),
                compilation_options: Default::default(),
                cache: None,
            })
        };
        let pipelines = Pipelines {
            autogen_reactive: pipeline("autogen_reactive_pass"),
            prepare_inputs: pipeline("prepare_inputs_pass"),
            luma_pyramid: pipeline("luma_pyramid_pass"),
            shading_change_pyramid_first: pipeline("shading_change_pyramid_first_pass"),
            shading_change_pyramid: pipeline("shading_change_pyramid_pass"),
            shading_change: pipeline("shading_change_pass"),
            prepare_reactivity: pipeline("prepare_reactivity_pass"),
            luma_instability: pipeline("luma_instability_pass"),
            accumulate: pipeline("accumulate_pass"),
        };
        let sampled = |binding| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Texture {
                sample_type: wgpu::TextureSampleType::Float { filterable: false },
                view_dimension: wgpu::TextureViewDimension::D2,
                multisampled: false,
            },
            count: None,
        };
        let output_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("FSR 3.1 output"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                sampled(37),
                sampled(39),
            ],
        });
        let output = OutputPipelines::new(device, &module, &output_layout, "fs_output");
        // The format a frame without a pack draws onto, made now so a failure shows here.
        output.get(device, wgpu::TextureFormat::Rgba16Float, None);
        let internal = pollster::block_on(internal.pop());
        if let Some(e) = internal.or(pollster::block_on(validation.pop())) {
            log::warn!("Horizon renderer: FSR 3.1 upscaling unavailable ({e})");
            return None;
        }
        Some(Self {
            device: device.clone(),
            pipelines,
            output,
            output_layout,
            narrow,
            sampler: device.create_sampler(&wgpu::SamplerDescriptor {
                label: Some("FSR 3.1 linear clamp"),
                mag_filter: wgpu::FilterMode::Linear,
                min_filter: wgpu::FilterMode::Linear,
                mipmap_filter: wgpu::MipmapFilterMode::Linear,
                ..Default::default()
            }),
            params: device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("FSR 3.1 constants"),
                size: std::mem::size_of::<Params>() as u64,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            }),
        })
    }

    pub(super) fn device(&self) -> &wgpu::Device {
        &self.device
    }

    /// FSR's resources for the world drawn at `render` in `format` and shown at `output`.
    pub(super) fn targets(
        &self,
        render: [u32; 2],
        output: [u32; 2],
        format: wgpu::TextureFormat,
    ) -> Targets {
        let device = &self.device;
        let v = |t: wgpu::Texture| t.create_view(&Default::default());
        use wgpu::TextureFormat::{R32Float, Rgba8Unorm, Rgba16Float};
        let Narrow { one, two } = self.narrow;
        let half = render.map(|x| x / 2);
        let spd = texture(
            device,
            "FSR 3.1 shading change pyramid",
            half,
            two,
            SPD_LEVELS.min(half[0].max(half[1]).max(1).ilog2() + 1),
        );
        let spd_levels = (0..spd.mip_level_count())
            .map(|i| {
                let level = spd.create_view(&wgpu::TextureViewDescriptor {
                    base_mip_level: i,
                    mip_level_count: Some(1),
                    ..Default::default()
                });
                (level, half.map(|x| (x >> i).max(1)))
            })
            .collect();
        let opaque = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("FSR 3.1 opaque world"),
            size: wgpu::Extent3d {
                width: render[0].max(1),
                height: render[1].max(1),
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        let pair =
            |label: &str, size, format| [0, 1].map(|_| v(texture(device, label, size, format, 1)));
        let pixels = |s: [u32; 2]| u64::from(s[0].max(1)) * u64::from(s[1].max(1));
        Targets {
            render,
            output,
            opaque_view: opaque.create_view(&Default::default()),
            opaque,
            opaque_copied: Cell::new(false),
            reactive: v(texture(device, "FSR 3.1 reactive", render, Rgba8Unorm, 1)),
            no_motion: v(texture(device, "FSR 3.1 no motion", render, Rgba16Float, 1)),
            dilated_depth: v(texture(
                device,
                "FSR 3.1 dilated depth",
                render,
                R32Float,
                1,
            )),
            dilated_mv: v(texture(device, "FSR 3.1 dilated motion", render, two, 1)),
            farthest_depth: v(texture(
                device,
                "FSR 3.1 farthest depth",
                render,
                R32Float,
                1,
            )),
            farthest_mip1: v(texture(
                device,
                "FSR 3.1 farthest depth mip 1",
                half,
                one,
                1,
            )),
            luma: pair("FSR 3.1 luma", render, one),
            spd_all: spd.create_view(&Default::default()),
            spd_levels,
            shading_change: v(texture(device, "FSR 3.1 shading change", half, one, 1)),
            shading_change_size: half,
            accumulation: pair("FSR 3.1 accumulation", render, Rgba8Unorm),
            reactive_masks: v(texture(
                device,
                "FSR 3.1 dilated reactive masks",
                render,
                Rgba8Unorm,
                1,
            )),
            luma_history: pair("FSR 3.1 luma history", render, Rgba16Float),
            luma_instability: v(texture(device, "FSR 3.1 luma instability", render, one, 1)),
            upscaled: pair("FSR 3.1 history", output, Rgba16Float),
            linear: v(texture(
                device,
                "FSR 3.1 linear colour",
                render,
                Rgba16Float,
                1,
            )),
            staged: Staged::default(),
            rec_prev_depth: storage(device, "FSR 3.1 previous depth", pixels(render) * 4),
            new_locks: storage(device, "FSR 3.1 new locks", pixels(output) * 4),
            groups: RefCell::new(None),
        }
    }
}

impl Targets {
    /// Copies the world's colour (`color`, at the render size) before translucent things are
    /// drawn over it, for this frame's reactive mask.
    pub(super) fn copy_opaque(&self, encoder: &mut wgpu::CommandEncoder, color: &wgpu::Texture) {
        if color.size() != self.opaque.size() || color.format() != self.opaque.format() {
            return;
        }
        encoder.copy_texture_to_texture(
            color.as_image_copy(),
            self.opaque.as_image_copy(),
            color.size(),
        );
        self.opaque_copied.set(true);
    }
}

/// One dispatch: its stage's name, pipeline, bindings and workgroups.
type Step<'a> = (
    &'a str,
    &'a wgpu::ComputePipeline,
    &'a wgpu::BindGroup,
    (u32, u32),
);

/// Whether F3 times each of FSR's stages as a pass of its own, rather than FSR as one pass: on
/// macOS, where FSR runs far slower than elsewhere and the stage to blame is the question, or
/// with `HORIZON_FSR_TIMING=stages`. A frame timed this way splits FSR's compute pass in one per
/// stage; untimed frames keep the one pass.
fn stage_timing() -> bool {
    static STAGES: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *STAGES.get_or_init(|| match std::env::var("HORIZON_FSR_TIMING").as_deref() {
        Ok("stages") => true,
        Ok(_) => false,
        Err(_) => cfg!(target_os = "macos"),
    })
}

impl Fsr {
    /// History slot `i`'s bindings for `key`'s inputs into `t`.
    fn groups(&self, t: &Targets, key: &GroupKey, i: usize) -> Groups {
        let device = &self.device;
        let p = &self.pipelines;
        let params = || whole(&self.params);
        let sampler = || wgpu::BindingResource::Sampler(&self.sampler);
        let group = |layout: &wgpu::BindGroupLayout, entries: &[(u32, wgpu::BindingResource)]| {
            let entries: Vec<_> = entries
                .iter()
                .map(|(binding, resource)| wgpu::BindGroupEntry {
                    binding: *binding,
                    resource: resource.clone(),
                })
                .collect();
            device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("FSR 3.1"),
                layout,
                entries: &entries,
            })
        };
        let of = |pipeline: &wgpu::ComputePipeline| pipeline.get_bind_group_layout(0);
        let previous = 1 - i;
        Groups {
            autogen: group(
                &of(&p.autogen_reactive),
                &[
                    (0, params()),
                    (2, view(&key.color)),
                    (5, view(&t.opaque_view)),
                    (6, view(&t.reactive)),
                ],
            ),
            prepare: group(
                &of(&p.prepare_inputs),
                &[
                    (0, params()),
                    (2, view(&key.color)),
                    (3, view(&key.depth)),
                    (4, view(&key.motion)),
                    (8, view(&t.dilated_depth)),
                    (9, view(&t.dilated_mv)),
                    (10, whole(&t.rec_prev_depth)),
                    (11, view(&t.farthest_depth)),
                    (12, view(&t.luma[i])),
                    (38, view(&t.linear)),
                ],
            ),
            luma_pyramid: group(
                &of(&p.luma_pyramid),
                &[
                    (0, params()),
                    (15, view(&t.farthest_depth)),
                    (16, view(&t.farthest_mip1)),
                ],
            ),
            pyramid: (0..t.spd_levels.len())
                .map(|level| {
                    let out = (19, view(&t.spd_levels[level].0));
                    if level == 0 {
                        group(
                            &of(&p.shading_change_pyramid_first),
                            &[
                                (0, params()),
                                (14, view(&t.dilated_mv)),
                                (17, view(&t.luma[i])),
                                (18, view(&t.luma[previous])),
                                out,
                            ],
                        )
                    } else {
                        group(
                            &of(&p.shading_change_pyramid),
                            &[out, (20, view(&t.spd_levels[level - 1].0))],
                        )
                    }
                })
                .collect(),
            shading_change: group(
                &of(&p.shading_change),
                &[
                    (0, params()),
                    (1, sampler()),
                    (21, view(&t.spd_all)),
                    (22, view(&t.shading_change)),
                ],
            ),
            reactivity: group(
                &of(&p.prepare_reactivity),
                &[
                    (0, params()),
                    (1, sampler()),
                    (7, view(&t.reactive)),
                    (10, whole(&t.rec_prev_depth)),
                    (13, view(&t.dilated_depth)),
                    (14, view(&t.dilated_mv)),
                    (17, view(&t.luma[i])),
                    (23, view(&t.shading_change)),
                    (24, view(&t.accumulation[previous])),
                    (25, view(&t.accumulation[i])),
                    (26, view(&t.reactive_masks)),
                    (28, whole(&t.new_locks)),
                ],
            ),
            instability: group(
                &of(&p.luma_instability),
                &[
                    (0, params()),
                    (1, sampler()),
                    (14, view(&t.dilated_mv)),
                    (17, view(&t.luma[i])),
                    (27, view(&t.reactive_masks)),
                    (29, view(&t.luma_history[previous])),
                    (30, view(&t.luma_history[i])),
                    (31, view(&t.luma_instability)),
                ],
            ),
            accumulate: group(
                &of(&p.accumulate),
                &[
                    (0, params()),
                    (1, sampler()),
                    (14, view(&t.dilated_mv)),
                    (27, view(&t.reactive_masks)),
                    (28, whole(&t.new_locks)),
                    (32, view(&t.luma_instability)),
                    (33, view(&t.farthest_mip1)),
                    (34, view(&t.upscaled[previous])),
                    (35, view(&t.upscaled[i])),
                    (39, view(&t.linear)),
                ],
            ),
            output: group(
                &self.output_layout,
                &[
                    (0, params()),
                    (37, view(&t.upscaled[i])),
                    (39, view(&t.linear)),
                ],
            ),
        }
    }

    /// This frame upscaled onto `onto`: FSR's compute passes, then its output pass, which
    /// sharpens (RCAS) and encodes the history onto the target.
    pub(super) fn resolve(
        &self,
        uploads: &mut super::super::upload::Uploads,
        encoder: &mut wgpu::CommandEncoder,
        frame: &super::UpscaleFrame<'_>,
        t: &Targets,
        mut timing: Option<&mut super::super::pack_timing::PassTiming>,
        onto: Onto<'_, '_>,
    ) {
        let has_reactive = t.opaque_copied.replace(false);
        let render = t.render.map(|v| v as i32);
        let output = t.output.map(|v| v as i32);
        let [near, far, fov_y] = frame.projection;
        let params = Params {
            reproject: frame.reproject,
            device_to_view: device_to_view(
                near,
                far,
                fov_y,
                render[0] as f32 / render[1].max(1) as f32,
            ),
            render_size: render,
            upscale_size: output,
            jitter: frame.jitter_pixels,
            previous_jitter: if frame.reset {
                frame.jitter_pixels
            } else {
                frame.previous_jitter_pixels
            },
            downscale_factor: [0, 1].map(|i| render[i] as f32 / output[i].max(1) as f32),
            jitter_sequence_length: frame.jitter_sequence_length.max(1) as f32,
            frame_index: if frame.reset {
                0.0
            } else {
                frame.frames as f32
            },
            rcas_sharpness: frame.sharpness.map_or(0.0, super::sharpening_strength),
            gamma: GAMMA,
            reset: u32::from(frame.reset),
            has_reactive: u32::from(has_reactive),
        };
        uploads.buffer(encoder, &self.params, 0, bytemuck::bytes_of(&params));
        // AMD's "Clear Reconstructed Previous Nearest Depth", every frame: 0 is the farthest
        // inverted depth.
        encoder.clear_buffer(&t.rec_prev_depth, 0, None);
        let i = (frame.index % 2) as usize;
        let key = GroupKey {
            color: frame.color.clone(),
            depth: frame.depth.clone(),
            motion: frame.object_motion.unwrap_or(&t.no_motion).clone(),
        };
        let mut cache = t.groups.borrow_mut();
        if cache.as_ref().is_none_or(|(k, _)| *k != key) {
            *cache = Some((key.clone(), [None, None]));
        }
        let (_, slots) = cache.as_mut().expect("set above");
        let g = &*slots[i].get_or_insert_with(|| self.groups(t, &key, i));
        let p = &self.pipelines;
        let groups = |size: [u32; 2]| (size[0].div_ceil(8), size[1].div_ceil(8));
        let (rx, ry) = groups(t.render);
        let (ox, oy) = groups(t.output);
        let half = groups(t.render.map(|v| v / 2));
        // The dispatches in AMD's order, each with the name F3 times it under where stages are
        // timed (`stage_timing`).
        let mut steps: Vec<Step<'_>> = Vec::with_capacity(12);
        if has_reactive {
            steps.push(("reactive", &p.autogen_reactive, &g.autogen, (rx, ry)));
        }
        steps.push(("inputs", &p.prepare_inputs, &g.prepare, (rx, ry)));
        steps.push(("luma pyramid", &p.luma_pyramid, &g.luma_pyramid, half));
        for (level, (group, (_, size))) in g.pyramid.iter().zip(&t.spd_levels).enumerate() {
            let pipeline = if level == 0 {
                &p.shading_change_pyramid_first
            } else {
                &p.shading_change_pyramid
            };
            steps.push(("shading pyramid", pipeline, group, groups(*size)));
        }
        steps.push((
            "shading change",
            &p.shading_change,
            &g.shading_change,
            groups(t.shading_change_size),
        ));
        steps.push(("reactivity", &p.prepare_reactivity, &g.reactivity, (rx, ry)));
        steps.push((
            "luma instability",
            &p.luma_instability,
            &g.instability,
            (rx, ry),
        ));
        steps.push(("accumulate", &p.accumulate, &g.accumulate, (ox, oy)));
        let run = |pass: &mut wgpu::ComputePass<'_>, (_, pipeline, group, (x, y)): &Step<'_>| {
            if *x == 0 || *y == 0 {
                return;
            }
            pass.set_pipeline(pipeline);
            pass.set_bind_group(0, *group, &[]);
            pass.dispatch_workgroups(*x, *y, 1);
        };
        let staged = timing
            .as_ref()
            .is_some_and(|t| stage_timing() && t.recording());
        match timing.as_deref_mut() {
            Some(timing) if staged => {
                // A pass per stage, each timed: F3 lists `FSR 3.1 accumulate` and the others.
                let mut i = 0;
                while i < steps.len() {
                    let name = steps[i].0;
                    let label = format!("FSR 3.1 {name}");
                    let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
                        label: Some(&label),
                        timestamp_writes: timing.compute_writes(&label),
                    });
                    while i < steps.len() && steps[i].0 == name {
                        run(&mut pass, &steps[i]);
                        i += 1;
                    }
                }
            }
            timing => {
                let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
                    label: Some("FSR 3.1 upscaler"),
                    timestamp_writes: timing.and_then(|t| t.compute_writes("FSR 3.1")),
                });
                for step in &steps {
                    run(&mut pass, step);
                }
            }
        }
        self.output.draw(
            &self.device,
            encoder,
            onto,
            &g.output,
            "FSR 3.1 output",
            timing,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Both forms of the shader are valid: its images in `rgba16float`, and narrowed.
    #[test]
    fn shader_validates() {
        for narrow in [Narrow::WIDE, Narrow::NARROW] {
            let module = naga::front::wgsl::parse_str(&narrow.source()).unwrap();
            naga::valid::Validator::new(
                naga::valid::ValidationFlags::all(),
                naga::valid::Capabilities::empty(),
            )
            .validate(&module)
            .unwrap();
        }
    }

    /// `ffxFsr3UpscalerGetJitterPhaseCount` truncates `8 * ratio²`: 8 at Native AA, 18 at
    /// Quality, 23 at Balanced, 32 at Performance, 72 at Ultra Performance.
    #[test]
    fn jitter_phases_follow_the_sdk_for_each_quality_mode() {
        for (render, display, phases) in [
            (1920, 1920, 8),
            (1280, 1920, 18),
            (1129, 1920, 23),
            (960, 1920, 32),
            (640, 1920, 72),
        ] {
            assert_eq!(jitter_phase_count(render, display), phases, "{render}");
        }
    }

    /// After a reset the sequence starts at the phase count; a change of ratio walks to the
    /// new count a phase a frame.
    #[test]
    fn the_lock_sequence_walks_to_a_new_phase_count() {
        assert_eq!(next_sequence_length(0, 32, false), 32);
        assert_eq!(next_sequence_length(18, 32, true), 32);
        let mut length = 32;
        let mut seen = Vec::new();
        for _ in 0..3 {
            length = next_sequence_length(length, 30, false);
            seen.push(length);
        }
        assert_eq!(seen, [31, 30, 30]);
    }

    /// The view depth FSR works out of inverted depth is the distance along the view: the
    /// near plane at 1, the far one at 0.
    #[test]
    fn device_depth_maps_back_to_the_view_distance() {
        let (near, far) = (0.05, 512.0);
        let [c, e, ..] = device_to_view(near, far, 1.2, 16.0 / 9.0);
        let view = |depth: f32| e / (depth - c);
        assert!((view(1.0) - near).abs() < 1e-5);
        assert!((view(0.0) - far).abs() / far < 1e-4);
        // A point 10 blocks away, through the reversed projection Horizon draws with.
        let projection = glam::Mat4::perspective_rh(1.2, 16.0 / 9.0, far, near);
        let clip = projection * glam::Vec4::new(0.0, 0.0, -10.0, 1.0);
        assert!((view(clip.z / clip.w) - 10.0).abs() < 1e-3);
    }

    fn read_half(device: &wgpu::Device, queue: &wgpu::Queue, t: &wgpu::Texture) -> Vec<[f32; 4]> {
        let row = (t.width() * 8).next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT);
        let buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: u64::from(row * t.height()),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut encoder = device.create_command_encoder(&Default::default());
        encoder.copy_texture_to_buffer(
            t.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &buffer,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(row),
                    rows_per_image: None,
                },
            },
            t.size(),
        );
        queue.submit([encoder.finish()]);
        buffer.slice(..).map_async(wgpu::MapMode::Read, |_| {});
        device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
        let bytes = buffer.slice(..).get_mapped_range().unwrap();
        (0..t.height())
            .flat_map(|y| {
                let line = &bytes[(y * row) as usize..][..(t.width() * 8) as usize];
                line.chunks(8)
                    .map(|c| {
                        std::array::from_fn(|i| {
                            half::f16::from_le_bytes([c[2 * i], c[2 * i + 1]]).to_f32()
                        })
                    })
                    .collect::<Vec<_>>()
            })
            .collect()
    }

    /// On the float frame, a world of one colour above paper white comes out of FSR at the
    /// output size in that colour: the gamma is undone and redone around it, its history
    /// keeps light above 1, and RCAS leaves a flat picture alone — no NaN, nothing negative.
    #[test]
    fn a_flat_hdr_world_upscales_to_its_own_colour() {
        let _gpu = crate::gfx::test_gpu::lock();
        let Some((_, device, queue)) = crate::gfx::test_gpu::optional_device() else {
            eprintln!("FSR 3.1 GPU skipped: no test device");
            return;
        };
        let mut post = super::super::Post::new(&device, wgpu::TextureFormat::Rgba16Float);
        post.taa = post.supports_taa();
        if !post.taa {
            eprintln!("FSR 3.1 GPU skipped: TAA unsupported");
            return;
        }
        if !post.set_fsr(&device, &queue, true) {
            eprintln!("FSR 3.1 GPU skipped: FSR unsupported");
            return;
        }
        post.upscale = 2.0;
        let window = [64, 36];
        let colour = [1.6f32, 0.5, 0.125];
        let mut output = None;
        for _ in 0..6 {
            post.jitter(window, true, false, glam::Mat4::IDENTITY, glam::DVec3::ZERO, None);
            post.set_projection(0.05, 512.0, 1.2);
            let (color, depth) = post.prepare(&device, window, true, false).unwrap();
            let mut encoder = device.create_command_encoder(&Default::default());
            encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: None,
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &color,
                    resolve_target: None,
                    depth_slice: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color {
                            r: f64::from(colour[0]),
                            g: f64::from(colour[1]),
                            b: f64::from(colour[2]),
                            a: 1.0,
                        }),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &depth,
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Clear(0.01),
                        store: wgpu::StoreOp::Store,
                    }),
                    stencil_ops: None,
                }),
                ..Default::default()
            });
            output = post.resolve_taa(&device, &queue, &mut encoder, None);
            queue.submit([encoder.finish()]);
        }
        assert!(post.fsr_active());
        let output = output.expect("FSR resolves the world");
        let texture = output.texture();
        assert_eq!([texture.width(), texture.height()], window);
        let pixels = read_half(&device, &queue, texture);
        for pixel in &pixels {
            for (got, want) in pixel.iter().zip(colour) {
                assert!(got.is_finite() && *got >= 0.0, "{pixel:?}");
                assert!(
                    (got - want).abs() <= want * 0.01 + 1e-3,
                    "{pixel:?} for {colour:?}"
                );
            }
        }
    }
}
