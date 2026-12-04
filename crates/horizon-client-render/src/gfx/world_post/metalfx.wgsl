// The passes around Apple's MetalFX upscaler (`metalfx.rs`): one draws its inputs from the
// jittered world, the other turns its output back into the frame's encoding.
//
// - `fs_inputs` (render size): the world's colour decoded to linear light (docs/hdr-passes.md
//   rule 4), the motion vectors (the camera's from the depth and the reprojection FSR 3.1
//   uses, or an entity's own where `frame_gen::motion` drew one; UV, previous minus current,
//   y down, without the jitter) and, where the world's own depth texture can't be handed to
//   MetalFX (a shader pack's merged depth), the depth copied into one it can read.
//   `fs_inputs_colour` is the same without the depth.
// - `fs_output` (output size): MetalFX's linear light, sharpened by RCAS at the Upscaling
//   Sharpness (MetalFX has no sharpening of its own) and encoded in the frame's gamma again,
//   straight onto the frame's target in its format.
// - `fs_stretch` (output size): the linear colour stretched bilinearly, where neither MetalFX
//   scaler could be made for these sizes.

struct Params {
    // This frame's unjittered clip space to the previous frame's.
    reproject: mat4x4<f32>,
    render_size: vec2<f32>,
    // The jitter in render pixels, y down (FSR's jitterOffset).
    jitter: vec2<f32>,
    // The power the frame's colour is stored in (2.2: vanilla's gamma).
    gamma: f32,
    // RCAS's strength (`sharpening_strength`); 0: none.
    sharpness: f32,
    // 1: `object_motion` holds this frame's entity motion at the render size.
    has_object_motion: u32,
    _pad: u32,
};

@group(0) @binding(0) var<uniform> params: Params;
@group(0) @binding(1) var color_in: texture_2d<f32>;
@group(0) @binding(2) var depth_in: texture_2d<f32>;
@group(0) @binding(3) var object_motion: texture_2d<f32>;
@group(0) @binding(4) var upscaled: texture_2d<f32>;
@group(0) @binding(5) var linear_color: texture_2d<f32>;
@group(0) @binding(6) var linear_clamp: sampler;

const FP16_MAX: f32 = 65504.0;
const FP16_MIN: f32 = 6.10351562e-05;
// AMD's FSR_RCAS_LIMIT.
const RCAS_LIMIT: f32 = 0.1875;

@vertex
fn vs_full(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
    let uv = vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u));
    return vec4(uv * vec2(2.0, -2.0) + vec2(-1.0, 1.0), 0.0, 1.0);
}

// Half float's largest finite value, and nothing that isn't a finite, non-negative number
// (docs/hdr-passes.md rule 5).
fn sanitize(c: vec3<f32>) -> vec3<f32> {
    let bits = bitcast<vec3<u32>>(c);
    let finite = (bits & vec3(0x7f800000u)) != vec3(0x7f800000u);
    return clamp(select(vec3(0.0), c, finite), vec3(0.0), vec3(FP16_MAX));
}

fn decode(c: vec3<f32>) -> vec3<f32> {
    let v = sanitize(c);
    return select(vec3(0.0), pow(v, vec3(params.gamma)), v > vec3(0.0));
}

fn encode(c: vec3<f32>) -> vec3<f32> {
    let v = sanitize(c);
    return select(vec3(0.0), pow(v, vec3(1.0 / params.gamma)), v > vec3(0.0));
}

fn camera_motion(p: vec2<i32>, depth: f32) -> vec2<f32> {
    let size = params.render_size;
    let uv = (vec2<f32>(p) + 0.5) / size - params.jitter / size;
    let ndc = vec2(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0);
    let previous = params.reproject * vec4(ndc, depth, 1.0);
    if abs(previous.w) < 1e-6 {
        return vec2(0.0);
    }
    let previous_uv = vec2(0.5, -0.5) * previous.xy / previous.w + 0.5;
    return previous_uv - uv;
}

struct Inputs {
    @location(0) color: vec4<f32>,
    @location(1) motion: vec2<f32>,
    @builtin(frag_depth) depth: f32,
};

struct ColourInputs {
    @location(0) color: vec4<f32>,
    @location(1) motion: vec2<f32>,
};

fn inputs(p: vec2<i32>, depth: f32) -> ColourInputs {
    var motion = camera_motion(p, depth);
    if params.has_object_motion != 0u {
        let object = textureLoad(object_motion, p, 0);
        if object.z > 0.5 {
            motion = object.xy;
        }
    }
    let bits = bitcast<vec2<u32>>(motion);
    let finite = (bits & vec2(0x7f800000u)) != vec2(0x7f800000u);
    var out: ColourInputs;
    out.color = vec4(decode(textureLoad(color_in, p, 0).rgb), 1.0);
    out.motion = clamp(select(vec2(0.0), motion, finite), vec2(-1.0), vec2(1.0));
    return out;
}

@fragment
fn fs_inputs(@builtin(position) position: vec4<f32>) -> Inputs {
    let p = vec2<i32>(position.xy);
    let depth = clamp(textureLoad(depth_in, p, 0).r, 0.0, 1.0);
    let colour = inputs(p, depth);
    return Inputs(colour.color, colour.motion, depth);
}

// MetalFX reads the world's own depth texture: no copy of it.
@fragment
fn fs_inputs_colour(@builtin(position) position: vec4<f32>) -> ColourInputs {
    let p = vec2<i32>(position.xy);
    return inputs(p, clamp(textureLoad(depth_in, p, 0).r, 0.0, 1.0));
}

fn tonemap(c: vec3<f32>) -> vec3<f32> {
    return c / (max(max(0.0, c.r), max(c.g, c.b)) + 1.0);
}

fn inverse_tonemap(c: vec3<f32>) -> vec3<f32> {
    return c / max(FP16_MIN, 1.0 - max(c.r, max(c.g, c.b)));
}

fn load_upscaled(p: vec2<i32>) -> vec3<f32> {
    let size = vec2<i32>(textureDimensions(upscaled));
    return tonemap(sanitize(textureLoad(upscaled, clamp(p, vec2(0), size - 1), 0).rgb));
}

// FSR 3.1's RCAS (`fsr.wgsl`'s `rcas_pass`) on MetalFX's output, in the tone-mapped space.
fn rcas(p: vec2<i32>) -> vec3<f32> {
    let b = load_upscaled(p + vec2(0, -1));
    let d = load_upscaled(p + vec2(-1, 0));
    let e = load_upscaled(p);
    let f = load_upscaled(p + vec2(1, 0));
    let h = load_upscaled(p + vec2(0, 1));
    let b_l = b.b * 0.5 + (b.r * 0.5 + b.g);
    let d_l = d.b * 0.5 + (d.r * 0.5 + d.g);
    let e_l = e.b * 0.5 + (e.r * 0.5 + e.g);
    let f_l = f.b * 0.5 + (f.r * 0.5 + f.g);
    let h_l = h.b * 0.5 + (h.r * 0.5 + h.g);
    let range = max(max(max(b_l, d_l), max(e_l, f_l)), h_l) - min(min(min(b_l, d_l), min(e_l, f_l)), h_l);
    var nz = 0.25 * b_l + 0.25 * d_l + 0.25 * f_l + 0.25 * h_l - e_l;
    nz = select(0.0, clamp(abs(nz) / range, 0.0, 1.0), range > 0.0);
    nz = -0.5 * nz + 1.0;
    let mn4 = min(min(b, d), min(f, h));
    let mx4 = max(max(b, d), max(f, h));
    let hit_min = select(vec3(0.0), mn4 / (4.0 * mx4), mx4 > vec3(0.0));
    let hit_max = (1.0 - mx4) / (4.0 * mn4 - 4.0);
    let lobe_rgb = max(-hit_min, hit_max);
    var lobe = max(-RCAS_LIMIT, min(max(max(lobe_rgb.r, lobe_rgb.g), lobe_rgb.b), 0.0)) * params.sharpness;
    lobe *= nz;
    let rcp_l = 1.0 / (4.0 * lobe + 1.0);
    var c = (lobe * b + lobe * d + lobe * h + lobe * f + e) * rcp_l;
    c = clamp(c, vec3(0.0), max(max(mx4, e), vec3(0.0)));
    c = min(c, vec3(1.0 - FP16_MIN));
    return inverse_tonemap(c);
}

@fragment
fn fs_output(@builtin(position) position: vec4<f32>) -> @location(0) vec4<f32> {
    let p = vec2<i32>(position.xy);
    var c: vec3<f32>;
    if params.sharpness > 0.0 {
        c = rcas(p);
    } else {
        let size = vec2<i32>(textureDimensions(upscaled));
        c = textureLoad(upscaled, clamp(p, vec2(0), size - 1), 0).rgb;
    }
    return vec4(encode(c), 1.0);
}

@fragment
fn fs_stretch(@builtin(position) position: vec4<f32>) -> @location(0) vec4<f32> {
    // `upscaled` is the output's size here, unwritten.
    let uv = position.xy / vec2<f32>(textureDimensions(upscaled));
    let c = textureSampleLevel(linear_color, linear_clamp, uv, 0.0).rgb;
    return vec4(encode(c), 1.0);
}
