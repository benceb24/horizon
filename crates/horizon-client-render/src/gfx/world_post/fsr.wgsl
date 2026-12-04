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

// FidelityFX SDK 1.1.4's FSR 3.1 upscaler (ffx_fsr3upscaler_*.h, the GLSL path, and
// ffx_fsr1.h's RCAS), ported to WGSL for Horizon with the options Horizon dispatches it
// with: HDR colour input, inverted finite depth, render-size motion vectors that aren't
// jittered, exposure 1 (paper white), no auto exposure, sharpening by RCAS. What differs
// from AMD's (fsr.rs lists why):
// - the frame's gamma is decoded to linear light before (`decode`) and encoded after;
// - the motion vectors are the camera's, from the depth and `reproject`, or an entity's
//   own where `object_motion` has one (`prepare_inputs_pass`);
// - the reconstructed previous depth (an image AMD updates with atomics) and the new
//   locks (an image it reads and writes in one pass) are storage buffers;
// - SPD's single-pass pyramids are a pass per level, and the luminance pyramid keeps the
//   only level a fixed exposure reads, the farthest depth's half-size mip;
// - images are r32float, rgba16float or rgba8unorm (r16f, r8 and rg16f
//   can't be storage everywhere);
// - out-of-bounds loads, empty divisions and an out-of-range local array index that
//   AMD's hardware turns into 0 are made explicit;
// - RCAS sharpens the history tone-mapped (`c / (1 + max)`), so light above paper white
//   keeps its sharpening limits, and the output is clamped to half float's range; it runs in
//   `fs_output`, the fragment pass that encodes the history onto the frame's target;
// - the colour is decoded once, at render size, in `prepare_inputs_pass` (`linear_color`),
//   and the history is reprojected with FSR1's Lanczos 2 approximation.

struct Params {
    // This frame's unjittered clip space to the previous frame's.
    reproject: mat4x4<f32>,
    // fDeviceToViewDepth: inverted finite depth, in blocks (metres).
    device_to_view: vec4<f32>,
    render_size: vec2<i32>,
    upscale_size: vec2<i32>,
    // FSR's jitterOffset: render pixels, y down.
    jitter: vec2<f32>,
    previous_jitter: vec2<f32>,
    // Render size over upscale size.
    downscale_factor: vec2<f32>,
    jitter_sequence_length: f32,
    // Frames since the last reset; 0 on a reset.
    frame_index: f32,
    // FsrRcasCon's con.x: exp2(-stops).
    rcas_sharpness: f32,
    // The power the frame's colour is stored in (2.2: vanilla's gamma).
    gamma: f32,
    // 1: the history is unusable (`frame_index` is 0 too).
    reset: u32,
    // 1: `reactive` holds this frame's auto-generated reactive mask.
    has_reactive: u32,
};

@group(0) @binding(0) var<uniform> params: Params;
@group(0) @binding(1) var linear_clamp: sampler;
// The world's colour at render size, in the frame's encoding.
@group(0) @binding(2) var input_color: texture_2d<f32>;
// A depth view bound as unfilterable float: naga's GLSL backend cannot
// `textureLoad` a depth texture, and the texel is the same value.
@group(0) @binding(3) var input_depth: texture_2d<f32>;
// frame_gen::motion's texture: xy an entity's motion vector (UV) where z is 1.
@group(0) @binding(4) var object_motion: texture_2d<f32>;
// The world's colour before translucent terrain, particles, clouds and weather.
@group(0) @binding(5) var opaque_color: texture_2d<f32>;
@group(0) @binding(6) var reactive_out: texture_storage_2d<rgba8unorm, write>;
@group(0) @binding(7) var reactive: texture_2d<f32>;
@group(0) @binding(8) var dilated_depth_out: texture_storage_2d<r32float, write>;
@group(0) @binding(9) var dilated_mv_out: texture_storage_2d<rgba16float, write>;
@group(0) @binding(10) var<storage, read_write> rec_prev_depth: array<atomic<u32>>;
@group(0) @binding(11) var farthest_depth_out: texture_storage_2d<r32float, write>;
@group(0) @binding(12) var luma_out: texture_storage_2d<rgba16float, write>;
@group(0) @binding(13) var dilated_depth: texture_2d<f32>;
@group(0) @binding(14) var dilated_mv: texture_2d<f32>;
@group(0) @binding(15) var farthest_depth: texture_2d<f32>;
@group(0) @binding(16) var farthest_mip1_out: texture_storage_2d<rgba16float, write>;
@group(0) @binding(17) var luma: texture_2d<f32>;
@group(0) @binding(18) var previous_luma: texture_2d<f32>;
@group(0) @binding(19) var spd_out: texture_storage_2d<rgba16float, write>;
@group(0) @binding(20) var spd_in: texture_2d<f32>;
@group(0) @binding(21) var spd: texture_2d<f32>;
@group(0) @binding(22) var shading_change_out: texture_storage_2d<rgba16float, write>;
@group(0) @binding(23) var shading_change: texture_2d<f32>;
@group(0) @binding(24) var previous_accumulation: texture_2d<f32>;
@group(0) @binding(25) var accumulation_out: texture_storage_2d<rgba8unorm, write>;
@group(0) @binding(26) var reactive_masks_out: texture_storage_2d<rgba8unorm, write>;
@group(0) @binding(27) var reactive_masks: texture_2d<f32>;
@group(0) @binding(28) var<storage, read_write> new_locks: array<f32>;
@group(0) @binding(29) var previous_luma_history: texture_2d<f32>;
@group(0) @binding(30) var luma_history_out: texture_storage_2d<rgba16float, write>;
@group(0) @binding(31) var luma_instability_out: texture_storage_2d<rgba16float, write>;
@group(0) @binding(32) var luma_instability: texture_2d<f32>;
@group(0) @binding(33) var farthest_mip1: texture_2d<f32>;
@group(0) @binding(34) var history: texture_2d<f32>;
@group(0) @binding(35) var upscaled_out: texture_storage_2d<rgba16float, write>;
// The upscaled history `fs_output` sharpens and encodes onto the frame.
@group(0) @binding(37) var rcas_input: texture_2d<f32>;
// The world's colour decoded to linear light once, at render size (`prepare_inputs_pass`),
// its alpha kept: what the accumulation's 9 taps and the output's alpha read.
@group(0) @binding(38) var linear_color_out: texture_storage_2d<rgba16float, write>;
@group(0) @binding(39) var linear_color: texture_2d<f32>;

// ffx_fsr3upscaler_common.h
const FP16_MIN: f32 = 6.10e-05;
const FP16_MAX: f32 = 65504.0;
const EPSILON: f32 = FP16_MIN;
const TONEMAP_EPSILON: f32 = FP16_MIN;
const FP32_MAX: f32 = 3.402823466e+38;
const FP32_MIN: f32 = 1.175494351e-38;
const RECONSTRUCTED_DEPTH_BILINEAR_WEIGHT_THRESHOLD: f32 = FP16_MIN * 10.0;
const UPSAMPLE_LANCZOS_WEIGHT_SCALE: f32 = 1.0 / 16.0;
const AVERAGE_LANCZOS_WEIGHT_PER_FRAME: f32 = 0.74 * UPSAMPLE_LANCZOS_WEIGHT_SCALE;
const SHADING_CHANGE_SET_SIZE: i32 = 5;
const SHADING_CHANGE_MIP_START: i32 = 0;
const SHADING_CHANGE_SAMPLE_POW: f32 = 1.0;
const SHADING_CHANGE_MIP_LEVELS: i32 = 3;
const LOCK_THRESHOLD: f32 = 1.0;
const LOCK_MAX: f32 = 2.0;
// Dilated reactive mask channels.
const REACTIVE: i32 = 0;
const DISOCCLUSION: i32 = 1;
const SHADING_CHANGE: i32 = 2;
const ACCUMULATION: i32 = 3;
// FfxFsr3UpscalerContextDescription defaults (fsr3upscalerCreate).
const ACCUMULATION_ADDED_PER_FRAME: f32 = 1.0 / 3.0;
const MIN_DISOCCLUSION_ACCUMULATION: f32 = -1.0 / 3.0;
const VELOCITY_FACTOR: f32 = 1.0;
const REACTIVENESS_SCALE: f32 = 1.0;
const SHADING_CHANGE_SCALE: f32 = 1.0;
// The exposure Horizon passes: 1, paper white (docs/hdr-passes.md rule 4).
const EXPOSURE: f32 = 1.0;
const DELTA_PRE_EXPOSURE: f32 = 1.0;
const VIEW_SPACE_TO_METERS: f32 = 1.0;

// Half float's largest finite value, and nothing that isn't a finite, non-negative number
// (docs/hdr-passes.md rule 5).
fn sanitize(c: vec3<f32>) -> vec3<f32> {
    let bits = bitcast<vec3<u32>>(c);
    let finite = (bits & vec3(0x7f800000u)) != vec3(0x7f800000u);
    return clamp(select(vec3(0.0), c, finite), vec3(0.0), vec3(FP16_MAX));
}

// The frame's colour to linear light and back (docs/hdr-passes.md rule 4).
fn decode(c: vec3<f32>) -> vec3<f32> {
    let v = max(c, vec3(0.0));
    return select(vec3(0.0), pow(v, vec3(params.gamma)), v > vec3(0.0));
}

fn encode(c: vec3<f32>) -> vec3<f32> {
    let v = sanitize(c);
    return select(vec3(0.0), pow(v, vec3(1.0 / params.gamma)), v > vec3(0.0));
}

fn saturate1(v: f32) -> f32 {
    return clamp(v, 0.0, 1.0);
}

fn render_size() -> vec2<i32> {
    return params.render_size;
}

fn upscale_size() -> vec2<i32> {
    return params.upscale_size;
}

fn shading_change_render_size() -> vec2<i32> {
    return vec2<i32>(vec2<f32>(params.render_size) * 0.5);
}

fn reconstructed_depth_mv_px_threshold(nearest_depth_in_meters: f32) -> f32 {
    return mix(0.25, 0.75, saturate1(nearest_depth_in_meters / 100.0));
}

fn get_4k_velocity(mv: vec2<f32>) -> f32 {
    return length(mv * vec2(3840.0, 2160.0));
}

fn min_divided_by_max(v0: f32, v1: f32, on_zero: f32) -> f32 {
    let m = max(v0, v1);
    return select(on_zero, min(v0, v1) / m, m != 0.0);
}

fn ycocg_to_rgb(c: vec3<f32>) -> vec3<f32> {
    return vec3(c.x + c.y - c.z, c.x + c.z, c.x - c.y - c.z);
}

fn rgb_to_ycocg(c: vec3<f32>) -> vec3<f32> {
    return vec3(
        0.25 * c.r + 0.5 * c.g + 0.25 * c.b,
        0.5 * c.r - 0.5 * c.b,
        -0.25 * c.r + 0.5 * c.g - 0.25 * c.b,
    );
}

fn rgb_to_luma(c: vec3<f32>) -> f32 {
    return dot(c, vec3(0.2126, 0.7152, 0.0722));
}

fn tonemap(c: vec3<f32>) -> vec3<f32> {
    return c / (max(max(0.0, c.r), max(c.g, c.b)) + 1.0);
}

fn inverse_tonemap(c: vec3<f32>) -> vec3<f32> {
    return c / max(TONEMAP_EPSILON, 1.0 - max(c.r, max(c.g, c.b)));
}

fn is_uv_inside(uv: vec2<f32>) -> bool {
    return uv.x >= 0.0 && uv.x <= 1.0 && uv.y >= 0.0 && uv.y <= 1.0;
}

fn clamp_load(p: vec2<i32>, offset: vec2<i32>, size: vec2<i32>) -> vec2<i32> {
    return clamp(p + offset, vec2(0), size - 1);
}

fn clamp_uv(uv: vec2<f32>, texture_size: vec2<i32>, resource_size: vec2<i32>) -> vec2<f32> {
    let location = uv * vec2<f32>(texture_size);
    let clamped = max(vec2(0.5), min(location, vec2<f32>(texture_size) - 0.5));
    return clamped / vec2<f32>(resource_size);
}

fn is_on_screen(p: vec2<i32>, size: vec2<i32>) -> bool {
    return all(p >= vec2(0)) && all(p < size);
}

fn compute_hr_pos_from_lr_pos(p: vec2<i32>) -> vec2<i32> {
    let jittered = vec2<f32>(p) + 0.5 - params.jitter;
    let in_hr = jittered / vec2<f32>(render_size()) * vec2<f32>(upscale_size());
    return vec2<i32>(floor(in_hr));
}

fn get_view_space_depth(device_depth: f32) -> f32 {
    return params.device_to_view.y / (device_depth - params.device_to_view.x);
}

fn get_view_space_depth_in_meters(device_depth: f32) -> f32 {
    return get_view_space_depth(device_depth) * VIEW_SPACE_TO_METERS;
}

struct Bilinear {
    base: vec2<i32>,
    weights: vec4<f32>,
};

fn bilinear_offset(i: i32) -> vec2<i32> {
    return vec2(i & 1, i >> 1);
}

fn get_bilinear_sampling_data(uv: vec2<f32>, size: vec2<i32>) -> Bilinear {
    let px = uv * vec2<f32>(size) - 0.5;
    let frac = fract(px);
    return Bilinear(
        vec2<i32>(floor(px)),
        vec4(
            (1.0 - frac.x) * (1.0 - frac.y),
            frac.x * (1.0 - frac.y),
            (1.0 - frac.x) * frac.y,
            frac.x * frac.y,
        ),
    );
}

fn render_index(p: vec2<i32>) -> u32 {
    return u32(p.y) * u32(params.render_size.x) + u32(p.x);
}

fn upscale_index(p: vec2<i32>) -> u32 {
    return u32(p.y) * u32(params.upscale_size.x) + u32(p.x);
}

// What AMD's loads return out of bounds: 0.
fn load_input_depth(p: vec2<i32>) -> f32 {
    if !is_on_screen(p, render_size()) {
        return 0.0;
    }
    return textureLoad(input_depth, p, 0).r;
}

fn load_input_color(p: vec2<i32>) -> vec3<f32> {
    return decode(textureLoad(input_color, p, 0).rgb);
}

fn load_dilated_depth(p: vec2<i32>) -> f32 {
    if !is_on_screen(p, render_size()) {
        return 0.0;
    }
    return textureLoad(dilated_depth, p, 0).r;
}

fn load_dilated_motion_vector(p: vec2<i32>) -> vec2<f32> {
    if !is_on_screen(p, render_size()) {
        return vec2(0.0);
    }
    return textureLoad(dilated_mv, p, 0).xy;
}

fn load_current_luma(p: vec2<i32>) -> f32 {
    return textureLoad(luma, p, 0).r;
}

fn load_previous_luma(p: vec2<i32>) -> f32 {
    return textureLoad(previous_luma, p, 0).r;
}

fn load_reactive_mask(p: vec2<i32>) -> f32 {
    if params.has_reactive == 0u {
        return 0.0;
    }
    return textureLoad(reactive, p, 0).r * REACTIVENESS_SCALE;
}

fn sample_dilated_reactive_masks(uv: vec2<f32>) -> vec4<f32> {
    return textureSampleLevel(reactive_masks, linear_clamp, uv, 0.0);
}

fn sample_farthest_depth_mip1(uv: vec2<f32>) -> f32 {
    return textureSampleLevel(farthest_mip1, linear_clamp, uv, 0.0).r;
}

fn farthest_depth_mip1_size() -> vec2<i32> {
    return vec2<i32>(textureDimensions(farthest_mip1));
}

// ffx_fsr3upscaler_autogen_reactive_pass.glsl, with the flags AMD's samples generate it
// with: APPLY_TONEMAP | APPLY_THRESHOLD | USE_COMPONENTS_MAX, scale 1, threshold 0.2,
// binary value 0.9. What differs between the world before translucent things and after
// them is reactive: water, glass, particles, clouds and weather.
@compute @workgroup_size(8, 8)
fn autogen_reactive_pass(@builtin(global_invocation_id) gid: vec3<u32>) {
    let p = vec2<i32>(gid.xy);
    if !is_on_screen(p, render_size()) {
        return;
    }
    let pre_alpha = tonemap(decode(textureLoad(opaque_color, p, 0).rgb));
    let post_alpha = tonemap(load_input_color(p));
    let delta = abs(post_alpha - pre_alpha);
    var value = max(delta.x, max(delta.y, delta.z));
    value = select(0.9, 0.0, value < 0.2);
    textureStore(reactive_out, p, vec4(value, 0.0, 0.0, 0.0));
}

// ffx_fsr3upscaler_prepare_inputs.h

fn camera_motion_vector(p: vec2<i32>, depth: f32) -> vec2<f32> {
    let size = vec2<f32>(render_size());
    let uv = (vec2<f32>(p) + 0.5) / size - params.jitter / size;
    let ndc = vec2(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0);
    let previous = params.reproject * vec4(ndc, depth, 1.0);
    let previous_uv = vec2(0.5, -0.5) * previous.xy / previous.w + 0.5;
    return previous_uv - uv;
}

// DilateMotionVector with render-size vectors: the camera's at the nearest depth of the
// 3x3, or the entity's own drawn there.
fn load_input_motion_vector(p: vec2<i32>) -> vec2<f32> {
    let object = textureLoad(object_motion, p, 0);
    if object.z > 0.5 {
        return object.xy;
    }
    return camera_motion_vector(p, load_input_depth(p));
}

fn reconstruct_prev_depth(p: vec2<i32>, depth: f32, motion_vector: vec2<f32>) {
    let nearest_depth_in_meters = min(get_view_space_depth_in_meters(depth), FP16_MAX);
    let threshold = reconstructed_depth_mv_px_threshold(nearest_depth_in_meters);
    // Discard small mvs
    let mv = motion_vector * f32(get_4k_velocity(motion_vector) > threshold);
    let uv = (vec2<f32>(p) + 0.5) / vec2<f32>(render_size());
    let b = get_bilinear_sampling_data(uv + mv, render_size());
    for (var i = 0; i < 4; i++) {
        if b.weights[i] > RECONSTRUCTED_DEPTH_BILINEAR_WEIGHT_THRESHOLD {
            let store = b.base + bilinear_offset(i);
            if is_on_screen(store, render_size()) {
                atomicMax(&rec_prev_depth[render_index(store)], bitcast<u32>(depth));
            }
        }
    }
}

@compute @workgroup_size(8, 8)
fn prepare_inputs_pass(@builtin(global_invocation_id) gid: vec3<u32>) {
    let p = vec2<i32>(gid.xy);
    if !is_on_screen(p, render_size()) {
        return;
    }
    // FindDepthExtents
    let offsets = array(
        vec2(0, 0), vec2(1, 0), vec2(0, 1), vec2(0, -1), vec2(-1, 0),
        vec2(-1, 1), vec2(1, 1), vec2(-1, -1), vec2(1, -1),
    );
    var depth: array<f32, 9>;
    for (var i = 0; i < 9; i++) {
        depth[i] = load_input_depth(p + offsets[i]);
    }
    var nearest_coord = p;
    var nearest = depth[0];
    var farthest = depth[0];
    for (var i = 1; i < 9; i++) {
        let q = p + offsets[i];
        if is_on_screen(q, render_size()) {
            let d = depth[i];
            // Inverted depth: the nearest is the largest.
            if d > nearest {
                farthest = min(farthest, d);
                nearest_coord = q;
                nearest = d;
            }
        }
    }
    let mv = load_input_motion_vector(nearest_coord);
    reconstruct_prev_depth(p, nearest, mv);
    textureStore(dilated_mv_out, p, vec4(mv, 0.0, 0.0));
    textureStore(dilated_depth_out, p, vec4(nearest, 0.0, 0.0, 0.0));
    let farthest_in_meters = min(get_view_space_depth_in_meters(farthest), FP16_MAX);
    textureStore(farthest_depth_out, p, vec4(farthest_in_meters, 0.0, 0.0, 0.0));
    // The colour decoded once for the accumulation, within half float (rule 5).
    let raw = textureLoad(input_color, p, 0);
    let linear = decode(raw.rgb);
    textureStore(linear_color_out, p, vec4(min(linear, vec3(FP16_MAX)), raw.a));
    // GetCurrentFrameLuma: linear light (`decode`).
    let current_luma = rgb_to_luma(max(vec3(0.0), linear));
    textureStore(luma_out, p, vec4(current_luma, 0.0, 0.0, 0.0));
}

// ffx_fsr3upscaler_luma_pyramid.h: SPD's first level of the farthest depth, the one the
// later passes read (`FarthestDepthMip1`). Its log luma and scene luma feed the auto
// exposure, which Horizon doesn't use: the exposure is 1.
@compute @workgroup_size(8, 8)
fn luma_pyramid_pass(@builtin(global_invocation_id) gid: vec3<u32>) {
    let p = vec2<i32>(gid.xy);
    let size = vec2<i32>(textureDimensions(farthest_mip1_out));
    if !is_on_screen(p, size) {
        return;
    }
    var sum = 0.0;
    for (var i = 0; i < 4; i++) {
        let q = clamp_load(p * 2 + bilinear_offset(i), vec2(0), render_size());
        sum += textureLoad(farthest_depth, q, 0).r;
    }
    textureStore(farthest_mip1_out, p, vec4(sum * 0.25, 0.0, 0.0, 0.0));
}

// ffx_fsr3upscaler_shading_change_pyramid.h

struct SampleSet {
    s: array<f32, 5>,
};

fn sort_set(values: ptr<function, SampleSet>) {
    let pairs = array(
        vec2(0, 3), vec2(1, 4), vec2(0, 2), vec2(1, 3), vec2(0, 1),
        vec2(2, 4), vec2(1, 2), vec2(3, 4), vec2(2, 3),
    );
    for (var k = 0; k < 9; k++) {
        let i = pairs[k].x;
        let j = pairs[k].y;
        let lo = min((*values).s[i], (*values).s[j]);
        (*values).s[j] = max((*values).s[i], (*values).s[j]);
        (*values).s[i] = lo;
    }
}

fn compute_minimum_difference(set0_in: SampleSet, set1_in: SampleSet) -> f32 {
    var set0 = set0_in;
    var set1 = set1_in;
    var min_diff = FP16_MAX - 1.0;
    var a = 0;
    var b = 0;
    sort_set(&set0);
    sort_set(&set1);
    let largest = min(set0.s[SHADING_CHANGE_SET_SIZE - 1], set1.s[SHADING_CHANGE_SET_SIZE - 1]);
    if largest > FP32_MIN {
        for (var i = 0; i < SHADING_CHANGE_SET_SIZE && min_diff < FP16_MAX; i++) {
            var diff = set0.s[a] - set1.s[b];
            if abs(diff) > FP16_MIN {
                diff = sign(diff) * (1.0 - min_divided_by_max(set0.s[a], set1.s[b], 0.0));
                min_diff = select(min_diff, diff, abs(diff) < abs(min_diff));
                a += i32(set0.s[a] < set1.s[b]);
                // AMD's index may run one past the set; its hardware reads the last.
                a = min(a, SHADING_CHANGE_SET_SIZE - 1);
                b += i32(set0.s[a] >= set1.s[b]);
                b = min(b, SHADING_CHANGE_SET_SIZE - 1);
            } else {
                min_diff = FP16_MAX;
            }
        }
    }
    return min_diff * f32(min_diff < FP16_MAX - 1.0);
}

fn shading_sample_offset(i: i32) -> vec2<i32> {
    let offsets = array(vec2(0, 0), vec2(-1, 0), vec2(1, 0), vec2(0, -1), vec2(0, 1));
    return offsets[i];
}

fn compute_diff(uv: vec2<f32>, motion_vector: vec2<f32>) -> f32 {
    let size = vec2<f32>(render_size());
    // GetCurrentLumaBilinearSamples
    let base = vec2<i32>(floor((uv + params.jitter / size) * size));
    var current: SampleSet;
    for (var i = 0; i < SHADING_CHANGE_SET_SIZE; i++) {
        let q = clamp_load(base, shading_sample_offset(i), render_size());
        current.s[i] = max(pow(load_current_luma(q) * EXPOSURE, SHADING_CHANGE_SAMPLE_POW), EPSILON);
    }
    // GetPreviousLumaBilinearSamples
    let reprojected = uv + params.previous_jitter / size + motion_vector;
    if !is_uv_inside(reprojected) {
        return 0.0;
    }
    let previous_base = vec2<i32>(floor(reprojected * size));
    var previous: SampleSet;
    for (var i = 0; i < SHADING_CHANGE_SET_SIZE; i++) {
        let q = clamp_load(previous_base, shading_sample_offset(i), render_size());
        let v = load_previous_luma(q) * DELTA_PRE_EXPOSURE * EXPOSURE;
        previous.s[i] = max(pow(v, SHADING_CHANGE_SAMPLE_POW), EPSILON);
    }
    return compute_minimum_difference(current, previous);
}

// SpdLoadSourceImage: the signed luma difference and its sign.
fn shading_change_source(p: vec2<i32>) -> vec2<f32> {
    let q = clamp_load(p, vec2(0), render_size());
    let mv = load_dilated_motion_vector(q);
    let uv = (vec2<f32>(q) + 0.5) / vec2<f32>(render_size());
    let diff = compute_diff(uv, mv);
    return vec2(diff, select(0.0, sign(diff), diff != 0.0));
}

// SPD's first level: the mean of each 2x2 of the source.
@compute @workgroup_size(8, 8)
fn shading_change_pyramid_first_pass(@builtin(global_invocation_id) gid: vec3<u32>) {
    let p = vec2<i32>(gid.xy);
    if !is_on_screen(p, vec2<i32>(textureDimensions(spd_out))) {
        return;
    }
    var sum = vec2(0.0);
    for (var i = 0; i < 4; i++) {
        sum += shading_change_source(p * 2 + bilinear_offset(i));
    }
    textureStore(spd_out, p, vec4(sum * 0.25, 0.0, 0.0));
}

// SPD's further levels: the mean of each 2x2 of the level above.
@compute @workgroup_size(8, 8)
fn shading_change_pyramid_pass(@builtin(global_invocation_id) gid: vec3<u32>) {
    let p = vec2<i32>(gid.xy);
    if !is_on_screen(p, vec2<i32>(textureDimensions(spd_out))) {
        return;
    }
    let above = vec2<i32>(textureDimensions(spd_in));
    var sum = vec2(0.0);
    for (var i = 0; i < 4; i++) {
        sum += textureLoad(spd_in, clamp_load(p * 2 + bilinear_offset(i), vec2(0), above), 0).xy;
    }
    textureStore(spd_out, p, vec4(sum * 0.25, 0.0, 0.0));
}

// ffx_fsr3upscaler_shading_change.h
@compute @workgroup_size(8, 8)
fn shading_change_pass(@builtin(global_invocation_id) gid: vec3<u32>) {
    let p = vec2<i32>(gid.xy);
    let size = shading_change_render_size();
    if !is_on_screen(p, size) {
        return;
    }
    let uv = (vec2<f32>(p) + 0.5) / vec2<f32>(size);
    let uv_jittered = uv + params.jitter / vec2<f32>(render_size());
    let mip_uv = clamp_uv(uv_jittered, size, vec2<i32>(textureDimensions(spd, 0)));
    var samples: array<f32, 3>;
    for (var level = SHADING_CHANGE_MIP_START; level < SHADING_CHANGE_MIP_LEVELS; level++) {
        let s = textureSampleLevel(spd, linear_clamp, mip_uv, f32(level)).xy;
        samples[level] = abs(s.x * s.y);
    }
    // 1 + iShadingChangeMipStart / s_MipLevelsToUse, an integer division.
    let scale = 1.0 + f32(SHADING_CHANGE_MIP_START / SHADING_CHANGE_MIP_LEVELS);
    var change = 0.0;
    for (var level = SHADING_CHANGE_MIP_START; level < SHADING_CHANGE_MIP_LEVELS; level++) {
        if samples[level] > 0.0 {
            change = max(change, samples[level]) * scale;
        }
    }
    textureStore(shading_change_out, p, vec4(saturate1(change), 0.0, 0.0, 0.0));
}

// ffx_fsr3upscaler_prepare_reactivity.h

fn compute_disocclusions(uv: vec2<f32>, motion_vector: vec2<f32>, current_depth_view_space: f32) -> f32 {
    let nearest_depth_in_meters = min(current_depth_view_space * VIEW_SPACE_TO_METERS, FP16_MAX);
    let threshold = reconstructed_depth_mv_px_threshold(nearest_depth_in_meters);
    let mv = motion_vector * f32(get_4k_velocity(motion_vector) > threshold);
    let b = get_bilinear_sampling_data(uv + mv, render_size());
    var disocclusion = 0.0;
    var weight_sum = 0.0;
    var potential = true;
    for (var i = 0; i < 4 && potential; i++) {
        let q = clamp_load(b.base, bilinear_offset(i), render_size());
        if is_on_screen(q, render_size()) {
            let weight = b.weights[i];
            if weight > RECONSTRUCTED_DEPTH_BILINEAR_WEIGHT_THRESHOLD {
                let previous_depth = bitcast<f32>(atomicLoad(&rec_prev_depth[render_index(q)]));
                let previous_view = get_view_space_depth(previous_depth);
                let difference = current_depth_view_space - previous_view;
                potential = potential && difference > FP32_MIN;
                if potential {
                    let half_viewport_width = length(vec2<f32>(render_size()) * 0.5);
                    let depth_threshold = max(current_depth_view_space, previous_view);
                    let k_sep = 1.37e-05;
                    let required_separation = k_sep * half_viewport_width * depth_threshold;
                    disocclusion += saturate1(required_separation / difference) * weight;
                    weight_sum += weight;
                }
            }
        }
    }
    if potential && weight_sum > 0.0 {
        return saturate1(1.0 - disocclusion / weight_sum);
    }
    return 0.0;
}

fn compute_motion_divergence(uv: vec2<f32>, motion_vector: vec2<f32>, current_depth: f32) -> f32 {
    let reprojected_pos = vec2<i32>((uv + motion_vector) * vec2<f32>(render_size()));
    let reprojected_depth = load_dilated_depth(reprojected_pos);
    let reprojected_mv = load_dilated_motion_vector(reprojected_pos);
    let reprojected_velocity = get_4k_velocity(reprojected_mv);
    let velocity = get_4k_velocity(motion_vector);
    let nucleus_depth = get_view_space_depth_in_meters(reprojected_depth);
    let current_depth_m = get_view_space_depth_in_meters(current_depth);
    let distance_factor = min_divided_by_max(nucleus_depth, current_depth_m, 0.0);
    let velocity_factor = saturate1(velocity / 10.0);
    // 0 / 0 is 0 on AMD's hardware (saturate of NaN).
    let ratio = select(0.0, saturate1(reprojected_velocity / velocity), velocity > 0.0);
    return (1.0 - ratio) * distance_factor * velocity_factor;
}

fn dilate_reactive_masks(p: vec2<i32>) -> f32 {
    var dilated = 0.0;
    for (var y = -1; y <= 1; y++) {
        for (var x = -1; x <= 1; x++) {
            dilated = max(dilated, load_reactive_mask(clamp_load(p, vec2(x, y), render_size())));
        }
    }
    return dilated;
}

fn compute_thin_feature_confidence(p: vec2<i32>) -> f32 {
    //  1 2 3
    //  4 0 5
    //  6 7 8
    let offsets = array(
        vec2(0, 0), vec2(-1, -1), vec2(0, -1), vec2(1, -1), vec2(-1, 0),
        vec2(1, 0), vec2(-1, 1), vec2(0, 1), vec2(1, 1),
    );
    var samples: array<f32, 9>;
    var luma_min = FP32_MAX;
    var luma_max = FP32_MIN;
    for (var i = 0; i < 9; i++) {
        samples[i] = load_current_luma(clamp_load(p, offsets[i], render_size())) * EXPOSURE;
        luma_min = min(luma_min, samples[i]);
        luma_max = max(luma_max, samples[i]);
    }
    // A flat neighbourhood is no ridge (AMD's 0 / 0 compares false the same way).
    if luma_max - luma_min <= 0.0 {
        return 0.0;
    }
    let threshold = 0.9;
    var dissimilar_min = FP32_MAX;
    var dissimilar_max = 0.0;
    var pattern = 1u;
    for (var i = 1; i < 9; i++) {
        let difference = abs(samples[i] - samples[0]) / (luma_max - luma_min);
        if difference < threshold {
            pattern |= 1u << u32(i);
        } else {
            dissimilar_min = min(dissimilar_min, samples[i]);
            dissimilar_max = max(dissimilar_max, samples[i]);
        }
    }
    let is_ridge = samples[0] > dissimilar_max || samples[0] < dissimilar_min;
    if !is_ridge {
        return 0.0;
    }
    let rejection = array(
        (1u << 1u) | (1u << 2u) | (1u << 4u) | 1u,
        (1u << 2u) | (1u << 3u) | (1u << 5u) | 1u,
        (1u << 4u) | (1u << 6u) | (1u << 7u) | 1u,
        (1u << 5u) | (1u << 7u) | (1u << 8u) | 1u,
    );
    for (var i = 0; i < 4; i++) {
        if (pattern & rejection[i]) == rejection[i] {
            return 0.0;
        }
    }
    return 1.0 - luma_min / luma_max;
}

fn update_accumulation(p: vec2<i32>, uv: vec2<f32>, motion_vector: vec2<f32>, disocclusion: f32, change: f32) -> f32 {
    let reprojected = uv + motion_vector;
    var accumulation = 0.0;
    // A reset clears the previous accumulation (AMD's "Clear Resource" job).
    if is_uv_inside(reprojected) && params.reset == 0u {
        let hw = clamp_uv(reprojected, render_size(), render_size());
        accumulation = saturate1(textureSampleLevel(previous_accumulation, linear_clamp, hw, 0.0).r);
    }
    accumulation = mix(accumulation, 0.0, change);
    accumulation = mix(accumulation, min(MIN_DISOCCLUSION_ACCUMULATION, accumulation), disocclusion);
    accumulation *= f32(round(accumulation * 100.0) > 1.0);
    let to_store = saturate1(accumulation + ACCUMULATION_ADDED_PER_FRAME);
    textureStore(accumulation_out, p, vec4(to_store, 0.0, 0.0, 0.0));
    return accumulation;
}

fn compute_shading_change(uv: vec2<f32>) -> f32 {
    // Jitter re-applied here, reverted when the accumulation samples it.
    let size = shading_change_render_size();
    let sc_uv = clamp_uv(uv - params.jitter / vec2<f32>(render_size()), size, size);
    return saturate1(textureSampleLevel(shading_change, linear_clamp, sc_uv, 0.0).r * SHADING_CHANGE_SCALE);
}

@compute @workgroup_size(8, 8)
fn prepare_reactivity_pass(@builtin(global_invocation_id) gid: vec3<u32>) {
    let p = vec2<i32>(gid.xy);
    if !is_on_screen(p, render_size()) {
        return;
    }
    let uv = (vec2<f32>(p) + 0.5) / vec2<f32>(render_size());
    let mv = load_dilated_motion_vector(p);
    let depth = load_dilated_depth(p);
    let disocclusion = compute_disocclusions(uv, mv, get_view_space_depth(depth));
    let change = max(dilate_reactive_masks(p), compute_shading_change(uv));
    let divergence = compute_motion_divergence(uv, mv, depth);
    // No transparency and composition mask: AMD's default, 0.
    let reactiveness = max(divergence, 0.0);
    let accumulation = update_accumulation(p, uv, mv, disocclusion, change);
    textureStore(reactive_masks_out, p, vec4(reactiveness, disocclusion, change, accumulation));
    let lock_strength = compute_thin_feature_confidence(p);
    if lock_strength > 1.0 / 100.0 {
        let hr = compute_hr_pos_from_lr_pos(p);
        if is_on_screen(hr, upscale_size()) {
            new_locks[upscale_index(hr)] = lock_strength;
        }
    }
}

// ffx_fsr3upscaler_luma_instability.h
@compute @workgroup_size(8, 8)
fn luma_instability_pass(@builtin(global_invocation_id) gid: vec3<u32>) {
    let p = vec2<i32>(gid.xy);
    if !is_on_screen(p, render_size()) {
        return;
    }
    let size = vec2<f32>(render_size());
    var luma_history = vec4(0.0);
    var instability = 0.0;
    let mv = load_dilated_motion_vector(p);
    let uv = (vec2<f32>(p) + 0.5) / size;
    let uv_current = uv + params.jitter / size;
    let uv_previous = uv + params.previous_jitter / size;
    let reprojected = uv_previous + mv;
    if is_uv_inside(reprojected) {
        let masks = sample_dilated_reactive_masks(clamp_uv(uv_current, render_size(), render_size()));
        let reactive_mask = saturate1(masks[REACTIVE]);
        let disocclusion = saturate1(masks[DISOCCLUSION]);
        let change = saturate1(masks[SHADING_CHANGE]);
        let accumulation = saturate1(masks[ACCUMULATION]);
        if accumulation > 0.9 {
            let hw = clamp_uv(uv_current, render_size(), render_size());
            let current = textureSampleLevel(luma, linear_clamp, hw, 0.0).r * EXPOSURE;
            let reprojected_hw = clamp_uv(reprojected, render_size(), render_size());
            luma_history = textureSampleLevel(previous_luma_history, linear_clamp, reprojected_hw, 0.0)
                * DELTA_PRE_EXPOSURE * EXPOSURE;
            // ComputeLumaInstabilityFactor
            let diffs0 = current - luma_history[0];
            let similarity0 = min_divided_by_max(current, luma_history[0], 1.0);
            var max_similarity = similarity0;
            var factor = 0.0;
            if similarity0 < 1.0 {
                for (var i = 1; i <= 3; i++) {
                    let diffs1 = current - luma_history[i];
                    let similarity1 = min_divided_by_max(current, luma_history[i], 0.0);
                    if sign(diffs0) == sign(diffs1) {
                        max_similarity = max(max_similarity, similarity1);
                    }
                }
                factor = f32(max_similarity > similarity0);
            }
            luma_history = vec4(current, luma_history.x, luma_history.y, luma_history.z) / EXPOSURE;
            instability = factor * f32(luma_history.w != 0.0);
            let velocity_weight = 1.0 - saturate1(get_4k_velocity(mv) / 20.0);
            instability *= velocity_weight * (1.0 - disocclusion) * (1.0 - reactive_mask) * (1.0 - change);
        }
    }
    textureStore(luma_history_out, p, luma_history);
    textureStore(luma_instability_out, p, vec4(instability, 0.0, 0.0, 0.0));
}

// ffx_fsr3upscaler_sample.h

// FSR1's approximation of Lanczos 2; x2 is x * x.
fn lanczos2_approx_sq(x2_in: f32) -> f32 {
    let x2 = min(x2_in, 4.0);
    let a = (2.0 / 5.0) * x2 - 1.0;
    let b = (1.0 / 4.0) * x2 - 1.0;
    return ((25.0 / 16.0) * a * a - (25.0 / 16.0 - 1.0)) * (b * b);
}

// The four taps' Lanczos 2 weights at fraction `t` (FSR1's approximation, AMD's
// `FFX_FSR3UPSCALER_OPTION_REPROJECT_USE_LANCZOS_TYPE` 2), normalised: every row and the
// column share them.
fn lanczos2_weights(t: f32) -> vec4<f32> {
    let x = vec4(-1.0 - t, -t, 1.0 - t, 2.0 - t);
    let x2 = min(x * x, vec4(4.0));
    let a = (2.0 / 5.0) * x2 - 1.0;
    let b = (1.0 / 4.0) * x2 - 1.0;
    let w = ((25.0 / 16.0) * a * a - (25.0 / 16.0 - 1.0)) * (b * b);
    return w / (w.x + w.y + w.z + w.w);
}

// ClampCoord, kept inside the texture where it is under 3 texels wide.
fn clamp_coord(p: vec2<i32>, offset: vec2<i32>, size: vec2<i32>) -> vec2<i32> {
    let q = max(vec2(1), min(p + offset, size - 2));
    return clamp(q, vec2(0), size - 1);
}

fn load_history(p: vec2<i32>, offset: vec2<i32>, size: vec2<i32>) -> vec4<f32> {
    return textureLoad(history, clamp_coord(p, offset, size), 0);
}

// DeclareCustomTextureSample(HistorySample, Lanczos2Approx, FetchHistorySamples): Lanczos 2
// over 4x4 texels, a row at a time, deringed by the 2x2 around the sample (the rows' centre
// taps, not loaded again).
fn history_sample(uv: vec2<f32>, size: vec2<i32>) -> vec4<f32> {
    var px = uv * vec2<f32>(size) - 0.5;
    let frac = fract(px);
    px = clamp(px, vec2(0.0), vec2<f32>(size - 1));
    let p = vec2<i32>(floor(px));
    let wx = lanczos2_weights(frac.x);
    let wy = lanczos2_weights(frac.y);
    var color = vec4(0.0);
    var lo = vec4(FP32_MAX);
    var hi = vec4(-FP32_MAX);
    for (var y = 0; y < 4; y++) {
        let c0 = load_history(p, vec2(-1, y - 1), size);
        let c1 = load_history(p, vec2(0, y - 1), size);
        let c2 = load_history(p, vec2(1, y - 1), size);
        let c3 = load_history(p, vec2(2, y - 1), size);
        color += wy[y] * (wx.x * c0 + wx.y * c1 + wx.z * c2 + wx.w * c3);
        if y == 1 || y == 2 {
            lo = min(lo, min(c1, c2));
            hi = max(hi, max(c1, c2));
        }
    }
    return clamp(color, lo, hi);
}

// ffx_fsr3upscaler_common.h's accumulation pass state.
struct RectificationBox {
    center: vec3<f32>,
    spread: vec3<f32>,
    aabb_min: vec3<f32>,
    aabb_max: vec3<f32>,
    center_weight: f32,
};

struct CommonParams {
    hr_pos: vec2<i32>,
    hr_uv: vec2<f32>,
    lr_uv_jittered: vec2<f32>,
    lr_uv_hw: vec2<f32>,
    motion_vector: vec2<f32>,
    reprojected_hr_uv: vec2<f32>,
    velocity_4k: f32,
    disocclusion: f32,
    reactive_mask: f32,
    shading_change: f32,
    accumulation: f32,
    luma_instability: f32,
    farthest_depth_in_meters: f32,
    is_existing_sample: bool,
    is_new_sample: bool,
};

struct PassData {
    rect: RectificationBox,
    upsampled_color: vec3<f32>,
    upsampled_weight: f32,
    history_color: vec3<f32>,
    history_weight: f32,
    lock: f32,
    lock_contribution: f32,
};

fn rectification_box_add_sample(initial: bool, b: ptr<function, RectificationBox>, sample: vec3<f32>, weight: f32) {
    let weighted = sample * weight;
    if initial {
        (*b).aabb_min = sample;
        (*b).aabb_max = sample;
        (*b).center = weighted;
        (*b).spread = sample * weighted;
        (*b).center_weight = weight;
    } else {
        (*b).aabb_min = min((*b).aabb_min, sample);
        (*b).aabb_max = max((*b).aabb_max, sample);
        (*b).center += weighted;
        (*b).spread += sample * weighted;
        (*b).center_weight += weight;
    }
}

fn rectification_box_compute_variance(b: ptr<function, RectificationBox>) {
    (*b).center_weight = select(1.0, (*b).center_weight, abs((*b).center_weight) > FP32_MIN);
    (*b).center /= (*b).center_weight;
    (*b).spread /= (*b).center_weight;
    (*b).spread = sqrt(abs((*b).spread - (*b).center * (*b).center));
}

// ffx_fsr3upscaler_upsample.h

// The colour `prepare_inputs_pass` decoded: linear light, never negative.
fn load_prepared_color(p: vec2<i32>) -> vec3<f32> {
    return rgb_to_ycocg(textureLoad(linear_color, p, 0).rgb * EXPOSURE);
}

fn compute_upsampled_color_and_weight(params_in: CommonParams, data: ptr<function, PassData>) {
    let dst = vec2<f32>(params_in.hr_pos) + 0.5;
    let src = dst * params.downscale_factor;
    let src_input = vec2<i32>(floor(src));
    let src_unjittered = vec2<f32>(src_input) + 0.5 - params.jitter;
    let base_offset = src_unjittered - src;
    let flip_row = src_unjittered.y > src.y;
    let flip_col = src_unjittered.x > src.x;
    let offset_tl = vec2(select(-1, -2, flip_col), select(-1, -2, flip_row));
    let is_initial = params_in.accumulation == 0.0;
    var samples: array<vec3<f32>, 9>;
    var index = 0;
    for (var row = 0; row < 3; row++) {
        for (var col = 0; col < 3; col++) {
            let col_row = vec2(select(col, 3 - col, flip_col), select(row, 3 - row, flip_row));
            let q = src_input + offset_tl + col_row;
            samples[index] = load_prepared_color(clamp_load(q, vec2(0), render_size()));
            index++;
        }
    }
    if is_initial {
        for (var i = 0; i < 9; i++) {
            samples[i] = rgb_to_ycocg(tonemap(ycocg_to_rgb(samples[i])));
        }
    }
    // ComputeMaxKernelWeight
    let kernel_bias_max = min(1.99, 1.0 + (1.0 / params.downscale_factor.x - 1.0));
    let kernel_bias_min = max(1.0, (1.0 + kernel_bias_max) * 0.3);
    let kernel_bias_weight = min(
        1.0 - params_in.disocclusion * 0.5,
        min(1.0 - params_in.shading_change, saturate1((*data).history_weight * 5.0)),
    );
    let kernel_bias = mix(kernel_bias_min, kernel_bias_max, kernel_bias_weight);
    // A local box: naga's SPIR-V output can't pass a pointer into `data` to a function.
    var rect: RectificationBox;
    index = 0;
    for (var row = 0; row < 3; row++) {
        for (var col = 0; col < 3; col++) {
            let col_row = vec2(select(col, 3 - col, flip_col), select(row, 3 - row, flip_row));
            let offset = vec2<f32>(offset_tl) + vec2<f32>(col_row);
            let sample_offset = base_offset + offset;
            let q = src_input + offset_tl + col_row;
            let on_screen = f32(is_on_screen(q, render_size()));
            if !is_initial {
                let biased = sample_offset * kernel_bias;
                let weight = on_screen * lanczos2_approx_sq(dot(biased, biased));
                (*data).upsampled_color += samples[index] * weight;
                (*data).upsampled_weight += weight;
            }
            let rectification_curve_bias = -2.3;
            let offset_sq = dot(sample_offset, sample_offset);
            let box_weight = exp(rectification_curve_bias * offset_sq) * on_screen;
            rectification_box_add_sample(row == 0 && col == 0, &rect, samples[index], box_weight);
            index++;
        }
    }
    rectification_box_compute_variance(&rect);
    (*data).rect = rect;
    (*data).upsampled_weight *= f32((*data).upsampled_weight > EPSILON);
    if (*data).upsampled_weight > EPSILON {
        // Normalize for deringing (colors are compared).
        (*data).upsampled_color /= (*data).upsampled_weight;
        (*data).upsampled_weight *= AVERAGE_LANCZOS_WEIGHT_PER_FRAME;
        (*data).upsampled_color = clamp((*data).upsampled_color, (*data).rect.aabb_min, (*data).rect.aabb_max);
    }
    if is_initial {
        (*data).upsampled_color = rgb_to_ycocg(inverse_tonemap(ycocg_to_rgb((*data).rect.center)));
        (*data).upsampled_weight = 1.0;
        (*data).history_weight = 0.0;
    }
}

// ffx_fsr3upscaler_accumulate.h

fn accumulate_colors(data: ptr<function, PassData>) {
    (*data).history_weight *= f32((*data).history_weight > FP16_MIN);
    (*data).history_weight = max(EPSILON, (*data).history_weight + (*data).upsampled_weight);
    // YCoCg -> RGB -> Tonemap -> YCoCg (an RGB tone curve keeps the saturation).
    (*data).upsampled_color = rgb_to_ycocg(tonemap(ycocg_to_rgb((*data).upsampled_color)));
    (*data).history_color = rgb_to_ycocg(tonemap(ycocg_to_rgb((*data).history_color)));
    let alpha = saturate1((*data).upsampled_weight / (*data).history_weight);
    (*data).history_color = mix((*data).history_color, (*data).upsampled_color, alpha);
    (*data).history_color = inverse_tonemap(ycocg_to_rgb((*data).history_color));
}

fn rectify_history(p: CommonParams, data: ptr<function, PassData>) {
    let velocity_factor = saturate1(p.velocity_4k / 20.0);
    let distance_factor = saturate1(0.75 - p.farthest_depth_in_meters / 20.0);
    let accumulation_factor = 1.0 - p.accumulation;
    let reactive_factor = pow(p.reactive_mask, 1.0 / 2.0);
    let shading_change_factor = p.shading_change;
    let box_scale_t = max(velocity_factor, max(distance_factor, max(accumulation_factor,
        max(reactive_factor, shading_change_factor))));
    let box_scale = mix(3.0, 1.0, box_scale_t);
    let scaled_box_vec = (*data).rect.spread * vec3(1.7, 1.0, 1.0) * box_scale;
    let clamped_scaled_box_vec = max(scaled_box_vec, vec3(1.193e-7));
    let transformed = ((*data).history_color - (*data).rect.center) / clamped_scaled_box_vec;
    if length(transformed) > 1.0 {
        let clamped = normalize(transformed);
        let final_clamped = clamped * scaled_box_vec + (*data).rect.center;
        // Scaled by the rectification and the accumulation, so that an invalid colour isn't kept.
        let contribution = max(p.luma_instability, (*data).lock_contribution) * p.accumulation
            * (1.0 - p.disocclusion);
        (*data).history_color = mix(final_clamped, (*data).history_color, saturate1(contribution));
    }
}

fn update_lock_status(p: CommonParams, data: ptr<function, PassData>) {
    (*data).lock *= f32(!p.is_new_sample);
    let lifetime_decrease_factor = max(saturate1(p.shading_change), max(p.reactive_mask, p.disocclusion));
    (*data).lock = max(0.0, (*data).lock - lifetime_decrease_factor * LOCK_MAX);
    // This frame's lock contribution.
    (*data).lock_contribution = saturate1(saturate1((*data).lock - LOCK_THRESHOLD) * (LOCK_MAX - LOCK_THRESHOLD));
    let new_lock_intensity = new_locks[upscale_index(p.hr_pos)]
        * (1.0 - max(p.shading_change * 0.0, p.reactive_mask));
    (*data).lock = max(0.0, min((*data).lock + new_lock_intensity, LOCK_MAX));
    // For the next frame.
    let lifetime_decrease = (0.1 / params.jitter_sequence_length) * (1.0 - lifetime_decrease_factor);
    (*data).lock = max(0.0, (*data).lock - lifetime_decrease);
    // A lock that leaves the screen dies rather than sticking to its border.
    let next_uv = p.hr_uv - p.motion_vector;
    (*data).lock *= f32(is_uv_inside(next_uv));
}

fn compute_base_accumulation_weight(p: CommonParams, data: ptr<function, PassData>) {
    var base = p.accumulation;
    base = min(base, mix(base, 0.15, saturate1(max(0.0, (p.velocity_4k * VELOCITY_FACTOR) / 0.5))));
    (*data).history_weight = base;
}


@compute @workgroup_size(8, 8)
fn accumulate_pass(@builtin(global_invocation_id) gid: vec3<u32>) {
    let hr = vec2<i32>(gid.xy);
    if !is_on_screen(hr, upscale_size()) {
        return;
    }
    // InitPassData
    var p: CommonParams;
    p.hr_pos = hr;
    let hr_uv = (vec2<f32>(hr) + 0.5) / vec2<f32>(upscale_size());
    p.hr_uv = hr_uv;
    p.lr_uv_jittered = hr_uv + params.jitter / vec2<f32>(render_size());
    p.lr_uv_hw = clamp_uv(p.lr_uv_jittered, render_size(), render_size());
    // GetMotionVector with render-size vectors.
    p.motion_vector = load_dilated_motion_vector(vec2<i32>(hr_uv * vec2<f32>(render_size())));
    p.velocity_4k = get_4k_velocity(p.motion_vector);
    p.reprojected_hr_uv = hr_uv + p.motion_vector;
    p.is_existing_sample = is_uv_inside(p.reprojected_hr_uv);
    p.luma_instability = textureSampleLevel(luma_instability, linear_clamp,
        clamp_uv(hr_uv, render_size(), render_size()), 0.0).r;
    let farthest_uv = clamp_uv(p.lr_uv_jittered, render_size() / 2, farthest_depth_mip1_size());
    p.farthest_depth_in_meters = sample_farthest_depth_mip1(farthest_uv);
    p.is_new_sample = !p.is_existing_sample || params.frame_index == 0.0;
    let masks = sample_dilated_reactive_masks(p.lr_uv_hw);
    p.reactive_mask = saturate1(masks[REACTIVE]);
    p.disocclusion = saturate1(masks[DISOCCLUSION]);
    p.shading_change = saturate1(masks[SHADING_CHANGE]);
    p.accumulation = saturate1(masks[ACCUMULATION]);
    p.accumulation *= f32(round(p.accumulation * 100.0) > 1.0);
    var data: PassData;
    data.upsampled_color = vec3(0.0);
    data.history_color = vec3(0.0);
    data.history_weight = 1.0;
    data.upsampled_weight = 0.0;
    data.lock = 0.0;
    data.lock_contribution = 0.0;

    if p.is_existing_sample && !p.is_new_sample {
        // ReprojectHistoryColor
        let reprojected = history_sample(p.reprojected_hr_uv, upscale_size());
        data.history_color = rgb_to_ycocg(reprojected.rgb * DELTA_PRE_EXPOSURE * EXPOSURE);
        data.lock = reprojected.w;
    }
    update_lock_status(p, &data);
    compute_base_accumulation_weight(p, &data);
    compute_upsampled_color_and_weight(p, &data);
    rectify_history(p, &data);
    accumulate_colors(&data);
    let color = sanitize(data.history_color / EXPOSURE);
    textureStore(upscaled_out, hr, vec4(color, max(0.0, data.lock)));
    new_locks[upscale_index(hr)] = 0.0;
}

// ffx_fsr3upscaler_rcas.h and ffx_fsr1.h's FsrRcasF (FSR_RCAS_DENOISE), a pixel a thread.
const RCAS_LIMIT: f32 = 0.25 - 1.0 / 16.0;

fn rcas_load(p: vec2<i32>) -> vec3<f32> {
    let q = clamp(p, vec2(0), upscale_size() - 1);
    return tonemap(textureLoad(rcas_input, q, 0).rgb * EXPOSURE);
}

// FsrRcasF on the pixel at `p` of the history, tone-mapped.
fn rcas(p: vec2<i32>) -> vec3<f32> {
    let b = rcas_load(p + vec2(0, -1));
    let d = rcas_load(p + vec2(-1, 0));
    let e = rcas_load(p);
    let f = rcas_load(p + vec2(1, 0));
    let h = rcas_load(p + vec2(0, 1));
    let b_l = b.b * 0.5 + (b.r * 0.5 + b.g);
    let d_l = d.b * 0.5 + (d.r * 0.5 + d.g);
    let e_l = e.b * 0.5 + (e.r * 0.5 + e.g);
    let f_l = f.b * 0.5 + (f.r * 0.5 + f.g);
    let h_l = h.b * 0.5 + (h.r * 0.5 + h.g);
    // Noise detection.
    let range = max(max(max(b_l, d_l), max(e_l, f_l)), h_l) - min(min(min(b_l, d_l), min(e_l, f_l)), h_l);
    var nz = 0.25 * b_l + 0.25 * d_l + 0.25 * f_l + 0.25 * h_l - e_l;
    nz = select(0.0, saturate1(abs(nz) / range), range > 0.0);
    nz = -0.5 * nz + 1.0;
    let mn4 = min(min(b, d), min(f, h));
    let mx4 = max(max(b, d), max(f, h));
    let peak = vec2(1.0, -1.0 * 4.0);
    // An all-black ring has no limit from below (AMD's 0 * inf).
    let hit_min = select(vec3(0.0), mn4 / (4.0 * mx4), mx4 > vec3(0.0));
    let hit_max = (peak.x - mx4) / (4.0 * mn4 + peak.y);
    let lobe_rgb = max(-hit_min, hit_max);
    var lobe = max(-RCAS_LIMIT, min(max(max(lobe_rgb.r, lobe_rgb.g), lobe_rgb.b), 0.0)) * params.rcas_sharpness;
    lobe *= nz;
    let rcp_l = 1.0 / (4.0 * lobe + 1.0);
    var c = (lobe * b + lobe * d + lobe * h + lobe * f + e) * rcp_l;
    // Within the ring and the pixel, below 1, before the tone curve is undone.
    c = clamp(c, vec3(0.0), max(max(mx4, e), vec3(0.0)));
    c = min(c, vec3(1.0 - TONEMAP_EPSILON));
    return inverse_tonemap(c) / EXPOSURE;
}

// The alpha of the rendered pixel nearest this output pixel's sample, as TAA keeps it (it
// holds HDR's light marks).
fn input_alpha(lr_uv_jittered: vec2<f32>) -> f32 {
    let q = clamp(vec2<i32>(floor(lr_uv_jittered * vec2<f32>(render_size()))), vec2(0), render_size() - 1);
    return textureLoad(linear_color, q, 0).a;
}

@vertex
fn vs_full(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
    let uv = vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u));
    return vec4(uv * vec2(2.0, -2.0) + vec2(-1.0, 1.0), 0.0, 1.0);
}

// The output, a fragment a pixel straight onto the frame's target in its format: the
// history sharpened by RCAS where the Upscaling Sharpness asks for it, encoded in the frame's
// gamma, with the input's alpha.
@fragment
fn fs_output(@builtin(position) position: vec4<f32>) -> @location(0) vec4<f32> {
    let p = vec2<i32>(position.xy);
    var color: vec3<f32>;
    if params.rcas_sharpness > 0.0 {
        color = rcas(p);
    } else {
        color = textureLoad(rcas_input, clamp(p, vec2(0), upscale_size() - 1), 0).rgb / EXPOSURE;
    }
    let lr_uv = (vec2<f32>(p) + 0.5) / vec2<f32>(upscale_size()) + params.jitter / vec2<f32>(render_size());
    return vec4(encode(color), input_alpha(lr_uv));
}
