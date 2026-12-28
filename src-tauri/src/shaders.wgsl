struct Uniforms {
    time: f32,
    width: f32,
    height: f32,
    scene_id: u32,
    overlay_id: u32,
    has_image: u32,
    img_aspect: f32,
    speed: f32,
};

@group(0) @binding(0) var<uniform> u: Uniforms;
@group(0) @binding(1) var img_tex: texture_2d<f32>;
@group(0) @binding(2) var img_sampler: sampler;

struct VsOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex
fn vs_main(@builtin(vertex_index) idx: u32) -> VsOut {
    var out: VsOut;
    let x = f32((idx << 1u) & 2u);
    let y = f32(idx & 2u);
    out.pos = vec4<f32>(x * 2.0 - 1.0, 1.0 - y * 2.0, 0.0, 1.0);
    out.uv = vec2<f32>(x, y);
    return out;
}

// Fast hash & 2D smooth noise (GPU-friendly, zero loops overhead)
fn hash21(p_in: vec2<f32>) -> f32 {
    var p = fract(p_in * vec2<f32>(123.34, 456.21));
    p += dot(p, p + 45.32);
    return fract(p.x * p.y);
}

fn noise(p: vec2<f32>) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let u2 = f * f * (3.0 - 2.0 * f);
    let a = hash21(i);
    let b = hash21(i + vec2<f32>(1.0, 0.0));
    let c = hash21(i + vec2<f32>(0.0, 1.0));
    let d = hash21(i + vec2<f32>(1.0, 1.0));
    return mix(mix(a, b, u2.x), mix(c, d, u2.x), u2.y);
}

fn fbm(p_in: vec2<f32>) -> f32 {
    var p = p_in;
    var v = 0.0;
    var amp = 0.5;
    let rot = mat2x2<f32>(0.8, 0.6, -0.6, 0.8);
    for (var i = 0; i < 4; i++) {
        v += amp * noise(p);
        p = rot * p * 2.02 + vec2<f32>(13.1, 7.7);
        amp *= 0.5;
    }
    return v;
}

fn starfield(uv: vec2<f32>, t: f32, density: f32) -> f32 {
    let gv = fract(uv * density) - 0.5;
    let id = floor(uv * density);
    let h = hash21(id);
    if (h < 0.86) {
        return 0.0;
    }
    let offset = vec2<f32>(hash21(id + 17.3) - 0.5, hash21(id + 31.7) - 0.5) * 0.65;
    let d = length(gv - offset);
    let twinkle = 0.55 + 0.45 * sin(t * (1.2 + h * 2.5) + h * 62.8);
    return smoothstep(0.09, 0.008, d) * twinkle;
}

// Overlay 1: Soft falling rain streaks
fn overlay_rain(uv: vec2<f32>, aspect: f32, t: f32) -> vec3<f32> {
    var acc = 0.0;
    for (var layer = 0; layer < 3; layer++) {
        let fl = f32(layer);
        let scale = vec2<f32>(28.0 + fl * 16.0, 4.5 + fl * 2.2);
        var p = vec2<f32>(uv.x * aspect, uv.y) * scale;
        p.x += p.y * 0.14;
        p.y -= t * (4.2 + fl * 1.9);
        let id = floor(p);
        let f = fract(p);
        let h = hash21(id + fl * 19.1);
        if (h > 0.62) {
            let x_off = (h - 0.62) * 1.8 - 0.35;
            let dx = abs(f.x - 0.5 - x_off * 0.4);
            let streak = smoothstep(0.055, 0.005, dx) * smoothstep(0.0, 0.25, f.y) * smoothstep(1.0, 0.3, f.y);
            acc += streak * (0.28 - fl * 0.06);
        }
    }
    return vec3<f32>(0.55, 0.78, 0.96) * acc;
}

// Overlay 2: Warm floating fireflies / light dust
fn overlay_fireflies(uv: vec2<f32>, aspect: f32, t: f32) -> vec3<f32> {
    var col = vec3<f32>(0.0);
    for (var layer = 0; layer < 2; layer++) {
        let fl = f32(layer);
        let density = 7.0 + fl * 5.0;
        var p = vec2<f32>(uv.x * aspect, uv.y) * density;
        p.y += t * (0.18 + fl * 0.09);
        p.x += sin(t * 0.35 + fl * 2.0) * 0.4;
        let id = floor(p);
        let f = fract(p) - 0.5;
        let h = hash21(id + fl * 41.0);
        if (h > 0.68) {
            let drift = vec2<f32>(
                sin(t * (0.7 + h) + h * 20.0) * 0.28,
                cos(t * (0.6 + h) + h * 15.0) * 0.28
            );
            let d = length(f - drift);
            let pulse = 0.45 + 0.55 * sin(t * (1.5 + h * 2.0) + h * 40.0);
            let glow = exp(-d * 10.5) * pulse * (0.75 - fl * 0.2);
            let tint = mix(vec3<f32>(1.0, 0.84, 0.45), vec3<f32>(0.45, 0.95, 0.85), fract(h * 7.3));
            col += tint * glow;
        }
    }
    return col;
}

// Overlay 3: Slow atmospheric drifting fog
fn overlay_fog(uv: vec2<f32>, aspect: f32, t: f32) -> vec3<f32> {
    let p = vec2<f32>(uv.x * aspect, uv.y) * 2.1;
    let n1 = fbm(p + vec2<f32>(t * 0.055, -t * 0.02));
    let n2 = fbm(p * 1.5 + vec2<f32>(-t * 0.035, t * 0.025) + n1 * 0.6);
    let mist = smoothstep(0.38, 0.88, n2) * smoothstep(0.05, 0.95, uv.y);
    return vec3<f32>(0.52, 0.72, 0.85) * mist * 0.28;
}

// Overlay 4: Ambient twinkling stars / sparkles
fn overlay_stars(uv: vec2<f32>, aspect: f32, t: f32) -> vec3<f32> {
    let p = vec2<f32>(uv.x * aspect, uv.y);
    let s1 = starfield(p + vec2<f32>(t * 0.004, 0.0), t, 18.0);
    let s2 = starfield(p * 1.4 - vec2<f32>(0.0, t * 0.003), t * 1.3, 28.0);
    return vec3<f32>(0.85, 0.93, 1.0) * (s1 * 0.7 + s2 * 0.45);
}

// Scene 0: Aurora Boreal
fn scene_aurora(uv: vec2<f32>, aspect: f32, t: f32) -> vec3<f32> {
    let sky = mix(vec3<f32>(0.02, 0.04, 0.10), vec3<f32>(0.04, 0.11, 0.20), uv.y);
    var col = sky + vec3<f32>(0.82, 0.90, 1.0) * starfield(vec2<f32>(uv.x * aspect, uv.y), t, 26.0) * (1.0 - uv.y * 0.85) * 0.55;

    let p = vec2<f32>(uv.x * aspect, uv.y);
    let wave1 = sin(p.x * 1.6 + t * 0.28) * 0.12 + fbm(vec2<f32>(p.x * 1.3 + t * 0.09, t * 0.05)) * 0.22;
    let band1 = exp(-abs(uv.y - (0.36 + wave1)) * 7.5);
    let wave2 = cos(p.x * 2.1 - t * 0.22) * 0.10 + fbm(vec2<f32>(p.x * 1.8 - t * 0.07, t * 0.04 + 4.0)) * 0.20;
    let band2 = exp(-abs(uv.y - (0.48 + wave2)) * 8.5);

    let curtain = 0.65 + 0.35 * sin(p.x * 9.0 + fbm(p * 2.5 + t * 0.1) * 5.0);
    col += vec3<f32>(0.08, 0.88, 0.68) * band1 * curtain * 0.62;
    col += vec3<f32>(0.38, 0.34, 0.92) * band2 * curtain * 0.48;
    col += vec3<f32>(0.10, 0.55, 0.78) * band1 * band2 * 0.5;
    return col;
}

// Scene 1: Olas Oceanicas
fn scene_ocean(uv: vec2<f32>, aspect: f32, t: f32) -> vec3<f32> {
    var col = mix(vec3<f32>(0.02, 0.08, 0.16), vec3<f32>(0.03, 0.18, 0.28), uv.y);
    let p = vec2<f32>(uv.x * aspect, uv.y);
    for (var i = 0; i < 5; i++) {
        let fi = f32(i);
        let y_base = 0.28 + fi * 0.14;
        let w = sin(p.x * (1.8 + fi * 0.45) + t * (0.35 + fi * 0.08) + fi * 1.7) * 0.045
              + sin(p.x * (3.1 - fi * 0.2) - t * 0.25 + fi) * 0.02;
        let dist = uv.y - (y_base + w);
        let fill = smoothstep(0.012, -0.012, -dist);
        let crest = exp(-abs(dist) * 48.0);
        let layer_col = mix(vec3<f32>(0.03, 0.15, 0.26), vec3<f32>(0.07, 0.38, 0.48), fi / 4.5);
        col = mix(col, layer_col, fill * 0.65);
        col += vec3<f32>(0.32, 0.88, 0.92) * crest * (0.28 + fi * 0.06);
    }
    return col;
}

// Scene 2: Niebla Nocturna (Vanta-style FBM)
fn scene_nebula_fog(uv: vec2<f32>, aspect: f32, t: f32) -> vec3<f32> {
    let p = vec2<f32>(uv.x * aspect, uv.y) * 1.65;
    let q = vec2<f32>(
        fbm(p + vec2<f32>(t * 0.06, t * 0.03)),
        fbm(p + vec2<f32>(-t * 0.04, t * 0.05) + vec2<f32>(5.2, 1.3))
    );
    let f = fbm(p + q * 1.8 + vec2<f32>(t * 0.03, -t * 0.02));

    let c1 = vec3<f32>(0.04, 0.07, 0.13);
    let c2 = vec3<f32>(0.07, 0.25, 0.34);
    let c3 = vec3<f32>(0.17, 0.56, 0.58);
    let c4 = vec3<f32>(0.22, 0.20, 0.45);

    var col = mix(c1, c2, smoothstep(0.18, 0.62, f));
    col = mix(col, c3, smoothstep(0.48, 0.88, q.x) * 0.55);
    col = mix(col, c4, smoothstep(0.45, 0.85, q.y) * 0.45);
    return col;
}

// Scene 3: Nebulosa Cosmica
fn scene_cosmic(uv: vec2<f32>, aspect: f32, t: f32) -> vec3<f32> {
    let p = vec2<f32>((uv.x - 0.5) * aspect, uv.y - 0.5);
    let n1 = fbm(p * 2.2 + vec2<f32>(t * 0.04, -t * 0.025));
    let n2 = fbm(p * 3.4 - vec2<f32>(t * 0.03, t * 0.02) + n1 * 1.1);

    var col = vec3<f32>(0.015, 0.018, 0.045);
    col += vec3<f32>(0.34, 0.14, 0.58) * smoothstep(0.32, 0.85, n1) * 0.65;
    col += vec3<f32>(0.08, 0.46, 0.68) * smoothstep(0.38, 0.88, n2) * 0.60;
    col += vec3<f32>(0.80, 0.36, 0.62) * smoothstep(0.62, 0.95, n1 * n2 * 1.7) * 0.45;
    col += overlay_stars(uv, aspect, t * 0.85) * 0.9;
    return col;
}

// Scene 4: Lluvia Minimalista
fn scene_rain(uv: vec2<f32>, aspect: f32, t: f32) -> vec3<f32> {
    let bg = mix(vec3<f32>(0.04, 0.07, 0.12), vec3<f32>(0.09, 0.16, 0.24), uv.y);
    let mist = overlay_fog(uv, aspect, t * 0.8) * 0.55;
    let rain = overlay_rain(uv, aspect, t);
    let glow = exp(-length(vec2<f32>((uv.x - 0.5) * aspect, uv.y - 0.35)) * 1.8) * vec3<f32>(0.10, 0.25, 0.38);
    return bg + mist + glow + rain;
}

// Scene 5: Bosque de Luciernagas
fn scene_fireflies(uv: vec2<f32>, aspect: f32, t: f32) -> vec3<f32> {
    var col = mix(vec3<f32>(0.02, 0.06, 0.09), vec3<f32>(0.05, 0.16, 0.16), uv.y);
    let p = vec2<f32>(uv.x * aspect, uv.y);
    let hill1 = 0.72 + sin(p.x * 1.4 + 0.5) * 0.05 + sin(p.x * 3.1) * 0.02;
    let hill2 = 0.82 + cos(p.x * 1.9 + 2.0) * 0.04;
    col = mix(col, vec3<f32>(0.02, 0.09, 0.09), smoothstep(hill1 - 0.01, hill1 + 0.01, uv.y));
    col = mix(col, vec3<f32>(0.01, 0.05, 0.06), smoothstep(hill2 - 0.01, hill2 + 0.01, uv.y));
    col += overlay_fog(uv, aspect, t * 0.6) * 0.35;
    col += overlay_fireflies(uv, aspect, t) * 1.15;
    return col;
}

// Scene 6: Respiracion Zen (ultra-low GPU gradient mesh)
fn scene_zen(uv: vec2<f32>, aspect: f32, t: f32) -> vec3<f32> {
    let p = vec2<f32>(uv.x * aspect, uv.y);
    let c1 = vec2<f32>(aspect * (0.3 + 0.18 * sin(t * 0.22)), 0.38 + 0.15 * cos(t * 0.18));
    let c2 = vec2<f32>(aspect * (0.72 + 0.16 * cos(t * 0.19)), 0.62 + 0.16 * sin(t * 0.24));
    let c3 = vec2<f32>(aspect * (0.5 + 0.22 * sin(t * 0.15 + 2.1)), 0.5 + 0.2 * cos(t * 0.17 + 1.0));

    let w1 = exp(-length(p - c1) * 1.7);
    let w2 = exp(-length(p - c2) * 1.7);
    let w3 = exp(-length(p - c3) * 1.9);

    var col = vec3<f32>(0.035, 0.06, 0.11);
    col += vec3<f32>(0.08, 0.48, 0.52) * w1 * 0.85;
    col += vec3<f32>(0.22, 0.24, 0.58) * w2 * 0.80;
    col += vec3<f32>(0.10, 0.32, 0.55) * w3 * 0.65;
    return col;
}

// Scene 7: Dunas de Atardecer
fn scene_dunes(uv: vec2<f32>, aspect: f32, t: f32) -> vec3<f32> {
    var col = mix(vec3<f32>(0.11, 0.07, 0.18), vec3<f32>(0.42, 0.20, 0.26), smoothstep(0.0, 0.72, uv.y));
    let sun = exp(-length(vec2<f32>((uv.x - 0.5) * aspect, uv.y - 0.36)) * 3.4);
    col += vec3<f32>(0.95, 0.56, 0.36) * sun * 0.55;

    let p = vec2<f32>(uv.x * aspect, uv.y);
    for (var i = 0; i < 4; i++) {
        let fi = f32(i);
        let h = 0.52 + fi * 0.12 + sin(p.x * (1.2 + fi * 0.4) + t * (0.14 + fi * 0.04) + fi * 2.1) * 0.045;
        let dune_col = mix(vec3<f32>(0.24, 0.12, 0.22), vec3<f32>(0.07, 0.04, 0.10), fi / 3.2);
        col = mix(col, dune_col, smoothstep(h - 0.008, h + 0.008, uv.y));
    }
    return col;
}

@fragment
fn fs_main(in: VsOut) -> @location(0) vec4<f32> {
    let aspect = u.width / max(u.height, 1.0);
    let t = u.time * u.speed;
    var col = vec3<f32>(0.03, 0.05, 0.09);

    if (u.has_image == 1u) {
        // Aspect-fill (cover) UV mapping so images never stretch
        var uv = in.uv;
        if (aspect > u.img_aspect) {
            let scale = u.img_aspect / aspect;
            uv.y = (uv.y - 0.5) * scale + 0.5;
        } else {
            let scale = aspect / max(u.img_aspect, 0.01);
            uv.x = (uv.x - 0.5) * scale + 0.5;
        }
        col = textureSample(img_tex, img_sampler, uv).rgb;

        if (u.overlay_id == 1u) {
            col += overlay_rain(in.uv, aspect, t);
        } else if (u.overlay_id == 2u) {
            col += overlay_fireflies(in.uv, aspect, t);
        } else if (u.overlay_id == 3u) {
            col += overlay_fog(in.uv, aspect, t);
        } else if (u.overlay_id == 4u) {
            col += overlay_stars(in.uv, aspect, t);
        }
    } else {
        switch u.scene_id {
            case 0u: { col = scene_aurora(in.uv, aspect, t); }
            case 1u: { col = scene_ocean(in.uv, aspect, t); }
            case 2u: { col = scene_nebula_fog(in.uv, aspect, t); }
            case 3u: { col = scene_cosmic(in.uv, aspect, t); }
            case 4u: { col = scene_rain(in.uv, aspect, t); }
            case 5u: { col = scene_fireflies(in.uv, aspect, t); }
            case 6u: { col = scene_zen(in.uv, aspect, t); }
            default: { col = scene_dunes(in.uv, aspect, t); }
        }
    }

    return vec4<f32>(clamp(col, vec3<f32>(0.0), vec3<f32>(1.0)), 1.0);
}
