//! Frame generation under a shaders/ pack (OptiFine/Iris format): the world's depth is the
//! pack's `depthtex0`, in GL's rows and window depth, with the first-person hand the pack drew
//! squeezed around the middle (`MC_HAND_DEPTH`). `convert` turns it into the depth frame
//! generation reads (Horizon's rows and reverse-Z), and `still` marks the pack's hand as
//! holding still on screen, as it turns with the camera (`pack_depth.wgsl`).

pub(super) struct PackDepth {
    depth: wgpu::RenderPipeline,
    still: wgpu::RenderPipeline,
    /// The converted depth at the pack's render size.
    target: Option<([u32; 2], wgpu::TextureView)>,
    /// The bind group of the last `depthtex0` read.
    group: Option<(wgpu::TextureView, wgpu::BindGroup)>,
}

const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;

impl PackDepth {
    pub(super) fn new(device: &wgpu::Device) -> Self {
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("Frame generation pack depth"),
            source: wgpu::ShaderSource::Wgsl(include_str!("pack_depth.wgsl").into()),
        });
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("Frame generation pack depth"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Float { filterable: false },
                    view_dimension: wgpu::TextureViewDimension::D2,
                    multisampled: false,
                },
                count: None,
            }],
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("Frame generation pack depth"),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let pipeline = |entry: &str, color: Option<wgpu::TextureFormat>| {
            let targets = [color.map(wgpu::ColorTargetState::from)];
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("Frame generation pack depth"),
                layout: Some(&pipeline_layout),
                vertex: wgpu::VertexState {
                    module: &module,
                    entry_point: Some("vs_full"),
                    compilation_options: Default::default(),
                    buffers: &[],
                },
                primitive: Default::default(),
                depth_stencil: color.is_none().then(|| wgpu::DepthStencilState {
                    format: FORMAT,
                    depth_write_enabled: Some(true),
                    depth_compare: Some(wgpu::CompareFunction::Always),
                    stencil: Default::default(),
                    bias: Default::default(),
                }),
                multisample: Default::default(),
                fragment: Some(wgpu::FragmentState {
                    module: &module,
                    entry_point: Some(entry),
                    compilation_options: Default::default(),
                    targets: if color.is_some() { &targets } else { &[] },
                }),
                multiview_mask: None,
                cache: None,
            })
        };
        Self {
            depth: pipeline("fs_depth", None),
            still: pipeline("fs_still", Some(super::motion::FORMAT)),
            target: None,
            group: None,
        }
    }

    fn group(&mut self, device: &wgpu::Device, pack_depth: &wgpu::TextureView) -> wgpu::BindGroup {
        if let Some((view, group)) = &self.group
            && view == pack_depth
        {
            return group.clone();
        }
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("Frame generation pack depth"),
            layout: &self.depth.get_bind_group_layout(0),
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::TextureView(pack_depth),
            }],
        });
        self.group = Some((pack_depth.clone(), group.clone()));
        group
    }

    /// The pack's `depthtex0` as frame generation's depth, at its size.
    pub(super) fn convert(
        &mut self,
        device: &wgpu::Device,
        encoder: &mut wgpu::CommandEncoder,
        pack_depth: &wgpu::TextureView,
    ) -> wgpu::TextureView {
        let texture = pack_depth.texture();
        let size = [texture.width(), texture.height()];
        if self.target.as_ref().is_none_or(|t| t.0 != size) {
            let view = device
                .create_texture(&wgpu::TextureDescriptor {
                    label: Some("Frame generation pack depth"),
                    size: wgpu::Extent3d {
                        width: size[0],
                        height: size[1],
                        depth_or_array_layers: 1,
                    },
                    mip_level_count: 1,
                    sample_count: 1,
                    dimension: wgpu::TextureDimension::D2,
                    format: FORMAT,
                    // COPY_SRC: read back in tests.
                    usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                        | wgpu::TextureUsages::TEXTURE_BINDING
                        | wgpu::TextureUsages::COPY_SRC,
                    view_formats: &[],
                })
                .create_view(&Default::default());
            self.target = Some((size, view));
        }
        let target = self.target.as_ref().expect("made above").1.clone();
        let group = self.group(device, pack_depth);
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("Frame generation pack depth"),
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: &target,
                depth_ops: Some(wgpu::Operations {
                    load: wgpu::LoadOp::Clear(0.0),
                    store: wgpu::StoreOp::Store,
                }),
                stencil_ops: None,
            }),
            ..Default::default()
        });
        pass.set_pipeline(&self.depth);
        pass.set_bind_group(0, &group, &[]);
        pass.draw(0..3, 0..1);
        drop(pass);
        target
    }

    /// Mark the pack's hand in `object_motion` (`motion::ObjectMotion::draw`'s) as still.
    pub(super) fn still(
        &mut self,
        device: &wgpu::Device,
        encoder: &mut wgpu::CommandEncoder,
        pack_depth: &wgpu::TextureView,
        object_motion: &wgpu::TextureView,
    ) {
        let group = self.group(device, pack_depth);
        let attachments = [Some(wgpu::RenderPassColorAttachment {
            view: object_motion,
            resolve_target: None,
            depth_slice: None,
            ops: wgpu::Operations {
                load: wgpu::LoadOp::Load,
                store: wgpu::StoreOp::Store,
            },
        })];
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("Frame generation pack hand"),
            color_attachments: &attachments,
            ..Default::default()
        });
        pass.set_pipeline(&self.still);
        pass.set_bind_group(0, &group, &[]);
        pass.draw(0..3, 0..1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A depth32 texture of `rows`, in the order the texture stores them.
    fn depth_texture(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        rows: &[[f32; 2]],
    ) -> wgpu::TextureView {
        let size = [2, rows.len() as u32];
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: None,
            size: wgpu::Extent3d {
                width: size[0],
                height: size[1],
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                | wgpu::TextureUsages::TEXTURE_BINDING
                | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        // Depth textures take no copies in: the texels are drawn from a float texture.
        let source = device.create_texture(&wgpu::TextureDescriptor {
            label: None,
            size: texture.size(),
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::R32Float,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        let texels: Vec<f32> = rows.iter().flatten().copied().collect();
        queue.write_texture(
            source.as_image_copy(),
            bytemuck::cast_slice(&texels),
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(8),
                rows_per_image: None,
            },
            source.size(),
        );
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: None,
            source: wgpu::ShaderSource::Wgsl(
                "@group(0) @binding(0) var t: texture_2d<f32>;
                @vertex fn vs(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
                    let uv = vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u));
                    return vec4<f32>(uv * 2.0 - 1.0, 0.0, 1.0);
                }
                @fragment fn fs(@builtin(position) p: vec4<f32>) -> @builtin(frag_depth) f32 {
                    return textureLoad(t, vec2<i32>(p.xy), 0).r;
                }"
                .into(),
            ),
        });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: None,
            layout: None,
            vertex: wgpu::VertexState {
                module: &module,
                entry_point: Some("vs"),
                compilation_options: Default::default(),
                buffers: &[],
            },
            primitive: Default::default(),
            depth_stencil: Some(wgpu::DepthStencilState {
                format: FORMAT,
                depth_write_enabled: Some(true),
                depth_compare: Some(wgpu::CompareFunction::Always),
                stencil: Default::default(),
                bias: Default::default(),
            }),
            multisample: Default::default(),
            fragment: Some(wgpu::FragmentState {
                module: &module,
                entry_point: Some("fs"),
                compilation_options: Default::default(),
                targets: &[],
            }),
            multiview_mask: None,
            cache: None,
        });
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &pipeline.get_bind_group_layout(0),
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::TextureView(
                    &source.create_view(&Default::default()),
                ),
            }],
        });
        let view = texture.create_view(&Default::default());
        let mut encoder = device.create_command_encoder(&Default::default());
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: &view,
                depth_ops: Some(wgpu::Operations {
                    load: wgpu::LoadOp::Clear(1.0),
                    store: wgpu::StoreOp::Store,
                }),
                stencil_ops: None,
            }),
            ..Default::default()
        });
        pass.set_pipeline(&pipeline);
        pass.set_bind_group(0, &group, &[]);
        pass.draw(0..3, 0..1);
        drop(pass);
        queue.submit([encoder.finish()]);
        view
    }

    #[test]
    fn shader_validates() {
        let module = naga::front::wgsl::parse_str(include_str!("pack_depth.wgsl")).unwrap();
        naga::valid::Validator::new(
            naga::valid::ValidationFlags::all(),
            naga::valid::Capabilities::empty(),
        )
        .validate(&module)
        .unwrap();
    }

    /// GL's bottom row becomes the top one and window depth becomes reverse-Z; the pack's
    /// hand (window depth 0.5 + 0.125 (t - 0.5)) is unsqueezed and its object motion is
    /// still, while the world's pixels keep the motion drawn before.
    #[test]
    fn depthtex0_becomes_reverse_z_and_the_hand_holds_still() {
        let Some((device, queue)) = super::super::optical_flow::tests::device() else {
            return;
        };
        // In GL's rows: the texture's first row is the screen's bottom, its last the top.
        // The screen's top-left texel is the hand at an unsqueezed window depth of 0.2.
        let hand = 0.5 + 0.125 * (0.2 - 0.5);
        let gl = depth_texture(&device, &queue, &[[0.9, 1.0], [hand, 0.75]]);
        let motion = device.create_texture(&wgpu::TextureDescriptor {
            label: None,
            size: wgpu::Extent3d {
                width: 2,
                height: 2,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: super::super::motion::FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let motion_view = motion.create_view(&Default::default());
        let mut pack = PackDepth::new(&device);
        let mut encoder = device.create_command_encoder(&Default::default());
        // Every pixel starts with a motion of its own (an entity's), (0.25, 0.25).
        let start = wgpu::Color {
            r: 0.25,
            g: 0.25,
            b: 1.0,
            a: 0.0,
        };
        encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &motion_view,
                resolve_target: None,
                depth_slice: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(start),
                    store: wgpu::StoreOp::Store,
                },
            })],
            ..Default::default()
        });
        let converted = pack.convert(&device, &mut encoder, &gl);
        pack.still(&device, &mut encoder, &gl, &motion_view);
        queue.submit([encoder.finish()]);
        let depth: Vec<f32> =
            super::super::optical_flow::tests::read(&device, &queue, converted.texture(), 4)
                .chunks(4)
                .map(|t| f32::from_le_bytes([t[0], t[1], t[2], t[3]]))
                .collect();
        // Screen rows, top first: GL's top row is the texture's first.
        let expected = [1.0 - 0.2, 1.0 - 0.75, 1.0 - 0.9, 0.0];
        for (got, want) in depth.iter().zip(expected) {
            assert!((got - want).abs() < 1e-5, "{depth:?}");
        }
        let texels: Vec<[f32; 4]> =
            super::super::optical_flow::tests::read(&device, &queue, &motion, 8)
                .chunks(8)
                .map(|t| {
                    std::array::from_fn(|c| {
                        half::f16::from_le_bytes([t[2 * c], t[2 * c + 1]]).to_f32()
                    })
                })
                .collect();
        assert_eq!(texels[0], [0.0, 0.0, 1.0, 0.0], "the hand");
        for t in &texels[1..] {
            assert_eq!(*t, [0.25, 0.25, 1.0, 0.0], "the world");
        }
    }
}
