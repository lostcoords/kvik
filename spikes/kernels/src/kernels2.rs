//! The kernels lowered by a simple optimizing compiler: integer-proven indexes (LoadI/StoreI), counted loops with a
//! fused back edge (IncLt), loop-invariant limits computed once, and small leaf kernels (rgb, distanceTo) inlined.

use crate::build::{B, R};
use crate::kernels::{DIVERGENCE, Env, FROM, PRESSURE, TO, U, U0, V, V0};
use crate::vm::Kernel;

/// `for (let i = start; i < lim; i++) body(i)` with `lim` invariant.
fn count(b: &mut B, start: R, lim: R, body: impl FnOnce(&mut B, R)) {
    let i = b.reg();
    b.mov(i, start);
    let top = b.label();
    let end = b.label();
    b.jnlt(i, lim, &end);
    b.place(&top);
    body(b, i);
    b.inclt(i, lim, &top);
    b.place(&end);
}

pub fn all(e: &Env) -> Vec<Kernel> {
    vec![project(e), advect(e), placeholder("rgb"), placeholder("distanceTo"), plasma(e), torus(e)]
}

fn placeholder(name: &'static str) -> Kernel {
    let mut b = B::new(name, 0);
    let z = b.k(0.0);
    b.ret(z);
    b.finish()
}

fn project(e: &Env) -> Kernel {
    let mut b = B::new("project", 0);
    let width = b.var(e.width);
    let height = b.var(e.height);
    let passes = b.var(14.0);
    let drag = b.var(0.9985);
    let zero = b.k(0.0);
    let one = b.k(1.0);
    let half = b.k(0.5);
    let neg_half = b.k(-0.5);
    let quarter = b.k(0.25);
    let hl = b.sub(height, one);
    let wl = b.sub(width, one);

    count(&mut b, one, hl, |b, y| {
        count(b, one, wl, |b, x| {
            let yw = b.mul(y, width);
            let at = b.add(x, yw);
            let i1 = b.add(at, one);
            let a = b.loadi(U, i1, zero);
            let i2 = b.sub(at, one);
            let c = b.loadi(U, i2, zero);
            let s = b.sub(a, c);
            let i3 = b.add(at, width);
            let d = b.loadi(V, i3, zero);
            let s = b.add(s, d);
            let i4 = b.sub(at, width);
            let f = b.loadi(V, i4, zero);
            let s = b.sub(s, f);
            let r = b.mul(neg_half, s);
            b.storei(DIVERGENCE, at, r);
        });
    });
    b.fill(PRESSURE, zero);
    count(&mut b, zero, passes, |b, _| {
        count(b, one, hl, |b, y| {
            count(b, one, wl, |b, x| {
                let yw = b.mul(y, width);
                let at = b.add(x, yw);
                let s = b.loadi(DIVERGENCE, at, zero);
                let i = b.sub(at, one);
                let t = b.loadi(PRESSURE, i, zero);
                let s = b.add(s, t);
                let i = b.add(at, one);
                let t = b.loadi(PRESSURE, i, zero);
                let s = b.add(s, t);
                let i = b.sub(at, width);
                let t = b.loadi(PRESSURE, i, zero);
                let s = b.add(s, t);
                let i = b.add(at, width);
                let t = b.loadi(PRESSURE, i, zero);
                let s = b.add(s, t);
                let r = b.mul(s, quarter);
                b.storei(PRESSURE, at, r);
            });
        });
    });
    count(&mut b, one, hl, |b, y| {
        count(b, one, wl, |b, x| {
            let yw = b.mul(y, width);
            let at = b.add(x, yw);
            let uu = b.loadi(U, at, zero);
            let i = b.add(at, one);
            let p1 = b.loadi(PRESSURE, i, zero);
            let i = b.sub(at, one);
            let p2 = b.loadi(PRESSURE, i, zero);
            let dp = b.sub(p1, p2);
            let h = b.mul(half, dp);
            let n = b.sub(uu, h);
            let r = b.mul(n, drag);
            b.storei(U, at, r);
            let vv = b.loadi(V, at, zero);
            let i = b.add(at, width);
            let p1 = b.loadi(PRESSURE, i, zero);
            let i = b.sub(at, width);
            let p2 = b.loadi(PRESSURE, i, zero);
            let dp = b.sub(p1, p2);
            let h = b.mul(half, dp);
            let n = b.sub(vv, h);
            let r = b.mul(n, drag);
            b.storei(V, at, r);
        });
    });
    let undefined = b.k(f64::NAN);
    b.ret(undefined);
    b.finish()
}

fn advect(e: &Env) -> Kernel {
    let mut b = B::new("advect", 2);
    let step = b.param(0);
    let keep = b.param(1);
    let width = b.var(e.width);
    let height = b.var(e.height);
    let zero = b.k(0.0);
    let one = b.k(1.0);
    let k1001 = b.k(1.001);
    let max_x = b.sub(width, k1001);
    let max_y = b.sub(height, k1001);
    let hl = b.sub(height, one);
    let wl = b.sub(width, one);
    count(&mut b, one, hl, |b, y| {
        count(b, one, wl, |b, x| {
            let yw = b.mul(y, width);
            let at = b.add(x, yw);
            let a = b.loadi(U0, at, zero);
            let m = b.mul(step, a);
            let s = b.sub(x, m);
            let mn = b.min(max_x, s);
            let from_x = b.max(zero, mn);
            let a = b.loadi(V0, at, zero);
            let m = b.mul(step, a);
            let s = b.sub(y, m);
            let mn = b.min(max_y, s);
            let from_y = b.max(zero, mn);
            let left = b.int32(from_x);
            let top = b.int32(from_y);
            let fx = b.sub(from_x, left);
            let fy = b.sub(from_y, top);
            let tw = b.mul(top, width);
            let corner = b.add(left, tw);
            let c0 = b.loadi(FROM, corner, zero);
            let ofx = b.sub(one, fx);
            let t0 = b.mul(c0, ofx);
            let i = b.add(corner, one);
            let c1 = b.loadi(FROM, i, zero);
            let t1 = b.mul(c1, fx);
            let above = b.add(t0, t1);
            let i = b.add(corner, width);
            let c2 = b.loadi(FROM, i, zero);
            let ofx = b.sub(one, fx);
            let t2 = b.mul(c2, ofx);
            let i = b.add(corner, width);
            let i = b.add(i, one);
            let c3 = b.loadi(FROM, i, zero);
            let t3 = b.mul(c3, fx);
            let below = b.add(t2, t3);
            let ofy = b.sub(one, fy);
            let t4 = b.mul(above, ofy);
            let t5 = b.mul(below, fy);
            let s = b.add(t4, t5);
            let r = b.mul(s, keep);
            b.storei(TO, at, r);
        });
    });
    let undefined = b.k(f64::NAN);
    b.ret(undefined);
    b.finish()
}

/// rgb(r, g, b), inlined.
fn rgb(b: &mut B, r: R, g: R, bl: R) -> R {
    let zero = b.k(0.0);
    let one = b.k(1.0);
    let k255 = b.k(255.0);
    let mut ch = |b: &mut B, c: R| {
        let mn = b.min(one, c);
        let mx = b.max(zero, mn);
        let m = b.mul(mx, k255);
        b.round(m)
    };
    let r = ch(b, r);
    let g = ch(b, g);
    let bl = ch(b, bl);
    let k16 = b.k(16.0);
    let k8 = b.k(8.0);
    let r16 = b.shl(r, k16);
    let g8 = b.shl(g, k8);
    let o = b.or(r16, g8);
    b.or(o, bl)
}

struct Turn {
    cos_a: R,
    sin_a: R,
    cos_b: R,
    sin_b: R,
}

/// distanceTo(x, y, z), inlined.
fn distance_to(b: &mut B, t: &Turn, x: R, y: R, z: R) -> R {
    let one = b.k(1.0);
    let k038 = b.k(0.38);
    let k13 = b.k(1.3);
    let t0 = b.mul(y, t.cos_a);
    let t1 = b.mul(z, t.sin_a);
    let y1 = b.sub(t0, t1);
    let t0 = b.mul(y, t.sin_a);
    let t1 = b.mul(z, t.cos_a);
    let z1 = b.add(t0, t1);
    let t0 = b.mul(x, t.cos_b);
    let t1 = b.mul(z1, t.sin_b);
    let x2 = b.add(t0, t1);
    let nx = b.neg(x);
    let t0 = b.mul(nx, t.sin_b);
    let t1 = b.mul(z1, t.cos_b);
    let z2 = b.add(t0, t1);
    let h = b.hypot(x2, z2);
    let ring = b.sub(h, one);
    let h = b.hypot(ring, y1);
    let tube = b.sub(h, k038);
    let f = b.add(y, k13);
    b.min(tube, f)
}

fn plasma(e: &Env) -> Kernel {
    let mut b = B::new("plasma", 3);
    let (x, y, time) = (0, 1, 2);
    let height = b.var(e.height);
    let k6 = b.k(6.0);
    let k5 = b.k(5.0);
    let k13 = b.k(1.3);
    let k4 = b.k(4.0);
    let k07 = b.k(0.7);
    let k09 = b.k(0.9);
    let k05 = b.k(0.5);
    let k9 = b.k(9.0);
    let k2 = b.k(2.0);
    let pi = b.k(std::f64::consts::PI);
    let k21 = b.k(2.1);
    let k42 = b.k(4.2);
    let u = b.div(x, height);
    let v = b.div(y, height);
    let t = b.mul(u, k6);
    let t = b.add(t, time);
    let s1 = b.sin(t);
    let t = b.mul(v, k5);
    let t = b.sub(t, time);
    let t = b.mul(t, k13);
    let s2 = b.sin(t);
    let sum = b.add(s1, s2);
    let t = b.add(u, v);
    let t = b.mul(t, k4);
    let t2 = b.mul(time, k07);
    let t = b.add(t, t2);
    let s3 = b.sin(t);
    let sum = b.add(sum, s3);
    let a = b.sub(u, k09);
    let t = b.mul(time, k05);
    let st = b.sin(t);
    let a = b.sub(a, st);
    let c = b.sub(v, k05);
    let h = b.hypot(a, c);
    let t = b.mul(h, k9);
    let t2 = b.mul(time, k2);
    let t = b.sub(t, t2);
    let s4 = b.sin(t);
    let value = b.add(sum, s4);
    let chan = |b: &mut B, off: Option<R>| {
        let t = b.mul(value, pi);
        let t = match off {
            Some(o) => b.add(t, o),
            None => t,
        };
        let s = b.sin(t);
        let s = b.mul(k05, s);
        b.add(k05, s)
    };
    let r = chan(&mut b, None);
    let g = chan(&mut b, Some(k21));
    let bl = chan(&mut b, Some(k42));
    let o = rgb(&mut b, r, g, bl);
    b.ret(o);
    b.finish()
}

fn torus(e: &Env) -> Kernel {
    let mut b = B::new("torus", 3);
    let (x, y, time) = (0, 1, 2);
    let width = b.var(e.width);
    let height = b.var(e.height);
    let turn = Turn { cos_a: b.var(e.cos_a), sin_a: b.var(e.sin_a), cos_b: b.var(e.cos_b), sin_b: b.var(e.sin_b) };
    let zero = b.k(0.0);
    let one = b.k(1.0);
    let k2 = b.k(2.0);
    let k018 = b.k(0.18);
    let k14 = b.k(1.4);
    let k64 = b.k(64.0);
    let k12 = b.k(12.0);
    let k09 = b.k(0.9);
    let k42 = b.k(4.2);
    let k0002 = b.k(0.002);

    let t = b.div(width, k2);
    let t = b.sub(x, t);
    let u = b.div(t, height);
    let t = b.div(height, k2);
    let t = b.sub(t, y);
    let t = b.div(t, height);
    let v = b.sub(t, k018);
    let h = b.hypot(u, v);
    let length = b.hypot(h, k14);
    let dx = b.div(u, length);
    let dy = b.div(v, length);
    let dz = b.div(k14, length);
    let travelled = b.reg();
    b.mov(travelled, zero);
    let hit = b.reg();
    b.mov(hit, zero);
    let px = b.reg();
    b.mov(px, zero);
    let py = b.reg();
    b.mov(py, zero);
    let pz = b.reg();
    b.mov(pz, zero);

    let step = b.reg();
    b.mov(step, zero);
    let head = b.label();
    let end = b.label();
    b.place(&head);
    b.jnlt(step, k64, &end);
    b.jnlt(travelled, k12, &end);
    let t = b.mul(dx, travelled);
    b.mov(px, t);
    let t = b.mul(dy, travelled);
    let t = b.add(t, k09);
    b.mov(py, t);
    let t = b.mul(dz, travelled);
    let t = b.sub(t, k42);
    b.mov(pz, t);
    let near = distance_to(&mut b, &turn, px, py, pz);
    let miss = b.label();
    b.jnlt(near, k0002, &miss);
    b.mov(hit, one);
    b.jmp(&end);
    b.place(&miss);
    let t = b.add(travelled, near);
    b.mov(travelled, t);
    let t = b.add(step, one);
    b.mov(step, t);
    b.jmp(&head);
    b.place(&end);

    let sky = b.label();
    let lit = b.label();
    b.jfalse(hit, &sky);
    b.jmp(&lit);
    b.place(&sky);
    {
        let k005 = b.k(0.05);
        let k01 = b.k(0.1);
        let k006 = b.k(0.06);
        let k015 = b.k(0.15);
        let k012 = b.k(0.12);
        let k03 = b.k(0.3);
        let t = b.mul(v, k01);
        let r = b.add(k005, t);
        let t = b.mul(v, k015);
        let g = b.add(k006, t);
        let t = b.mul(v, k03);
        let bl = b.add(k012, t);
        let o = rgb(&mut b, r, g, bl);
        b.ret(o);
    }
    b.place(&lit);
    let e_ = b.k(0.002);
    let mut grad = |b: &mut B, which: usize| {
        let base = [px, py, pz];
        let mut p = base;
        let mut m = base;
        p[which] = b.add(base[which], e_);
        m[which] = b.sub(base[which], e_);
        let a = distance_to(b, &turn, p[0], p[1], p[2]);
        let c = distance_to(b, &turn, m[0], m[1], m[2]);
        b.sub(a, c)
    };
    let nx = grad(&mut b, 0);
    let ny = grad(&mut b, 1);
    let nz = grad(&mut b, 2);
    let tiny = b.k(0.000001);
    let h = b.hypot(nx, ny);
    let h = b.hypot(h, nz);
    let n = b.max(tiny, h);
    let lx = b.k(0.6);
    let ly = b.k(0.7);
    let lz = b.k(-0.4);
    let t0 = b.mul(nx, lx);
    let t1 = b.mul(ny, ly);
    let s = b.add(t0, t1);
    let t2 = b.mul(nz, lz);
    let s = b.add(s, t2);
    let s = b.div(s, n);
    let diffuse = b.max(zero, s);
    let k012 = b.k(0.12);
    let nt = b.neg(travelled);
    let t = b.mul(nt, k012);
    let fog = b.exp(t);
    let torus_l = b.label();
    let k129 = b.k(-1.29);
    b.jnlt(py, k129, &torus_l);
    {
        let k15 = b.k(1.5);
        let t = b.mul(px, k15);
        let f1 = b.floor(t);
        let t = b.mul(pz, k15);
        let t = b.add(t, time);
        let f2 = b.floor(t);
        let s = b.add(f1, f2);
        let check = b.and(s, one);
        let pick = b.reg();
        let els = b.label();
        let done = b.label();
        b.jfalse(check, &els);
        let k055 = b.k(0.55);
        b.mov(pick, k055);
        b.jmp(&done);
        b.place(&els);
        let k02 = b.k(0.2);
        b.mov(pick, k02);
        b.place(&done);
        let k04 = b.k(0.4);
        let k06 = b.k(0.6);
        let t = b.mul(diffuse, k06);
        let t = b.add(k04, t);
        let t = b.mul(pick, t);
        let shade = b.mul(t, fog);
        let k085 = b.k(0.85);
        let r = b.mul(shade, k09);
        let g = b.mul(shade, k085);
        let o = rgb(&mut b, r, g, shade);
        b.ret(o);
    }
    b.place(&torus_l);
    let a = b.atan2(pz, px);
    let hue = b.add(a, time);
    let k24 = b.k(24.0);
    let specular = b.pow(diffuse, k24);
    let k05 = b.k(0.5);
    let k008 = b.k(0.08);
    let k21 = b.k(2.1);
    let chan = |b: &mut B, off: Option<R>, base: R| {
        let t = match off {
            Some(o) => b.add(hue, o),
            None => hue,
        };
        let s = b.sin(t);
        let s = b.mul(k05, s);
        let s = b.add(k05, s);
        let s = b.mul(s, diffuse);
        let s = b.add(s, base);
        let s = b.add(s, specular);
        b.mul(s, fog)
    };
    let r = chan(&mut b, None, k008);
    let g = chan(&mut b, Some(k21), k008);
    let bl = chan(&mut b, Some(k42), k012);
    let o = rgb(&mut b, r, g, bl);
    b.ret(o);
    b.finish()
}
