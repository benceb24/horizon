//! FSR 3.1 under a `shaders/` pack. The pack runs at the render size (the Upscaling ratio's
//! share of the window) with FSR's sub-pixel offset in `gbufferProjection` and the hand's
//! projection (`PackPost::set_jitter`; far terrain's `dhProjection` keeps none, see
//! `pack_uniforms`), and its `final` draws its picture at that
//! size onto [`PackFsr::picture`]. FSR rebuilds that picture at the output size, and it goes
//! on to the frame (or frame generation's world image) before the hand and HUD.
//!
//! FSR takes the pack's finished picture, after `final`, not the light before its tone curve:
//! packs tone-map in a composite of their own choosing (Complementary Reimagined in
//! `composite5`), write it to any colortex, and read the buffers again in later composites
//! and `final` at the render size, so no buffer holds "the scene before tone mapping" a pack
//! of any make agrees on, and running `final` at the output size would have it read
//! render-sized buffers through the wrong texel sizes. `final` is the one picture every pack
//! makes. It is the 8-bit picture a `shaders/` pack shows (docs/hdr-passes.md: the frame under
//! one is SDR), so FSR decodes its gamma to light at paper white and encodes it again after,
//! as on any SDR frame. What the pack's `final` does per pixel (vignette, grain, chromatic
//! aberration) is upscaled with the rest; FSR's rectification keeps grain from smearing.
//!
//! The pack gives no motion vectors: FSR reconstructs the camera's from depth, which
//! `fs_depth` (pack_fsr.wgsl) merges from the pack's `depthtex0` and far terrain's
//! `dhDepthTex0` into the engine's reversed depth. The pack's first-person hand stays on the
//! screen however the camera turns: its motion is drawn as zero (FSR's `object_motion`).

use super::super::upload::Uploads;

/// `MC_HAND_DEPTH`'s squeeze (pack_hand.rs) puts the hand's window depth within 0.0625 of the
/// middle; the world there is nearer than a tenth of a block.
const HAND_WINDOW: f32 = 0.5 + 0.0625 + 1e-4;
/// Where FSR's depth is kept.
const DEPTH_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::R32Float;

/// `pack_fsr.wgsl`'s `Depths`.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
pub(super) struct Depths {
    pack: [f32; 2],
    distant: [f32; 2],
    engine: [f32; 2],
    has_distant: u32,
    hand: f32,
}

impl Depths {
    /// The pack's projection planes, far terrain's, and the engine's (near, far each).
    pub(super) fn new(pack: [f32; 2], distant: Option<[f32; 2]>, engine: [f32; 2]) -> Self {
        Self {
            pack: gl_depth_terms(pack),
            distant: gl_depth_terms(distant.unwrap_or(pack)),
            engine: engine_depth_terms(engine),
            has_distant: u32::from(distant.is_some()),
            hand: HAND_WINDOW,
        }
    }
}

/// A GL perspective's z terms `m22` and `m32` for `[near, far]`: GL's normalised depth `n` is
/// at the view distance `m32 / (n + m22)`.
pub(super) fn gl_depth_terms([near, far]: [f32; 2]) -> [f32; 2] {
    [(far + near) / (near - far), 2.0 * far * near / (near - far)]
}

/// The engine's reversed perspective (`gfx::projection`: glam's `perspective_rh` with `far`
/// as its near plane): the depth of a view distance `v` is `t[1] / v - t[0]`.
pub(super) fn engine_depth_terms([near, far]: [f32; 2]) -> [f32; 2] {
    let r = near / (far - near);
    [r, r * far]
}

/// What the pack draws its picture into for FSR, and FSR's depth and motion made from it.
pub(super) struct Targets {
    pub size: [u32; 2],
    pub format: wgpu::TextureFormat,
    /// The pack's `final` picture at the render size, in the frame's encoding.
    pub picture: wgpu::TextureView,
    pub depth: wgpu::TextureView,
    pub motion: wgpu::TextureView,
}

pub(super) struct PackFsr {
    layout: wgpu::BindGroupLayout,
    pipeline: wgpu::RenderPipeline,
    uniform: wgpu::Buffer,
    pub targets: Option<Targets>,
    /// The size there was no video memory for the targets at.
    failed: Option<([u32; 2], wgpu::TextureFormat)>,
}

impl PackFsr {
    pub(super) fn new(device: &wgpu::Device) -> Self {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("FSR 3.1 shader pack depth"),
            source: wgpu::ShaderSource::Wgsl(include_str!("pack_fsr.wgsl").into()),
        });
        let depth = |binding| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Texture {
                sample_type: wgpu::TextureSampleType::Depth,
                view_dimension: wgpu::TextureViewDimension::D2,
                multisampled: false,
            },
            count: None,
        };
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("FSR 3.1 shader pack depth"),
            entries: &[
                depth(0),
                depth(1),
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
            ],
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("FSR 3.1 shader pack depth"),
            bind_group_layouts: &[Some(&layout)],
            ..Default::default()
        });
        let target = |format| {
            Some(wgpu::ColorTargetState {
                format,
                blend: None,
                write_mask: wgpu::ColorWrites::ALL,
            })
        };
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("FSR 3.1 shader pack depth"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_full"),
                compilation_options: Default::default(),
                buffers: &[],
            },
            primitive: Default::default(),
            depth_stencil: None,
            multisample: Default::default(),
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_depth"),
                compilation_options: Default::default(),
                targets: &[
                    target(DEPTH_FORMAT),
                    target(super::super::frame_gen::motion::FORMAT),
                ],
            }),
            multiview_mask: None,
            cache: None,
        });
        Self {
            layout,
            pipeline,
            uniform: device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("FSR 3.1 shader pack depth"),
                size: std::mem::size_of::<Depths>() as u64,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            }),
            targets: None,
            failed: None,
        }
    }

    /// What the pack draws its picture onto at the render `size`, in `format` (the frame's),
    /// made on first use; `None` where there is no video memory for it.
    pub(super) fn picture(
        &mut self,
        device: &wgpu::Device,
        size: [u32; 2],
        format: wgpu::TextureFormat,
    ) -> Option<wgpu::TextureView> {
        if let Some(t) = &self.targets
            && t.size == size
            && t.format == format
        {
            return Some(t.picture.clone());
        }
        self.targets = None;
        if self.failed == Some((size, format)) {
            return None;
        }
        let validation = device.push_error_scope(wgpu::ErrorFilter::Validation);
        let memory = device.push_error_scope(wgpu::ErrorFilter::OutOfMemory);
        let texture = |label, format| {
            device
                .create_texture(&wgpu::TextureDescriptor {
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
                    usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                        | wgpu::TextureUsages::TEXTURE_BINDING,
                    view_formats: &[],
                })
                .create_view(&Default::default())
        };
        let targets = Targets {
            size,
            format,
            picture: texture("FSR 3.1 shader pack picture", format),
            depth: texture("FSR 3.1 shader pack depth", DEPTH_FORMAT),
            motion: texture(
                "FSR 3.1 shader pack hand motion",
                super::super::frame_gen::motion::FORMAT,
            ),
        };
        let error = pollster::block_on(memory.pop()).or(pollster::block_on(validation.pop()));
        if let Some(error) = error {
            log::warn!(
                "Horizon renderer: no video memory for FSR 3.1 under the shader pack at {size:?}; stretching its picture ({error})"
            );
            self.failed = Some((size, format));
            return None;
        }
        let picture = targets.picture.clone();
        self.targets = Some(targets);
        Some(picture)
    }

    /// Draws FSR's depth and the hand's motion from the pack's `depthtex0` (`pack_depth`) and
    /// far terrain's (`distant`), as `depths` describes them.
    pub(super) fn merge(
        &self,
        device: &wgpu::Device,
        uploads: &mut Uploads,
        encoder: &mut wgpu::CommandEncoder,
        pack_depth: &wgpu::TextureView,
        distant: Option<&wgpu::TextureView>,
        depths: Depths,
    ) {
        let Some(t) = &self.targets else { return };
        uploads.buffer(encoder, &self.uniform, 0, bytemuck::bytes_of(&depths));
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("FSR 3.1 shader pack depth"),
            layout: &self.layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(pack_depth),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(distant.unwrap_or(pack_depth)),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: self.uniform.as_entire_binding(),
                },
            ],
        });
        let attach = |view| {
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
            label: Some("FSR 3.1 shader pack depth"),
            color_attachments: &[attach(&t.depth), attach(&t.motion)],
            ..Default::default()
        });
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, &group, &[]);
        pass.draw(0..3, 0..1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The pack's GL depth of a point and the engine's reversed depth of it are both the same
    /// view distance read back: what `fs_depth` turns one into the other with.
    #[test]
    fn depth_terms_read_back_view_distance() {
        let (near, far) = (0.05f32, 512.0f32);
        let (p, _) = crate::gfx::pack_uniforms::pack_projection(70.0, 16.0 / 9.0, far);
        let [m22, m32] = gl_depth_terms([near, far]);
        let engine = glam::Mat4::perspective_rh(70f32.to_radians(), 16.0 / 9.0, far, near);
        let [r, rf] = engine_depth_terms([near, far]);
        for v in [0.1f32, 1.0, 10.0, 200.0, 500.0] {
            let clip = p * glam::Vec4::new(0.0, 0.0, -v, 1.0);
            let ndc = clip.z / clip.w;
            let back = m32 / (ndc + m22);
            assert!((back - v).abs() < v * 1e-3, "GL {v}: {back}");
            let clip = engine * glam::Vec4::new(0.0, 0.0, -v, 1.0);
            let ours = rf / v - r;
            assert!((clip.z / clip.w - ours).abs() < 1e-5, "engine {v}");
        }
    }
}
