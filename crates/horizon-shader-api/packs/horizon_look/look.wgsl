// Every tunable colour and strength of the pack (WP5). Colours are linear and go through the
// tone curve (exposure `hl_exposure`, 0.6 stops by default) before they reach the screen.

// Tone curve: share of the display's white that stays linear before the shoulder.
const HL_TONE_KNEE = 0.6;

// Sky: horizon and zenith by day and by night, and the tint of dawn and dusk.
const HL_DAY_HORIZON = vec3(0.40, 0.47, 0.58);
const HL_DAY_ZENITH = vec3(0.15, 0.28, 0.56);
const HL_NIGHT_HORIZON = vec3(0.015, 0.022, 0.036);
const HL_NIGHT_ZENITH = vec3(0.0018, 0.003, 0.006);
const HL_DUSK_HORIZON = vec3(0.34, 0.20, 0.15);
const HL_DUSK_ZENITH = vec3(0.16, 0.09, 0.10);
// Added low in the sky toward the sun at dawn and dusk.
const HL_DUSK_SUN = vec3(0.40, 0.26, 0.07);
// The glow around the light body.
const HL_DUSK_GLOW = vec3(0.72, 0.30, 0.08);
const HL_SUN_GLOW = vec3(0.16, 0.12, 0.07);
const HL_MOON_GLOW = vec3(0.018, 0.024, 0.046);

// Haze: density low down and high up, and where it starts, as a share of the render distance.
const HL_HAZE_LOW = 0.18;
const HL_HAZE_HIGH = 0.05;
const HL_HAZE_START = 0.25;

// WP2: sunlight and shadows.
// The light a surface in full sun gets on top of vanilla's, as a share of its unlit colour.
const HL_SUN_COLOR = vec3(0.70, 0.65, 0.56);
// The same for a low sun, at dawn and dusk.
const HL_LOW_SUN_COLOR = vec3(1.30, 0.62, 0.22);
const HL_MOON_COLOR = vec3(0.06, 0.08, 0.13);
// What is left of vanilla's light in the light body's shadow, outdoors.
const HL_SHADOW_AMBIENT = 0.78;
// The moon's share of the sun's darkening.
const HL_MOON_SHARE = 0.6;
// The penumbra's radius near the camera, in blocks.
const HL_SHADOW_SOFTNESS = 0.06;
// Leaves: the sunlight a leaf face turned away from the sun still gets, and the share of
// sunlight that reaches leaves in the shade of other leaves.
const HL_FOLIAGE_BACK = 0.7;
const HL_FOLIAGE_THROUGH = 0.5;
// Outdoor light at dawn and dusk, as a tint of vanilla's.
const HL_DUSK_LIGHT = vec3(1.30, 0.82, 0.52);
// Light from the glow of a sun just under the horizon on what faces it, as a share of the
// unlit colour.
const HL_AFTERGLOW = vec3(0.55, 0.26, 0.08);
// Outdoor light at night, as a tint of vanilla's.
const HL_NIGHT_LIGHT = vec3(0.62, 0.68, 0.85);
// Light from the open sky by day on top of vanilla's, as a share of the unlit colour: lifts
// shade more than sun, as daylight does.
const HL_SKY_FILL = vec3(0.22, 0.26, 0.32);

// WP3/WP5: water.
// How steep the waves are: the noise's slope is scaled by this.
const HL_WAVE_STRENGTH = 0.12;
// How fast water darkens with depth, per block, and its opacity in the shallows and the deep.
const HL_WATER_ABSORPTION = 0.15;
const HL_WATER_CLEAR = 0.15;
const HL_WATER_DEEP = 0.72;
// What is left of the water's colour in deep water, and the reflection seen straight down.
const HL_WATER_DARKEST = 0.8;
const HL_WATER_REFLECT = 0.05;
// The depth, in blocks, all water takes toward the render distance and beyond.
const HL_WATER_FAR_DEPTH = 12.0;
