//! Far terrain through a pack's `dh_terrain` (docs/graphics.md, "Distant terrain"): with
//! `DISTANT_HORIZONS`, far tiles draw with `dh_terrain` into the same buffer and into far
//! terrain's own depth (`dhDepthTex`), and `gbuffers_terrain` leaves them out; without it, both
//! draw with `gbuffers_terrain` and `dhDepthTex` reads empty. The programs are ours.
use super::depth_test::{Gpu, SIZE, VERTEX, fixture_frame};
use super::*;
use crate::hud::HudBatch;
use wgpu::{TextureFormat as T, util::DeviceExt};

/// The pack's `final` over a near strip (left half) and a far tile's (right half): each half's
/// colour, `colortex0`'s red and green with blue where `dhDepthTex` holds far terrain. `None`
/// without a GPU.
fn halves(distant: bool) -> Option<[[u8; 3]; 2]> {
    let programs = [
        ("gbuffers_terrain", "1.0,0.0,0.0"),
        ("dh_terrain", "0.0,1.0,0.0"),
    ];
    frame_halves(distant, &programs, false)
}

/// As [`halves`], with these programs (name, fragment colour or, starting with `{`, the body
/// of `main`); `far_water`: the translucent list draws a far tile over the whole screen and
/// the solid list only the near strip.
fn frame_halves(distant: bool, programs: &[(&str, &str)], far_water: bool) -> Option<[[u8; 3]; 2]> {
    let Some(gpu) = Gpu::new() else {
        eprintln!("DISTANT_NO_ADAPTER");
        return None;
    };
    let program = |name: &str, rgb: &str| {
        [
            (
                format!("{name}.vsh"),
                "#version 120\nvoid main(){gl_Position=vec4(gl_Vertex.xy,0.0,1.0);}".to_owned(),
            ),
            (
                format!("{name}.fsh"),
                if rgb.starts_with('{') {
                    format!(
                        "#version 120\nuniform sampler2D depthtex0;uniform float viewWidth, viewHeight;\n\
                         /* DRAWBUFFERS:0 */\nvoid main(){rgb}"
                    )
                } else {
                    format!(
                        "#version 120\n/* DRAWBUFFERS:0 */\nvoid main(){{gl_FragData[0]=vec4({rgb},1.0);}}"
                    )
                },
            ),
        ]
    };
    let mut files = vec![
        ("final.vsh".to_owned(), VERTEX.to_owned()),
        (
            "final.fsh".to_owned(),
            "#version 120\nuniform sampler2D colortex0;uniform sampler2D dhDepthTex;varying vec2 uv;\
             const vec4 colortex0ClearColor = vec4(0.0, 0.0, 0.0, 1.0);\
             void main(){gl_FragColor=vec4(texture2D(colortex0,uv).rg,\
             texture2D(dhDepthTex,uv).r<1.0?1.0:0.0,1.0);}"
                .to_owned(),
        ),
    ];
    for (name, rgb) in programs {
        files.extend(program(name, rgb));
    }
    // The game's terrain inputs as far as far tiles are told apart (the instance's UV step) and
    // solid terrain is (the sprite layer's flag).
    let terrain = horizon_shaders::GbuffersInputs {
        declarations: "layout(location=0)in vec3 fixture_position;\n\
                       layout(location=1)in float fixture_far;\n"
            .into(),
        body: format!(
            "uint hz_v_layer={}u;float hz_uv_scale=fixture_far>0.5?0.03125:0.000030517578125;\n\
               hz_Vertex=vec4(fixture_position,1.0);hz_Color=vec4(1.0);hz_MultiTexCoord0=vec4(0.0);\
               hz_MultiTexCoord1=vec4(240.0);hz_MultiTexCoord2=vec4(240.0);hz_Normal=vec3(0.0,0.0,1.0);\n",
            crate::mesher::OPAQUE_LAYER
        ),
        ..Default::default()
    };
    let inputs = super::super::pack_atlas::game_terrain(Some(terrain), &[], true);
    const ATTRS: [wgpu::VertexAttribute; 2] = wgpu::vertex_attr_array![0=>Float32x3,1=>Float32];
    let layouts = [Some(wgpu::VertexBufferLayout {
        array_stride: 16,
        step_mode: wgpu::VertexStepMode::Vertex,
        attributes: &ATTRS,
    })];
    let color = gpu.texture(T::Rgba8Unorm);
    let depth = gpu.texture(T::Depth32Float);
    let mut macros = horizon_shaders::Macros::standard();
    if distant {
        macros.define_distant_horizons();
    }
    let world = World {
        atlas: None,
        material_maps: None,
        lightmap: color.clone(),
        terrain: Some(Geometry {
            buffers: &layouts,
            table: None,
            depth_write: true,
            atlas: None,
            material_maps: false,
            ids: None,
            cull: false,
        }),
        block_ids: &[],
        sprite_rects: &[],
        celestial: None,
        gui_size: SIZE,
        clouds: None,
        weather: false,
        hand: false,
    };
    let mut post = gpu.load_with(files, world, inputs, macros);
    let dh = if far_water {
        post.dh_water.is_some()
    } else {
        post.dh_terrain.is_some()
    };
    assert_eq!(dh, distant, "{:?}", post.notes);
    let mut vertices: Vec<f32> = Vec::new();
    let quads: &[(f32, f32, f32)] = if far_water {
        // The near strip, then the far tile's water over the whole screen.
        &[(-1.0, 0.0, 0.0), (-1.0, 1.0, 1.0)]
    } else {
        &[(-1.0, 0.0, 0.0), (0.0, 1.0, 1.0)]
    };
    for &(x0, x1, far) in quads {
        let corners = [[x0, -1.0], [x1, -1.0], [x1, 1.0], [x0, 1.0]];
        for corner in [0, 1, 2, 0, 2, 3] {
            let [x, y] = corners[corner];
            vertices.extend([x, y, 0.0, far]);
        }
    }
    let buffer = gpu
        .device
        .create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("Far terrain fixture"),
            contents: bytemuck::cast_slice(&vertices),
            usage: wgpu::BufferUsages::VERTEX,
        });
    let hud = HudBatch::scratch(SIZE);
    let frame = fixture_frame(&hud);
    let pixels = gpu.render(&mut post, &color, &depth, &frame, &mut |rp, list, _, _| {
        rp.set_vertex_buffer(0, buffer.slice(..));
        match list {
            TerrainList::Solid if far_water => rp.draw(0..6, 0..1),
            TerrainList::Solid => rp.draw(0..12, 0..1),
            TerrainList::Translucent if far_water => rp.draw(6..12, 0..1),
            _ => {}
        }
    });
    let half = |columns: std::ops::Range<usize>| {
        let [r, g, b, _] = pixels[columns.start];
        for x in columns.clone() {
            for y in 0..SIZE[1] as usize {
                let [pr, pg, pb, _] = pixels[y * SIZE[0] as usize + x];
                assert_eq!([pr, pg, pb], [r, g, b], "{columns:?} at ({x}, {y})");
            }
        }
        [r, g, b]
    };
    Some([half(0..8), half(8..16)])
}

#[test]
fn far_tiles_draw_with_dh_terrain_into_their_own_depth() {
    let _gpu = crate::gfx::test_gpu::lock();
    let Some(got) = halves(true) else { return };
    assert_eq!(got, [[255, 0, 0], [0, 255, 255]]);
}

#[test]
fn without_distant_horizons_far_tiles_stay_in_gbuffers_terrain() {
    let _gpu = crate::gfx::test_gpu::lock();
    let Some(got) = halves(false) else { return };
    assert_eq!(got, [[255, 0, 0], [255, 0, 0]]);
}

/// `dh_water` reads near terrain's depth in `depthtex0`, as Complementary's leaves out far water
/// over near terrain by it; a blank `depthtex0` drew far water over near water's floor, a
/// dark band where near chunks meet far tiles.
#[test]
fn dh_water_reads_near_terrains_depth() {
    let _gpu = crate::gfx::test_gpu::lock();
    let programs = [
        ("gbuffers_terrain", "1.0,0.0,0.0"),
        (
            "dh_water",
            "{if(texture2D(depthtex0,gl_FragCoord.xy/vec2(viewWidth,viewHeight)).r<1.0)discard;\
             gl_FragData[0]=vec4(0.0,1.0,0.0,1.0);}",
        ),
    ];
    let Some(got) = frame_halves(true, &programs, true) else {
        return;
    };
    // Blue: far water in `dhDepthTex`.
    assert_eq!(got, [[255, 0, 0], [0, 255, 255]]);
}
