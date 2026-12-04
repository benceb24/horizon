// Reserved for shared look tuning (WP5).

// WP2: sunlight and shadows.
// The light a surface in full sun gets on top of vanilla's, as a share of its unlit colour.
const HL_SUN_COLOR = vec3(0.42, 0.33, 0.22);
const HL_MOON_COLOR = vec3(0.10, 0.13, 0.20);
// What is left of vanilla's light in the light body's shadow, outdoors.
const HL_SHADOW_AMBIENT = 0.55;
// The moon's share of the sun's darkening.
const HL_MOON_SHARE = 0.6;
// The penumbra's radius near the camera, in blocks.
const HL_SHADOW_SOFTNESS = 0.06;
