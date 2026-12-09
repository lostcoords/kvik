//! The kernels in plain Rust, with the semantics of the JS: the upper bound of any kernel engine.

use crate::kernels::Env;
use crate::vm::{js_max, js_min, js_pow, js_round, to_int32};

#[inline(always)]
fn ld(a: &[f32], i: f64) -> f64 {
    let n = i as usize;
    if n as f64 == i && n < a.len() { a[n] as f64 } else { 0.0 }
}

#[inline(always)]
fn st(a: &mut [f32], i: f64, v: f64) {
    let n = i as usize;
    if n as f64 == i && n < a.len() {
        a[n] = v as f32;
    }
}

pub struct Fluid {
    pub u: Vec<f32>,
    pub v: Vec<f32>,
    pub u0: Vec<f32>,
    pub v0: Vec<f32>,
    pub red: Vec<f32>,
    pub red0: Vec<f32>,
    pub pressure: Vec<f32>,
    pub divergence: Vec<f32>,
}

pub fn project(e: &Env, f: &mut Fluid) {
    let (w, h) = (e.width, e.height);
    let mut y = 1.0;
    while y < h - 1.0 {
        let mut x = 1.0;
        while x < w - 1.0 {
            let at = x + y * w;
            let r = -0.5 * (ld(&f.u, at + 1.0) - ld(&f.u, at - 1.0) + ld(&f.v, at + w) - ld(&f.v, at - w));
            st(&mut f.divergence, at, r);
            x += 1.0;
        }
        y += 1.0;
    }
    f.pressure.fill(0.0);
    for _ in 0..14 {
        let mut y = 1.0;
        while y < h - 1.0 {
            let mut x = 1.0;
            while x < w - 1.0 {
                let at = x + y * w;
                let p = &f.pressure;
                let r = (ld(&f.divergence, at)
                    + ld(p, at - 1.0)
                    + ld(p, at + 1.0)
                    + ld(p, at - w)
                    + ld(p, at + w))
                    * 0.25;
                st(&mut f.pressure, at, r);
                x += 1.0;
            }
            y += 1.0;
        }
    }
    let mut y = 1.0;
    while y < h - 1.0 {
        let mut x = 1.0;
        while x < w - 1.0 {
            let at = x + y * w;
            let p = &f.pressure;
            let r = (ld(&f.u, at) - 0.5 * (ld(p, at + 1.0) - ld(p, at - 1.0))) * 0.9985;
            st(&mut f.u, at, r);
            let r = (ld(&f.v, at) - 0.5 * (ld(p, at + w) - ld(p, at - w))) * 0.9985;
            st(&mut f.v, at, r);
            x += 1.0;
        }
        y += 1.0;
    }
}

pub fn advect(e: &Env, f: &mut Fluid, step: f64, keep: f64) {
    let (w, h) = (e.width, e.height);
    let max_x = w - 1.001;
    let max_y = h - 1.001;
    let mut y = 1.0;
    while y < h - 1.0 {
        let mut x = 1.0;
        while x < w - 1.0 {
            let at = x + y * w;
            let from_x = js_max(0.0, js_min(max_x, x - step * ld(&f.u0, at)));
            let from_y = js_max(0.0, js_min(max_y, y - step * ld(&f.v0, at)));
            let left = to_int32(from_x) as f64;
            let top = to_int32(from_y) as f64;
            let fx = from_x - left;
            let fy = from_y - top;
            let c = left + top * w;
            let fr = &f.red0;
            let above = ld(fr, c) * (1.0 - fx) + ld(fr, c + 1.0) * fx;
            let below = ld(fr, c + w) * (1.0 - fx) + ld(fr, c + w + 1.0) * fx;
            st(&mut f.red, at, (above * (1.0 - fy) + below * fy) * keep);
            x += 1.0;
        }
        y += 1.0;
    }
}

#[inline(always)]
pub fn rgb(r: f64, g: f64, b: f64) -> i32 {
    let r = js_round(js_max(0.0, js_min(1.0, r)) * 255.0);
    let g = js_round(js_max(0.0, js_min(1.0, g)) * 255.0);
    let b = js_round(js_max(0.0, js_min(1.0, b)) * 255.0);
    to_int32(r).wrapping_shl(16) | to_int32(g).wrapping_shl(8) | to_int32(b)
}

pub fn plasma(e: &Env, x: f64, y: f64, time: f64) -> i32 {
    let u = x / e.height;
    let v = y / e.height;
    let value = (u * 6.0 + time).sin()
        + ((v * 5.0 - time) * 1.3).sin()
        + ((u + v) * 4.0 + time * 0.7).sin()
        + ((u - 0.9 - (time * 0.5).sin()).hypot(v - 0.5) * 9.0 - time * 2.0).sin();
    let pi = std::f64::consts::PI;
    rgb(
        0.5 + 0.5 * (value * pi).sin(),
        0.5 + 0.5 * (value * pi + 2.1).sin(),
        0.5 + 0.5 * (value * pi + 4.2).sin(),
    )
}

#[inline(always)]
fn distance_to(e: &Env, x: f64, y: f64, z: f64) -> f64 {
    let y1 = y * e.cos_a - z * e.sin_a;
    let z1 = y * e.sin_a + z * e.cos_a;
    let x2 = x * e.cos_b + z1 * e.sin_b;
    let z2 = -x * e.sin_b + z1 * e.cos_b;
    let ring = x2.hypot(z2) - 1.0;
    let tube = ring.hypot(y1) - 0.38;
    js_min(tube, y + 1.3)
}

pub fn torus(e: &Env, x: f64, y: f64, time: f64) -> i32 {
    let u = (x - e.width / 2.0) / e.height;
    let v = (e.height / 2.0 - y) / e.height - 0.18;
    let length = u.hypot(v).hypot(1.4);
    let (dx, dy, dz) = (u / length, v / length, 1.4 / length);
    let mut travelled = 0.0;
    let mut hit = false;
    let (mut px, mut py, mut pz) = (0.0, 0.0, 0.0);
    let mut step = 0.0;
    while step < 64.0 && travelled < 12.0 {
        px = dx * travelled;
        py = dy * travelled + 0.9;
        pz = dz * travelled - 4.2;
        let near = distance_to(e, px, py, pz);
        if near < 0.002 {
            hit = true;
            break;
        }
        travelled += near;
        step += 1.0;
    }
    if !hit {
        return rgb(0.05 + v * 0.1, 0.06 + v * 0.15, 0.12 + v * 0.3);
    }
    let k = 0.002;
    let nx = distance_to(e, px + k, py, pz) - distance_to(e, px - k, py, pz);
    let ny = distance_to(e, px, py + k, pz) - distance_to(e, px, py - k, pz);
    let nz = distance_to(e, px, py, pz + k) - distance_to(e, px, py, pz - k);
    let n = js_max(0.000001, nx.hypot(ny).hypot(nz));
    let diffuse = js_max(0.0, (nx * 0.6 + ny * 0.7 + nz * -0.4) / n);
    let fog = (-travelled * 0.12).exp();
    if py < -1.29 {
        let check = to_int32((px * 1.5).floor() + (pz * 1.5 + time).floor()) & 1;
        let shade = (if check != 0 { 0.55 } else { 0.2 }) * (0.4 + diffuse * 0.6) * fog;
        return rgb(shade * 0.9, shade * 0.85, shade);
    }
    let hue = pz.atan2(px) + time;
    let specular = js_pow(diffuse, 24.0);
    rgb(
        ((0.5 + 0.5 * hue.sin()) * diffuse + 0.08 + specular) * fog,
        ((0.5 + 0.5 * (hue + 2.1).sin()) * diffuse + 0.08 + specular) * fog,
        ((0.5 + 0.5 * (hue + 4.2).sin()) * diffuse + 0.12 + specular) * fog,
    )
}
