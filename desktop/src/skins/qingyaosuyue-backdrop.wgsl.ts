/**
 * 「青瑶素月」4 层动态背景 WGSL 着色器（Stage 0 Spike 1 真机验证通过）。
 *
 * 约束：
 * - 读取 `struct Uniforms { u_time: f32 }`，不读取 `nsh.time`
 * - 所有运动周期均整除主周期 T = 120.0s（无缝回卷）
 * - u_time = 0.0 时即呈构图完整的静止首帧
 * - 避免 `vec2f + f32` 与零底数 `pow`，兼容严格 Naga / D3D12 HLSL 编译
 */
export const QINGYAOSUYUE_BACKDROP_WGSL = /* wgsl */ `
struct Uniforms {
  u_time: f32,
};

const PI: f32 = 3.14159265359;
const TAU: f32 = 6.28318530718;
const PERIOD: f32 = 120.0;

fn hash21(p: vec2f) -> f32 {
  var q = fract(p * vec2f(123.34, 456.21));
  q += vec2f(dot(q, q + vec2f(45.32, 45.32)));
  return fract(q.x * q.y);
}

fn paper_grain(px: vec2f) -> f32 {
  let n = hash21(floor(px * 0.5));
  return (n - 0.5) * 0.012;
}

fn soft_blob(p: vec2f, center: vec2f, radii: vec2f, angle: f32) -> f32 {
  let d = p - center;
  let ca = cos(angle);
  let sa = sin(angle);
  let r = vec2f(
    d.x * ca - d.y * sa,
    d.x * sa + d.y * ca
  ) / max(radii, vec2f(0.001, 0.001));
  return exp(-dot(r, r));
}

fn ribbon_layer(
  p: vec2f,
  base_y: f32,
  slope: f32,
  amp1: f32,
  amp2: f32,
  freq1: f32,
  freq2: f32,
  phase1: f32,
  phase2: f32,
  half_width: f32
) -> vec2f {
  let center_y =
    base_y +
    slope * p.x +
    amp1 * sin(p.x * freq1 + phase1) +
    amp2 * sin(p.x * freq2 + phase2);
  let dist = abs(p.y - center_y);
  let dn = dist / half_width;
  let body = exp(-(dn * dn) * 2.2);
  let edge_dist = abs(dist - half_width * 0.62);
  let en = edge_dist / (half_width * 0.19);
  let gold_edge = exp(-(en * en) * 3.0);
  return vec2f(body, gold_edge);
}

fn shade(uv: vec2f) -> vec4f {
  let size = max(nsh.size, vec2f(1.0, 1.0));
  let aspect = size.x / size.y;
  let p = vec2f((uv.x - 0.5) * aspect, uv.y - 0.5);
  let w = TAU * (uniforms.u_time / PERIOD);

  // 第 1 层：底色层（月白 #F6F9F8 → 淡青 #E7F0EE → 青瑶雾 #CFE0DD / #A8C0BE）
  let c_moon = vec3f(0.9647, 0.9765, 0.9725);
  let c_pale = vec3f(0.9059, 0.9412, 0.9333);
  let c_mist = vec3f(0.8118, 0.8784, 0.8667);
  let c_jade = vec3f(0.6588, 0.7529, 0.7451);
  let c_deep_jade = vec3f(0.4784, 0.5804, 0.5765);
  let c_gold = vec3f(0.7373, 0.6078, 0.4235);
  let c_gold_light = vec3f(0.8980, 0.8196, 0.6588);
  let c_silk = vec3f(0.9843, 0.9922, 0.9882);

  let diag = clamp(uv.x * 0.35 + uv.y * 0.75, 0.0, 1.0);
  var col = mix(c_moon, c_pale, smoothstep(0.0, 0.45, diag));
  col = mix(col, c_mist, smoothstep(0.32, 0.85, diag));
  col = mix(col, c_jade, smoothstep(0.62, 1.15, uv.y * 0.92 + (1.0 - uv.x) * 0.25));

  let sw_center = vec2f(-0.34 * aspect, 0.40);
  let sw_wash = soft_blob(p, sw_center, vec2f(0.68 * aspect, 0.44), -0.18);
  col = mix(col, c_jade, sw_wash * 0.38);

  // 右上暖月晕
  let moon_center = vec2f(0.34 * aspect, -0.27);
  let moon_d = length(p - moon_center);
  let warm_halo = exp(-moon_d * moon_d * 5.2);
  let warm_core = exp(-moon_d * moon_d * 22.0);
  col = mix(col, vec3f(0.988, 0.976, 0.945), warm_halo * 0.52);
  col = mix(col, vec3f(1.0, 0.992, 0.968), warm_core * 0.46);

  col += vec3f(paper_grain(uv * size));

  // 第 2 层：青瑶水墨雾气（6 组，周期 20/24/30/40s）
  let m0_c = vec2f((-0.28 + 0.07 * sin(w * 3.0)) * aspect, 0.18 + 0.04 * cos(w * 3.0));
  let m0 = soft_blob(p, m0_c, vec2f(0.46, 0.22), 0.15 + 0.08 * sin(w * 3.0));
  col = mix(col, c_jade, m0 * 0.28);

  let m1_c = vec2f((0.08 + 0.06 * cos(w * 4.0 + 0.8)) * aspect, 0.30 + 0.03 * sin(w * 4.0 + 0.8));
  let m1 = soft_blob(p, m1_c, vec2f(0.52, 0.20), -0.10);
  col = mix(col, c_deep_jade, m1 * 0.16);

  let m2_c = vec2f((0.30 + 0.05 * sin(w * 5.0 + 2.1)) * aspect, 0.12 + 0.04 * cos(w * 5.0 + 2.1));
  let m2 = soft_blob(p, m2_c, vec2f(0.40, 0.18), 0.22);
  col = mix(col, c_mist, m2 * 0.30);

  let m3_c = vec2f((-0.18 + 0.06 * cos(w * 6.0 + 1.4)) * aspect, -0.22 + 0.03 * sin(w * 6.0 + 1.4));
  let m3 = soft_blob(p, m3_c, vec2f(0.48, 0.16), -0.08);
  col = mix(col, c_silk, m3 * 0.24);

  let m4_c = vec2f((0.12 + 0.08 * sin(w * 5.0 + 4.0)) * aspect, -0.06 + 0.04 * sin(w * 5.0 + 4.0));
  let m4 = soft_blob(p, m4_c, vec2f(0.36, 0.15), 0.12);
  col = mix(col, c_jade, m4 * 0.18);

  let m5_c = vec2f((-0.40 + 0.05 * cos(w * 4.0 + 3.2)) * aspect, 0.02 + 0.05 * sin(w * 4.0 + 3.2));
  let m5 = soft_blob(p, m5_c, vec2f(0.34, 0.22), -0.26);
  col = mix(col, c_deep_jade, m5 * 0.13);

  // 第 3 层：素月金轮（呼吸周期 24s -> 5x）
  let breath = 0.5 + 0.5 * sin(w * 5.0);
  let moon_r = 0.215;
  let outer_r = moon_r + 0.038;
  let rel = p - moon_center;
  var ang: f32 = 0.0;
  if (moon_d > 0.0001) {
    ang = atan2(rel.y, rel.x);
  }

  let disc_mask = 1.0 - smoothstep(moon_r - 0.008, moon_r + 0.004, moon_d);
  let disc_grad = smoothstep(-moon_r, moon_r, rel.x * 0.5 - rel.y * 0.85);
  col = mix(col, mix(vec3f(0.955, 0.968, 0.960), vec3f(0.998, 0.992, 0.965), disc_grad), disc_mask * 0.50);

  let ring_dist = abs(moon_d - moon_r);
  let rln = ring_dist / 0.0028;
  let ring_line = exp(-(rln * rln) * 1.8);
  let arc_fade = 0.35 + 0.65 * (0.5 + 0.5 * cos(ang + 0.75 + 0.18 * sin(w * 5.0)));
  let ring_alpha = ring_line * arc_fade * (0.28 + 0.22 * breath);
  col = mix(col, mix(c_gold, c_gold_light, breath * 0.45), ring_alpha);

  let outer_dist = abs(moon_d - outer_r);
  let oln = outer_dist / 0.0018;
  let outer_line = exp(-(oln * oln) * 2.0);
  let outer_arc = smoothstep(-0.2, 0.85, sin(ang - 1.1));
  col = mix(col, c_gold_light, outer_line * outer_arc * (0.14 + 0.12 * breath));

  // 第 4a 层：3 条流云丝带（主/次谐波均严格整除 120s：20/40/30/60s）
  let r0 = ribbon_layer(p, 0.16, -0.14, 0.048, 0.020, 3.1, 6.2, w * 6.0 + 0.4, -w * 3.0 + 1.1, 0.024);
  col = mix(col, c_silk, r0.x * 0.42);
  col = mix(col, c_gold, r0.y * 0.26);

  let r1 = ribbon_layer(p, 0.26, -0.09, 0.036, 0.015, 2.6, 5.4, -w * 4.0 + 1.8, w * 2.0 + 0.4, 0.018);
  col = mix(col, c_silk, r1.x * 0.32);
  col = mix(col, c_gold_light, r1.y * 0.30);

  let r2 = ribbon_layer(p, -0.02, -0.18, 0.030, 0.012, 3.8, 7.1, w * 3.0 + 3.1, -w * 2.0 + 1.3, 0.014);
  col = mix(col, c_silk, r2.x * 0.24);
  col = mix(col, c_gold, r2.y * 0.18);

  // 第 4b 层：32 颗浮游金箔星尘（闪烁 6/10/12s，漂移 30/40/60s）
  var dust_acc = vec3f(0.0);
  var dust_a = 0.0;
  for (var i: i32 = 0; i < 32; i = i + 1) {
    let fi = f32(i);
    let seed = vec2f(fi * 17.31 + 1.7, fi * 29.13 + 4.3);
    let hx = hash21(seed);
    let hy = hash21(seed + vec2f(11.1, 7.7));
    let hs = hash21(seed + vec2f(3.3, 19.7));

    var drift_mult: f32 = 2.0;
    let dm = i % 3;
    if (dm == 1) { drift_mult = 3.0; }
    else if (dm == 2) { drift_mult = 4.0; }

    var tw_mult: f32 = 10.0;
    let tm = (i + 1) % 3;
    if (tm == 1) { tw_mult = 12.0; }
    else if (tm == 2) { tw_mult = 20.0; }

    let bx = (hx - 0.5) * 0.94 * aspect;
    let by = (hy - 0.5) * 0.88;
    let orbit_x = 0.035 * sin(w * drift_mult + hx * TAU);
    let orbit_y = 0.028 * cos(w * drift_mult + hy * TAU);
    let pos = vec2f(bx + orbit_x, by + orbit_y);

    let d = length(p - pos);
    let rad = mix(0.0022, 0.0050, hs);
    let cn = d / rad;
    let hn = d / (rad * 3.4);
    let core = exp(-(cn * cn) * 2.4);
    let halo = exp(-(hn * hn) * 1.6);
    let tw_base = max(0.5 + 0.5 * sin(w * tw_mult + hs * TAU), 0.0001);
    let tw = 0.25 + 0.75 * pow(tw_base, 1.6);
    let contrib = (core * 0.75 + halo * 0.28) * tw;
    dust_acc += mix(c_gold, c_gold_light, hs * 0.65) * contrib;
    dust_a += contrib;
  }
  let dust_mix = clamp(dust_a * 0.68, 0.0, 0.88);
  let dust_col = dust_acc / max(dust_a, 0.0001);
  col = mix(col, dust_col, dust_mix);

  return vec4f(clamp(col, vec3f(0.0), vec3f(1.0)), 1.0);
}
`;

/** Static CSS gradient fallback used when `!shadersAvailable()` or after `<Shader onError>`. */
export const QINGYAOSUYUE_STATIC_GRADIENT =
  "radial-gradient(circle at 84% 20%, rgba(255, 252, 240, 0.88) 0%, rgba(246, 249, 248, 0.60) 24%, rgba(231, 240, 238, 0.0) 56%), linear-gradient(145deg, #F6F9F8 0%, #E7F0EE 46%, #CFE0DD 82%, #A8C0BE 100%)";
