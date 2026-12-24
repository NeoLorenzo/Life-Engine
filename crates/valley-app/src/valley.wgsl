// Unified WGSL shader for Econ-Engine 3D valley rendering (wgpu 30).

struct SceneUniforms {
    view_proj: mat4x4<f32>,
    eye_pos: vec4<f32>,        // xyz = camera eye, w = animation clock in seconds
    sun_dir: vec4<f32>,        // xyz = toward sun, w = sun_intensity
    sun_color: vec4<f32>,      // xyz = sun rgb, w = fog_density
    sky_color: vec4<f32>,      // xyz = horizon and fog rgb, w = encode_srgb (0 or 1)
    ambient_sky: vec4<f32>,    // xyz = hemisphere upper
    ambient_ground: vec4<f32>, // xyz = hemisphere lower, w = daylight 0..1
    grass_tint: vec4<f32>,     // xyz = seasonal grass rgb multiplier, w = num_fires
    fire_lights: array<vec4<f32>, 8>, // xyz = world pos, w = intensity
    light_vp: mat4x4<f32>,     // world to shadow map
    inv_vp: mat4x4<f32>,
    target_pos: vec4<f32>,     // xyz = camera target, w = camera distance
    leaf: vec4<f32>,           // xyz = deciduous leaf rgb, w = share of leaves out
    misc: vec4<f32>,           // number of camps, shadow strength, shadow texel (m), valley half size (m)
    camps: array<vec4<f32>, 32>, // xyz = hearth, w = camp radius
    bush_leaf: array<vec4<f32>, 2>, // hazel, bilberry: xyz = leaf rgb, w = 1 in fruit
};

@group(0) @binding(0)
var<uniform> u: SceneUniforms;
@group(1) @binding(0)
var shadow_map: texture_depth_2d;
@group(1) @binding(1)
var shadow_sampler: sampler_comparison;
// Terrain only: x = metres into the water / 6 (land negative), y = how strongly the water laps.
@group(2) @binding(0)
var shore_map: texture_2d<f32>;
@group(2) @binding(1)
var shore_sampler: sampler;

fn linear_to_srgb(c: vec3<f32>) -> vec3<f32> {
    let clamped = clamp(c, vec3<f32>(0.0), vec3<f32>(1.0));
    let low = clamped * 12.92;
    let high = 1.055 * pow(clamped, vec3<f32>(1.0 / 2.4)) - vec3<f32>(0.055);
    return select(high, low, clamped <= vec3<f32>(0.0031308));
}

fn srgb_to_linear(c: vec3<f32>) -> vec3<f32> {
    let clamped = clamp(c, vec3<f32>(0.0), vec3<f32>(1.0));
    return pow(clamped, vec3<f32>(2.2));
}

// Highlight shoulder, then the encoding the target needs.
fn tone(linear_rgb: vec3<f32>) -> vec3<f32> {
    let x = linear_rgb * 1.55;
    let mapped = x * (1.0 + x * 0.20) / (1.0 + x * 0.55);
    if (u.sky_color.w > 0.5) {
        return linear_to_srgb(mapped);
    }
    return clamp(mapped, vec3<f32>(0.0), vec3<f32>(1.0));
}

fn finish_color(linear_rgb: vec3<f32>, world_pos: vec3<f32>) -> vec3<f32> {
    let dist = distance(world_pos, u.eye_pos.xyz);
    let fog_t = 1.0 - exp(-u.sun_color.w * dist);
    let haze = srgb_to_linear(u.sky_color.xyz);
    return tone(mix(linear_rgb, haze, clamp(fog_t, 0.0, 0.94)));
}

fn campfire_glow(world_pos: vec3<f32>, normal: vec3<f32>) -> vec3<f32> {
    var glow = vec3<f32>(0.0);
    let count = i32(u.grass_tint.w + 0.5);
    for (var i = 0; i < count; i = i + 1) {
        let f = u.fire_lights[i];
        let to_f = f.xyz - world_pos;
        let d2 = dot(to_f, to_f) + 3.5;
        let atten = f.w / (1.0 + d2 * 0.030);
        let ndl = max(dot(normal, normalize(to_f)), 0.18);
        glow = glow + vec3<f32>(1.0, 0.46, 0.14) * (atten * ndl);
    }
    return glow;
}

// ----------------------------------------------------------------------------
// Noise
// ----------------------------------------------------------------------------

fn hash_cell(p: vec2<f32>) -> f32 {
    let q = vec2<u32>(vec2<i32>(p));
    var h = (q.x * 0x9e3779b1u) ^ (q.y * 0x85ebca77u);
    h = (h ^ (h >> 15u)) * 0x2c1b3c6du;
    h = (h ^ (h >> 12u)) * 0x297a2d39u;
    h = h ^ (h >> 15u);
    return f32(h) / 4294967295.0;
}

fn noise(p: vec2<f32>) -> f32 {
    let c = floor(p);
    let f = p - c;
    let w = f * f * (3.0 - 2.0 * f);
    let a = mix(hash_cell(c), hash_cell(c + vec2<f32>(1.0, 0.0)), w.x);
    let b = mix(hash_cell(c + vec2<f32>(0.0, 1.0)), hash_cell(c + vec2<f32>(1.0, 1.0)), w.x);
    return mix(a, b, w.y);
}

fn fbm(p: vec2<f32>) -> f32 {
    return noise(p) * 0.55 + noise(p * 2.13 + 17.0) * 0.28 + noise(p * 4.37 + 51.0) * 0.17;
}

fn noise3(p: vec3<f32>) -> f32 {
    let z = floor(p.y);
    let f = p.y - z;
    let a = noise(p.xz + z * vec2<f32>(37.0, 91.0));
    let b = noise(p.xz + (z + 1.0) * vec2<f32>(37.0, 91.0));
    return mix(a, b, f * f * (3.0 - 2.0 * f));
}

// ----------------------------------------------------------------------------
// Light
// ----------------------------------------------------------------------------

/// 1 in sun, 0 in shade. Fades out at the edge of the shadow map.
fn sun_visible(world_pos: vec3<f32>, normal: vec3<f32>) -> f32 {
    let texel = 1.0 / 4096.0;
    let lifted = world_pos + normal * u.misc.z * 1.6;
    let clip = u.light_vp * vec4<f32>(lifted, 1.0);
    let uv = vec2<f32>(clip.x * 0.5 + 0.5, 0.5 - clip.y * 0.5);
    let edge = max(abs(clip.x), abs(clip.y));
    var lit = 0.0;
    for (var i = 0; i < 4; i = i + 1) {
        let o = vec2<f32>(f32(i & 1) - 0.5, f32(i >> 1u) - 0.5) * 1.5 * texel;
        lit = lit + textureSampleCompareLevel(shadow_map, shadow_sampler, uv + o, clip.z);
    }
    lit = lit * 0.25;
    let inside = (1.0 - smoothstep(0.85, 0.98, edge)) * u.misc.y;
    return mix(1.0, lit, inside);
}

fn ambient_at(n: vec3<f32>) -> vec3<f32> {
    let hemi = n.y * 0.5 + 0.5;
    return mix(srgb_to_linear(u.ambient_ground.xyz), srgb_to_linear(u.ambient_sky.xyz), hemi);
}

fn sun_light() -> vec3<f32> {
    return srgb_to_linear(u.sun_color.xyz) * u.sun_dir.w;
}

/// Sky radiance in a direction: pale at the horizon, deeper overhead, with thin cloud.
fn sky_at(dir: vec3<f32>) -> vec3<f32> {
    let horizon = srgb_to_linear(u.sky_color.xyz);
    let zenith = horizon * vec3<f32>(0.34, 0.52, 0.86);
    let up = max(dir.y, 0.0);
    var c = mix(horizon, zenith, pow(up, 0.55));
    let toward = max(dot(dir, normalize(u.sun_dir.xyz)), 0.0);
    let above = smoothstep(-0.10, 0.03, u.sun_dir.y);
    let day = u.ambient_ground.w;
    if (up > 0.02) {
        let p = dir.xz / (up + 0.12) * 1.1 + vec2<f32>(u.eye_pos.w * 0.004, 0.0);
        let cloud = smoothstep(0.50, 0.80, fbm(p)) * smoothstep(0.02, 0.22, up);
        c = mix(c, (horizon * 0.5 + sun_light() * 0.28) * (0.25 + 0.75 * day), cloud * 0.65);
    }
    c = c + srgb_to_linear(u.sun_color.xyz) * above
        * (pow(toward, 24.0) * 0.16 + smoothstep(0.99965, 0.99985, toward) * 6.0);
    return c;
}

// ============================================================================
// Sky
// ============================================================================

struct SkyOut {
    @builtin(position) clip_pos: vec4<f32>,
    @location(0) ndc: vec2<f32>,
};

@vertex
fn vs_sky(@builtin(vertex_index) idx: u32) -> SkyOut {
    var out: SkyOut;
    let p = vec2<f32>(f32(idx & 1u) * 4.0 - 1.0, f32(idx >> 1u) * 4.0 - 1.0);
    out.clip_pos = vec4<f32>(p, 1.0, 1.0);
    out.ndc = p;
    return out;
}

@fragment
fn fs_sky(in: SkyOut) -> @location(0) vec4<f32> {
    let far = u.inv_vp * vec4<f32>(in.ndc, 1.0, 1.0);
    let dir = normalize(far.xyz / far.w - u.eye_pos.xyz);
    return vec4<f32>(tone(sky_at(dir)), 1.0);
}

// ============================================================================
// Terrain & Water pipeline
// ============================================================================

struct TerrainIn {
    @location(0) pos: vec3<f32>,
    @location(1) normal: vec3<f32>,
    // Land: x = bare soil share, y = stone share. Water: x = depth in metres.
    @location(2) paint: vec3<f32>,
    @location(3) kind: f32,
};

struct TerrainOut {
    @builtin(position) clip_pos: vec4<f32>,
    @location(0) world_pos: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) paint: vec3<f32>,
    @location(3) kind: f32,
};

@vertex
fn vs_terrain(in: TerrainIn) -> TerrainOut {
    var out: TerrainOut;
    out.world_pos = in.pos;
    out.clip_pos = u.view_proj * vec4<f32>(in.pos, 1.0);
    out.normal = in.normal;
    out.paint = in.paint;
    out.kind = in.kind;
    return out;
}

fn ground_albedo(p: vec2<f32>, paint: vec3<f32>, n: vec3<f32>, near: f32) -> vec3<f32> {
    let broad = fbm(p / 95.0);
    let mid = fbm(p / 14.0 + 7.0);
    let fine = mix(0.5, noise(p * 0.9), near * 0.8 + 0.2);
    let grain = mix(0.5, noise(p * 6.0), near);

    let lush = vec3<f32>(0.33, 0.44, 0.19);
    let dry = vec3<f32>(0.50, 0.49, 0.27);
    let moss = vec3<f32>(0.25, 0.34, 0.15);
    let heath = vec3<f32>(0.38, 0.32, 0.23);
    let winter = vec3<f32>(0.45, 0.41, 0.28);
    let soil = vec3<f32>(0.41, 0.33, 0.23);
    let rock = vec3<f32>(0.52, 0.51, 0.48);

    var c = mix(lush, dry, smoothstep(0.38, 0.66, broad * 0.6 + mid * 0.4));
    c = mix(c, moss, smoothstep(0.52, 0.70, fbm(p / 27.0 + 31.0)) * 0.7);
    c = mix(c, winter, (1.0 - u.leaf.w) * 0.62);
    c = c * u.grass_tint.xyz;
    let steep = smoothstep(0.10, 0.30, 1.0 - n.y);
    let bare = smoothstep(0.30, 0.80, paint.x + steep + (mid - 0.5) * 0.9);
    c = mix(c, mix(heath, soil, smoothstep(0.35, 0.65, fine)), bare * 0.75);
    let stone = smoothstep(0.35, 0.75, paint.y + steep * 0.4 + (mid - 0.5) * 0.8 + (fine - 0.5) * 0.4);
    let lichen = mix(rock, vec3<f32>(0.44, 0.45, 0.34), smoothstep(0.45, 0.7, fbm(p / 3.0)));
    c = mix(c, lichen, stone * 0.85);

    // Ground worn bare round the hearths.
    let count = i32(u.misc.x + 0.5);
    for (var i = 0; i < count; i = i + 1) {
        let camp = u.camps[i];
        let d = distance(p, camp.xz) + (mid - 0.5) * 7.0 + (fine - 0.5) * 2.5;
        let worn = 1.0 - smoothstep(camp.w * 0.25, camp.w * 0.95, d);
        c = mix(c, vec3<f32>(0.44, 0.37, 0.27), worn * 0.85);
    }
    return c * (0.86 + 0.20 * fine + 0.12 * (grain - 0.5) + 0.10 * (broad - 0.5));
}

/// Metres into the water, negative on land, and how strongly the water laps here.
/// Good to 6 m from the shore.
fn shore_at(p: vec2<f32>) -> vec2<f32> {
    let uv = p / (2.0 * u.misc.w) + 0.5;
    return textureSampleLevel(shore_map, shore_sampler, uv, 0.0).xy * vec2<f32>(6.0, 1.0);
}

@fragment
fn fs_terrain(in: TerrainOut) -> @location(0) vec4<f32> {
    let p = in.world_pos.xz;
    let eye_d = distance(u.eye_pos.xyz, in.world_pos);
    let ground_n = normalize(in.normal);
    let sun_l = normalize(u.sun_dir.xyz);
    let view_v = normalize(u.eye_pos.xyz - in.world_pos);
    let t = u.eye_pos.w;

    // The mesh says where the water is. Close to its edge the shore map takes over and the edge is
    // drawn there: broken up by at most 0.2 m and lapping by at most 0.15 m, to and fro.
    let is_water = in.kind > 1.0;
    let across = vec2<f32>(length(dpdx(p)), length(dpdy(p)));
    let pixel = max(across.x, across.y);
    let shore = shore_at(p);
    var into = shore.x;
    let soft = clamp(fwidth(into), 0.06, 4.0);
    var still = into;
    var swell = 0.0;
    let inside = max(abs(p.x), abs(p.y)) < u.misc.w;
    let close = 1.0 - smoothstep(0.12, 0.60, pixel);
    let by_shore = inside && abs(into) < 5.9;
    if (by_shore && close > 0.0) {
        let rough = (noise(p * 0.9) - 0.5) * 0.26 + (noise(p * 3.7) - 0.5) * 0.14;
        // Neighbouring stretches of shore are at different points of the swell.
        let turn = noise(p * 0.22 + 9.0) * 14.0;
        swell = sin(t * 1.25 + turn) * 0.65 + sin(t * 1.93 - turn * 1.7) * 0.35;
        still = into + rough * close;
        into = still + swell * (0.03 + 0.12 * shore.y) * close;
    }
    var cover = f32(is_water);
    if (by_shore) {
        let drawn = smoothstep(-0.5, 0.5, into / soft);
        cover = mix(drawn, cover, smoothstep(1.5, 4.0, pixel));
    }

    // The ground, also seen through the shallows.
    let shallow = by_shore && into < 2.5 && close > 0.0;
    var albedo = vec3<f32>(0.0);
    let near = 1.0 - smoothstep(40.0, 260.0, eye_d);
    if (cover < 1.0 || shallow) {
        albedo = srgb_to_linear(ground_albedo(p, in.paint * f32(!is_water), ground_n, near));
        if (by_shore) {
            // Bare and wet as far as the water reaches, and still so when it draws back.
            let mud = srgb_to_linear(vec3<f32>(0.43, 0.40, 0.32)) * (0.75 + 0.5 * noise(p * 2.3));
            albedo = mix(albedo, mud, smoothstep(-1.4, 0.1, still) * 0.7);
            albedo = albedo * (1.0 - 0.42 * smoothstep(-0.55, -0.12, still));
        }
    }

    var land = vec3<f32>(0.0);
    let sun = sun_visible(in.world_pos, ground_n);
    if (cover < 1.0) {
        var n = ground_n;
        if (near > 0.0) {
            let e = 0.25;
            let q = p * 1.6;
            let h0 = noise(q) + noise(q * 3.1) * 0.35;
            let hx = noise(q + vec2<f32>(e, 0.0)) + noise((q + vec2<f32>(e, 0.0)) * 3.1) * 0.35;
            let hz = noise(q + vec2<f32>(0.0, e)) + noise((q + vec2<f32>(0.0, e)) * 3.1) * 0.35;
            n = normalize(n + vec3<f32>(h0 - hx, 0.0, h0 - hz) * 0.45 * near);
        }
        land = albedo * (ambient_at(n) + sun_light() * max(dot(n, sun_l), 0.0) * sun
            + campfire_glow(in.world_pos, n));
    }

    var water = vec3<f32>(0.0);
    if (cover > 0.0) {
        let calm = 1.0 - smoothstep(80.0, 1500.0, eye_d);
        let a = p * 0.55 + vec2<f32>(t * 0.35, t * 0.22);
        let b = p * 1.7 - vec2<f32>(t * 0.5, -t * 0.31);
        let e = 0.35;
        let h0 = noise(a) + noise(b) * 0.4;
        let hx = noise(a + vec2<f32>(e, 0.0)) + noise(b + vec2<f32>(e, 0.0)) * 0.4;
        let hz = noise(a + vec2<f32>(0.0, e)) + noise(b + vec2<f32>(0.0, e)) * 0.4;
        let k = 0.10 * calm + 0.012;
        var tilt = vec2<f32>(h0 - hx, h0 - hz) * k / e;

        let depth = in.paint.x * f32(is_water) + (noise(p * 0.35) - 0.5) * 0.12;
        var see = max(depth + 0.25, 0.0);
        if (by_shore) {
            see = mix(max(into, 0.0) * 0.16, see, smoothstep(0.5, 5.0, into));
            // Small waves run in to the shore, in patches, and die out at the edge.
            let fine = 1.0 - smoothstep(0.05, 0.22, pixel);
            if (fine > 0.0) {
                let d = 0.5;
                let up = vec2<f32>(shore_at(p + vec2<f32>(d, 0.0)).x, shore_at(p + vec2<f32>(0.0, d)).x);
                let way = (up - shore.x) / d;
                let size = smoothstep(0.0, 0.5, into) * (1.0 - smoothstep(1.5, 5.0, into))
                    * smoothstep(0.45, 0.95, h0) * (0.25 + 0.75 * shore.y);
                tilt = tilt - way * cos(into * 7.0 + t * 2.6) * size * fine * 0.10;
            }
        }
        let n = normalize(vec3<f32>(tilt.x, 1.0, tilt.y));

        let deep = srgb_to_linear(vec3<f32>(0.10, 0.21, 0.23));
        let bed = srgb_to_linear(vec3<f32>(0.31, 0.34, 0.26));
        var body = mix(bed, deep, 1.0 - exp(-see * 1.5));
        if (shallow) {
            body = mix(body, albedo, exp(-see * 9.0) * close * (1.0 - smoothstep(1.5, 2.5, into)));
        }
        water = body * (ambient_at(n) + sun_light() * max(sun_l.y, 0.0) * sun * 0.8
            + campfire_glow(in.world_pos, n));
        let ndv = max(dot(n, view_v), 0.0);
        let fresnel = 0.05 + 0.95 * pow(1.0 - ndv, 4.0);
        var r = reflect(-view_v, n);
        r.y = abs(r.y);
        water = mix(water, sky_at(normalize(r)) * 0.85, fresnel);
        let spec = pow(max(dot(n, normalize(sun_l + view_v)), 0.0), 220.0) * sun;
        water = water + sun_light() * spec * 0.9;
        if (shallow) {
            // The rim of the water catches the light, in patches and more so on wide lakes.
            let off = (into - 0.06) / max(soft, 0.08);
            let rim = exp(-off * off) * (0.06 + 0.12 * shore.y) * (1.0 + 0.7 * swell)
                * smoothstep(0.2, 0.9, noise(p * 1.3));
            water = mix(water, (ambient_at(n) + sun_light() * max(sun_l.y, 0.0) * sun) * 0.55, rim * close);
        }
    }
    return vec4<f32>(finish_color(mix(land, water, cover), in.world_pos), 1.0);
}

// ============================================================================
// GPU-Instanced Low-Poly Entities
// ============================================================================

struct ModelIn {
    @location(0) pos: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) color: vec3<f32>,
    @location(3) mat_kind: f32,
};

struct InstanceIn {
    @location(4) col0: vec4<f32>,
    @location(5) col1: vec4<f32>,
    @location(6) col2: vec4<f32>,
    @location(7) col3: vec4<f32>,
    @location(8) inst_color: vec4<f32>, // xyz = color, w = flags
};

struct ModelOut {
    @builtin(position) clip_pos: vec4<f32>,
    @location(0) world_pos: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) color: vec3<f32>,
    @location(3) mat_kind: f32,
    @location(4) foliage: f32,
};

const HIDDEN: vec4<f32> = vec4<f32>(0.0, 0.0, -2.0, 1.0);

fn sway(world_pos: vec3<f32>, height: f32) -> vec3<f32> {
    let t = u.eye_pos.w;
    let a = sin(t * 1.3 + world_pos.x * 0.11 + world_pos.z * 0.07);
    let b = sin(t * 2.9 + world_pos.x * 0.7 + world_pos.z * 0.5);
    let k = min(height * height * 0.0016, 0.22);
    return world_pos + vec3<f32>(a * k + b * k * 0.25, 0.0, b * k * 0.3);
}

// As in wound.rs: a trunk of size 1 at its corners, half a metre under the ground and 3.2 m up, and
// the width of a strip of bark.
const TRUNK_LOW: f32 = 0.36;
const TRUNK_HIGH: f32 = 0.26;
const STRIP_WIDE: f32 = 0.055;
const SIDE_ANGLE: f32 = 0.7853982;

fn corner_m(up: f32, inst: InstanceIn) -> f32 {
    return mix(TRUNK_LOW, TRUNK_HIGH, (up / inst.col1.y + 0.5) / 3.7) * inst.col2.x;
}

/// The way a strip of a wound faces at x across it, in the frame of the tree.
fn wound_way(x: f32, inst: InstanceIn) -> f32 {
    return inst.col0.y + x * STRIP_WIDE / corner_m(1.2, inst);
}

/// Bends a strip of bare wood round the eight sides of its trunk. What it needs to know is in the
/// matrix, see `Trunk::wound`.
fn wound_world(in: ModelIn, inst: InstanceIn) -> vec3<f32> {
    let long = inst.col1.x;
    let tip = inst.col2.z;
    let up = inst.col0.z + select(long - tip + (in.pos.y - 1.0) * tip, in.pos.y * (long - tip), in.pos.y < 1.0);
    // No two run out to the same side.
    var x = in.pos.x + (inst.col0.w - 0.5) * 0.8 * max(in.pos.y - 1.0, 0.0);
    var lift = in.pos.z + 0.004;
    // No bark is left on the side where the next strip is off too.
    let side = i32(floor((in.mat_kind - 6.0) * 4.0 + 0.5));
    let beside = select(inst.col1.w, inst.col1.z, side == 1);
    if (side > 0 && up < beside) {
        x = clamp(x, -0.4, 0.4);
        lift = -0.01;
    }
    let way = wound_way(x, inst);
    let a = way + 16.0 * SIDE_ANGLE;
    let off = a - floor(a / SIDE_ANGLE) * SIDE_ANGLE - SIDE_ANGLE * 0.5;
    let out = corner_m(up, inst) * cos(SIDE_ANGLE * 0.5) / cos(off) + lift;
    let turned = way + inst.col0.x;
    return sway(inst.col3.xyz + vec3<f32>(sin(turned) * out, up, cos(turned) * out), up);
}

fn wound_normal(in: ModelIn, inst: InstanceIn) -> vec3<f32> {
    var way = wound_way(in.pos.x, inst);
    if (in.mat_kind < 6.1) {
        // Wood is as flat as the side of the trunk it is on.
        way = mix((floor(way / SIDE_ANGLE) + 0.5) * SIDE_ANGLE, way, 0.35);
    }
    let s = sin(way + inst.col0.x);
    let c = cos(way + inst.col0.x);
    let n = in.normal / vec3<f32>(STRIP_WIDE, max(inst.col1.x, 0.1), 1.0);
    return normalize(vec3<f32>(c * n.x + s * n.z, n.y, c * n.z - s * n.x));
}

fn on_a_trunk(inst: InstanceIn) -> bool {
    return inst.inst_color.w < -1.5;
}

fn instance_world(in: ModelIn, inst: InstanceIn) -> vec3<f32> {
    if (on_a_trunk(inst)) {
        return wound_world(in, inst);
    }
    let model = mat4x4<f32>(inst.col0, inst.col1, inst.col2, inst.col3);
    var local_pos = in.pos;
    // Slight warm flicker on emissive campfire flame tips (keep ember bed steady).
    if (in.mat_kind > 1.5 && in.mat_kind < 2.5 && in.pos.y > 0.20) {
        let phase = u.eye_pos.w * 7.8 + inst.col3.x * 0.37 + inst.col3.z * 0.29;
        local_pos.y = local_pos.y * (0.90 + 0.18 * sin(phase));
        local_pos.x = local_pos.x + 0.03 * sin(phase * 1.3);
    }
    return (model * vec4<f32>(local_pos, 1.0)).xyz;
}

@vertex
fn vs_instanced(in: ModelIn, inst: InstanceIn) -> ModelOut {
    let model = mat4x4<f32>(inst.col0, inst.col1, inst.col2, inst.col3);
    let world_pos = instance_world(in, inst);
    var out: ModelOut;
    if (on_a_trunk(inst)) {
        // Left out with its tree.
        if (tree_in_the_way(inst.col3.xyz, inst.col2.x)) {
            out.clip_pos = HIDDEN;
            return out;
        }
        // A little nearer to the eye than the bark, or the two would flicker far away.
        let nearer = mix(world_pos, u.eye_pos.xyz, 0.0012);
        out.clip_pos = u.view_proj * vec4<f32>(nearer, 1.0);
        out.world_pos = world_pos;
        out.normal = wound_normal(in, inst);
        let wood = in.mat_kind < 6.1;
        out.color = in.color * select(vec3<f32>(1.0), inst.inst_color.xyz, wood);
        out.mat_kind = select(0.0, 6.0 + inst.col2.y * 0.9, wood);
        out.foliage = 0.0;
        return out;
    }
    out.clip_pos = u.view_proj * vec4<f32>(world_pos, 1.0);
    out.world_pos = world_pos;
    out.normal = normalize((model * vec4<f32>(in.normal, 0.0)).xyz);
    out.color = select(in.color, in.color * inst.inst_color.xyz, in.mat_kind > 1.5 && in.mat_kind < 3.5);
    out.mat_kind = in.mat_kind;
    out.foliage = select(0.0, 1.0, (in.mat_kind > 2.5 && in.mat_kind < 3.5 && inst.inst_color.w >= 0.0)
        || (in.mat_kind > 4.5 && in.mat_kind < 5.5));
    return out;
}

@vertex
fn vs_instanced_shadow(in: ModelIn, inst: InstanceIn) -> @builtin(position) vec4<f32> {
    if (in.mat_kind > 1.5 && in.mat_kind < 2.5) {
        return HIDDEN;
    }
    return u.light_vp * vec4<f32>(instance_world(in, inst), 1.0);
}

fn lit_model(albedo: vec3<f32>, n: vec3<f32>, in: ModelOut) -> vec3<f32> {
    let sun_l = normalize(u.sun_dir.xyz);
    let sun = sun_visible(in.world_pos, n);
    // Leaves let some light through, so their shaded side is not black.
    let wrap = in.foliage * 0.35;
    let ndl = max((dot(n, sun_l) + wrap) / (1.0 + wrap), 0.0);
    return albedo * (ambient_at(n) + sun_light() * ndl * mix(sun, 1.0, wrap * 0.4)
        + campfire_glow(in.world_pos, n));
}

@fragment
fn fs_instanced(in: ModelOut) -> @location(0) vec4<f32> {
    if (in.mat_kind > 1.5 && in.mat_kind < 2.5) {
        // Emissive flame or selection ring.
        let em = srgb_to_linear(in.color) * 1.15;
        return vec4<f32>(finish_color(em, in.world_pos), 1.0);
    }
    var n = normalize(in.normal);
    var albedo = srgb_to_linear(in.color);
    if (in.foliage > 0.5) {
        let eye_d = distance(u.eye_pos.xyz, in.world_pos);
        let near = 1.0 - smoothstep(60.0, 180.0, eye_d);
        // Distant crowns thin out too when the leaves are down.
        let bare = select(0.0, 1.0 - u.leaf.w, in.mat_kind < 3.5);
        if (bare > 0.02 && noise3(in.world_pos * 1.9) < bare * 0.56 * (1.0 - near)) {
            discard;
        }
        if (near > 0.0) {
            // Break smooth crowns into leaves: mottled, ragged at the outline, thin out of season.
            let fine = noise3(in.world_pos * 17.0);
            let leaf = noise3(in.world_pos * 8.0 + 3.0);
            let clump = noise3(in.world_pos * 2.6 + 9.0);
            let speck = smoothstep(0.22, 0.78, fine * 0.45 + leaf * 0.40 + clump * 0.15);
            let view_v = normalize(u.eye_pos.xyz - in.world_pos);
            let rim = 1.0 - abs(dot(n, view_v));
            let cover = select(1.0, u.leaf.w, in.mat_kind < 3.5);
            let gap = (0.07 + 0.75 * rim * rim * rim + 0.62 * (1.0 - cover)) * near;
            if (speck < gap) {
                discard;
            }
            albedo = albedo * mix(1.0, 0.42 + 0.85 * speck + 0.25 * clump, near);
            n = normalize(n + (vec3<f32>(leaf, fine, 1.0 - leaf) - 0.5) * 1.3 * near);
        }
    }
    if (in.mat_kind > 5.9) {
        // Bare wood: the grain runs up the trunk, and it shines while it is wet.
        let near = 1.0 - smoothstep(6.0, 30.0, distance(u.eye_pos.xyz, in.world_pos));
        let p = in.world_pos;
        let grain = noise3(p * vec3<f32>(95.0, 3.0, 95.0)) - 0.5;
        let broad = noise3(p * vec3<f32>(24.0, 1.3, 24.0)) - 0.5;
        albedo = albedo * (1.0 + (grain * 0.42 + broad * 0.34) * near);
        let wet = fract(in.mat_kind) / 0.9;
        n = normalize(n + vec3<f32>(grain, 0.0, broad) * 0.25 * near);
        let view_v = normalize(u.eye_pos.xyz - p);
        let shine = pow(max(dot(n, normalize(normalize(u.sun_dir.xyz) + view_v)), 0.0), 42.0);
        let lit = lit_model(albedo, n, in) + sun_light() * shine * wet * 0.30 * sun_visible(p, n);
        return vec4<f32>(finish_color(lit, p), 1.0);
    }
    return vec4<f32>(finish_color(lit_model(albedo, n, in), in.world_pos), 1.0);
}

// ============================================================================
// Trees, bushes, wood piles and stones
// ============================================================================

struct PlantIn {
    @location(4) place: vec4<f32>, // xyz = foot, w = yaw
    // Width scale, height scale, state (2 = a standing tree, up to 3 with the leaves within reach
    // picked, else share of stock or logs left),
    // look (see plants.rs) plus 0.9 * tint.
    @location(5) shape: vec4<f32>,
    // How far up to 32 points of the plant rise from its foot to lie on the ground (see
    // `ground_words` in plants.rs): the largest in metres, then a signed byte each as a share of it.
    @location(6) ground_a: vec4<u32>,
    @location(7) ground_b: vec4<u32>,
    @location(8) ground_c: u32,
};

// As in plants.rs and flora.rs.
const FIRST_BUSH: f32 = 3.0;
const BERRY: f32 = 4.0;
const WOOD_PILE: f32 = 5.0;
const STONE: f32 = 6.0;
const BURDOCK: f32 = 7.0; // and reedmace, 8
const ACORNS: f32 = 9.0;
const MUSHROOMS: f32 = 10.0;
const HEAPS: f32 = 24.0; // of acorns under one oak
const CAPS: f32 = 18.0; // mushrooms of a patch
const SIDE_M: f32 = 0.4;
const LOGS: f32 = 3.0;
const STICKS: f32 = 16.0;

/// Whether this part of the mesh is there, given what the plant has left.
fn part_shown(mat_kind: f32, plant: PlantIn) -> bool {
    let look = floor(plant.shape.w);
    let left = plant.shape.z;
    if (mat_kind > 6.5) {
        return left < 1.5 && left >= fract(mat_kind);
    }
    if (look < FIRST_BUSH) {
        // Bunches of leaves within reach go one after another, picked or fallen.
        let nth = fract(mat_kind);
        if (nth > 0.002 && mat_kind > 2.5 && mat_kind < 5.5) {
            let fallen = select(0.0, 1.0 - u.leaf.w, mat_kind < 3.5);
            return left > 1.5 && (nth - 0.004) / 0.4 >= max(left - 2.0, fallen);
        }
        return left > 1.5;
    }
    if (mat_kind > 3.5 && mat_kind < 4.5) {
        let ripe = u.bush_leaf[u32(look - FIRST_BUSH) & 1u].w > 0.5;
        return ripe && left >= (mat_kind - 4.0) * 2.0;
    }
    if (look >= BURDOCK) {
        return left >= fract(mat_kind) * 2.0;
    }
    return true;
}

/// Standing trees between the camera and what it looks at are left out of the picture, close up only.
/// Their shadows stay.
fn in_the_way(plant: PlantIn) -> bool {
    if (plant.shape.w >= FIRST_BUSH || plant.shape.z < 1.5) {
        return false;
    }
    return tree_in_the_way(plant.place.xyz, plant.shape.y);
}

fn tree_in_the_way(foot: vec3<f32>, size: f32) -> bool {
    if (u.target_pos.w > 160.0) {
        return false;
    }
    let along = u.eye_pos.xyz - u.target_pos.xyz;
    let flat_len = max(length(along.xz), 0.1);
    let t = dot(foot.xz - u.target_pos.xz, along.xz) / (flat_len * flat_len);
    if (t * flat_len < 2.5 || t > 1.1) {
        return false;
    }
    let nearest = u.target_pos.xyz + along * t;
    let top = foot.y + 14.0 * size;
    let reach = 4.0 + 0.22 * u.target_pos.w * (1.0 - 0.6 * t);
    return distance(foot.xz, nearest.xz) < reach && top > nearest.y - 2.0;
}

fn ground_point(plant: PlantIn, i: u32) -> f32 {
    let word = i / 4u + 1u;
    let first = select(plant.ground_b, plant.ground_a, word < 4u)[word & 3u];
    let four = select(first, plant.ground_c, word == 8u);
    return bitcast<f32>(plant.ground_a.x) * unpack4x8snorm(four)[i & 3u];
}

/// Rise of the ground per metre of the mesh at a vertex, for things that hug it.
fn ground_slope(in: ModelIn, plant: PlantIn) -> vec2<f32> {
    let look = floor(plant.shape.w);
    if (look != BERRY && look != STONE && look != BURDOCK && look < ACORNS) {
        return vec2<f32>(0.0);
    }
    let x = select(-ground_point(plant, 1u), ground_point(plant, 0u), in.pos.x > 0.0);
    let z = select(-ground_point(plant, 3u), ground_point(plant, 2u), in.pos.z > 0.0);
    return vec2<f32>(x, z) / SIDE_M;
}

/// How far to lift a vertex so that what lies on the ground follows it. Each end of a stick or log
/// has its own point, so it stays straight. What stands is not moved.
fn ground_rise(in: ModelIn, plant: PlantIn) -> f32 {
    let look = floor(plant.shape.w);
    let nth = fract(in.mat_kind);
    if (in.mat_kind > 6.5 && look != STONE) {
        if (nth < 0.002) {
            return 0.0; // the stump
        }
        let pieces = select(LOGS, STICKS, look == WOOD_PILE);
        return ground_point(plant, 2u * u32(nth * pieces) + u32(in.mat_kind >= 8.0));
    }
    let rise = dot(ground_slope(in, plant), in.pos.xz);
    if (look >= ACORNS) {
        let each = select(HEAPS, CAPS, look == MUSHROOMS);
        return rise + ground_point(plant, 4u + u32(nth / 0.45 * each));
    }
    return rise;
}

fn plant_world(in: ModelIn, plant: PlantIn) -> vec3<f32> {
    let s = sin(plant.place.w);
    let c = cos(plant.place.w);
    var l = in.pos * plant.shape.xyx;
    let stands = l.y;
    l.y = l.y + ground_rise(in, plant);
    let w = plant.place.xyz + vec3<f32>(c * l.x + s * l.z, l.y, c * l.z - s * l.x);
    return sway(w, stands);
}

@vertex
fn vs_plant(in: ModelIn, plant: PlantIn) -> ModelOut {
    var out: ModelOut;
    if (!part_shown(in.mat_kind, plant) || in_the_way(plant)) {
        out.clip_pos = HIDDEN;
        return out;
    }
    let s = sin(plant.place.w);
    let c = cos(plant.place.w);
    let slope = ground_slope(in, plant) / plant.shape.x;
    var n = in.normal / plant.shape.xyx;
    n = n - vec3<f32>(slope.x, 0.0, slope.y) * n.y;
    out.world_pos = plant_world(in, plant);
    out.clip_pos = u.view_proj * vec4<f32>(out.world_pos, 1.0);
    out.normal = normalize(vec3<f32>(c * n.x + s * n.z, n.y, c * n.z - s * n.x));
    let look = floor(plant.shape.w);
    out.mat_kind = select(in.mat_kind, 0.0, in.mat_kind > 6.5);
    if (look >= BURDOCK) {
        out.mat_kind = floor(in.mat_kind);
    }
    out.foliage = 0.0;
    var color = in.color;
    let tint = (plant.shape.w - look) / 0.9;
    if (in.mat_kind > 2.5 && in.mat_kind < 3.5 && look >= FIRST_BUSH) {
        color = color * u.bush_leaf[select(0u, 1u, look == BERRY)].xyz * (0.92 + 0.16 * tint);
        out.foliage = 1.0;
    } else if (in.mat_kind > 2.5 && in.mat_kind < 3.5) {
        // No two trees turn at quite the same time.
        // Some stay green, some turn russet.
        let autumn = clamp((u.leaf.x - u.leaf.y) * 6.0, 0.0, 1.0) * u.leaf.w;
        var leaf = mix(u.leaf.xyz, vec3<f32>(0.42, 0.50, 0.22), autumn * smoothstep(0.55, 0.15, tint));
        leaf = mix(leaf, vec3<f32>(0.62, 0.37, 0.17), autumn * smoothstep(0.65, 0.95, tint) * 0.8);
        let mottled = leaf * (vec3<f32>(0.84, 0.88, 0.84) + vec3<f32>(0.34, 0.22, 0.18) * tint);
        color = color * mottled;
        out.foliage = 1.0;
    } else if (in.mat_kind > 4.5 && in.mat_kind < 5.5) {
        color = color * (vec3<f32>(0.82, 0.86, 0.86) + vec3<f32>(0.36, 0.28, 0.22) * tint);
        out.foliage = 1.0;
    }
    out.color = color;
    return out;
}

@vertex
fn vs_plant_shadow(in: ModelIn, plant: PlantIn) -> @builtin(position) vec4<f32> {
    if (!part_shown(in.mat_kind, plant)) {
        return HIDDEN;
    }
    return u.light_vp * vec4<f32>(plant_world(in, plant), 1.0);
}

// ============================================================================
// 3D Line Overlays (trails, remembered ways, top-5 tie lines)
// ============================================================================

struct LineIn {
    @location(0) pos: vec3<f32>,
    @location(1) color: vec4<f32>,
};

struct LineOut {
    @builtin(position) clip_pos: vec4<f32>,
    @location(0) color: vec4<f32>,
};

@vertex
fn vs_line(in: LineIn) -> LineOut {
    var out: LineOut;
    out.clip_pos = u.view_proj * vec4<f32>(in.pos, 1.0);
    out.color = in.color;
    return out;
}

@fragment
fn fs_line(in: LineOut) -> @location(0) vec4<f32> {
    var rgb = srgb_to_linear(in.color.rgb);
    if (u.sky_color.w > 0.5) {
        rgb = linear_to_srgb(rgb);
    }
    return vec4<f32>(rgb, in.color.a);
}

// ============================================================================
// Fullscreen Offscreen -> egui Blit Pass
// ============================================================================

@group(0) @binding(0)
var blit_tex: texture_2d<f32>;
@group(0) @binding(1)
var blit_sampler: sampler;

struct BlitOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex
fn vs_blit(@builtin(vertex_index) idx: u32) -> BlitOut {
    var positions = array<vec2<f32>, 3>(
        vec2<f32>(-1.0, -3.0),
        vec2<f32>(3.0, 1.0),
        vec2<f32>(-1.0, 1.0),
    );
    let p = positions[idx];
    var out: BlitOut;
    out.pos = vec4<f32>(p, 0.0, 1.0);
    out.uv = vec2<f32>(p.x * 0.5 + 0.5, 0.5 - p.y * 0.5);
    return out;
}

@fragment
fn fs_blit(in: BlitOut) -> @location(0) vec4<f32> {
    return textureSample(blit_tex, blit_sampler, in.uv);
}
