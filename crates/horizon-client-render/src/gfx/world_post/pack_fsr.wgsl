// FSR 3.1's depth and motion under a `shaders/` pack (pack_fsr.rs): the pack's `depthtex0`
// (GL's rows and window depth under `gbufferProjection`) and far terrain's `dhDepthTex0` (under
// `dhProjection`) become one reversed depth under the engine's projection, in the screen's rows,
// the depth FSR reconstructs the camera's motion from. The pack's first-person hand (window
// depth squeezed around the middle by `MC_HAND_DEPTH`) stays where it is on the screen: its
// motion is drawn as zero, and its depth as near.

struct Depths {
    // `gbufferProjection`'s and `dhProjection`'s z terms (m22, m32): GL's normalised depth
    // `n` is at the view distance `m32 / (n + m22)`.
    pack: vec2<f32>,
    distant: vec2<f32>,
    // The engine's reversed depth of a view distance `v`: `engine.y / v - engine.x`.
    engine: vec2<f32>,
    // 1 where `distant_depth` holds far terrain's depth.
    has_distant: u32,
    // Window depth below which a pixel is the pack's hand.
    hand: f32,
};

@group(0) @binding(0) var pack_depth: texture_depth_2d;
@group(0) @binding(1) var distant_depth: texture_depth_2d;
@group(0) @binding(2) var<uniform> depths: Depths;

// The view distance the hand's depth stands for: in front of everything else.
const HAND_DISTANCE: f32 = 0.1;

struct Out {
    @location(0) depth: vec4<f32>,
    @location(1) motion: vec4<f32>,
};

@vertex fn vs_full(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
    let p = vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u));
    return vec4(p * 2.0 - 1.0, 0.0, 1.0);
}

fn distance_of(window: f32, terms: vec2<f32>) -> f32 {
    return terms.y / (window * 2.0 - 1.0 + terms.x);
}

fn engine_depth(distance: f32) -> f32 {
    return max(depths.engine.y / distance - depths.engine.x, 0.0);
}

@fragment fn fs_depth(@builtin(position) at: vec4<f32>) -> Out {
    let size = vec2<i32>(textureDimensions(pack_depth));
    let p = vec2<i32>(at.xy);
    // The pack's rows are GL's: row 0 at the bottom.
    let gl = vec2(p.x, size.y - 1 - p.y);
    let window = textureLoad(pack_depth, gl, 0);
    var out: Out;
    out.motion = vec4(0.0);
    if window < depths.hand {
        out.depth = vec4(engine_depth(HAND_DISTANCE), 0.0, 0.0, 0.0);
        out.motion = vec4(0.0, 0.0, 1.0, 0.0);
        return out;
    }
    var depth = 0.0;
    if window < 1.0 {
        depth = engine_depth(distance_of(window, depths.pack));
    } else if depths.has_distant != 0u {
        let far = textureLoad(distant_depth, gl, 0);
        if far < 1.0 {
            depth = engine_depth(distance_of(far, depths.distant));
        }
    }
    out.depth = vec4(depth, 0.0, 0.0, 0.0);
    return out;
}
