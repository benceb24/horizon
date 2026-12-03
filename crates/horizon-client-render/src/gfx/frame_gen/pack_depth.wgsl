// Frame generation under a shaders/ pack: the pack's depthtex0 as the depth frame generation
// reads (`pack_depth.rs`). Pack buffers keep GL's rows (row 0 at the bottom) and GL's window
// depth; Horizon's reverse-Z depth is 1 - d for the same near and far planes (the pack's
// gbufferProjection is the world's).

@vertex
fn vs_full(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
    let uv = vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u));
    return vec4<f32>(uv * 2.0 - 1.0, 0.0, 1.0);
}

// A depth view read as an unfilterable float: naga's GLSL backend cannot `textureLoad` a
// depth texture, and the texel is the same value.
@group(0) @binding(0) var pack_depth: texture_2d<f32>;

// The first-person hand's window depth lies within MC_HAND_DEPTH / 2 of the middle (its
// projection scales depth by 0.125, `pack_hand.rs`): what packs tell the hand by. World
// geometry that near would be closer than a ninth of a block.
const HAND_DEPTH: f32 = 0.125;
const HAND_BELOW: f32 = 0.5 + HAND_DEPTH * 0.5 + 1e-5;

fn load(p: vec4<f32>) -> f32 {
    let size = vec2<i32>(textureDimensions(pack_depth));
    return textureLoad(pack_depth, vec2<i32>(i32(p.x), size.y - 1 - i32(p.y)), 0).r;
}

// Reverse-Z depth; the hand's at its depth without the scale, so it stays nearest.
@fragment
fn fs_depth(@builtin(position) p: vec4<f32>) -> @builtin(frag_depth) f32 {
    let d = load(p);
    if d < HAND_BELOW {
        return 1.0 - clamp(0.5 + (d - 0.5) / HAND_DEPTH, 0.0, 1.0);
    }
    return 1.0 - d;
}

// The hand turns with the camera: its pixels hold still on screen (an object motion of 0,
// `motion.wgsl`'s z = 1 marks it as the pixel's own), where the camera's motion would
// carry them across the screen.
@fragment
fn fs_still(@builtin(position) p: vec4<f32>) -> @location(0) vec4<f32> {
    if load(p) >= HAND_BELOW {
        discard;
    }
    return vec4(0.0, 0.0, 1.0, 0.0);
}
