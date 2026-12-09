//! The same instructions with threaded dispatch: each handler ends with a call of the next handler, which LLVM
//! compiles to a jump (sibling call). Stable Rust has no guaranteed tail call, so this is a measurement, not a design.

use crate::vm::{F32, Kernel, Op, js_max, js_min, js_pow, js_round, to_int32};

type H = fn(*const I, *mut f64, &Ctx, *const I) -> f64;

#[derive(Clone, Copy)]
pub struct I {
    h: H,
    op: Op,
}

pub struct Ctx {
    pub arrays: Vec<F32>,
    code: Vec<Vec<I>>,
    consts: Vec<Vec<(u16, f64)>>,
    frames: Vec<usize>,
}

macro_rules! r {
    ($regs:expr, $i:expr) => {
        *$regs.add($i as usize)
    };
}

macro_rules! next {
    ($ip:expr, $regs:expr, $cx:expr, $base:expr) => {{
        let n = $ip.add(1);
        return ((*n).h)(n, $regs, $cx, $base);
    }};
}

macro_rules! jump {
    ($ip:expr, $t:expr, $regs:expr, $cx:expr, $base:expr) => {{
        let n = $base.add($t as usize);
        return ((*n).h)(n, $regs, $cx, $base);
    }};
}

macro_rules! bin {
    ($name:ident, $variant:ident, $e:expr) => {
        fn $name(ip: *const I, regs: *mut f64, cx: &Ctx, base: *const I) -> f64 {
            unsafe {
                let Op::$variant { d, a, b } = (*ip).op else { std::hint::unreachable_unchecked() };
                let f: fn(f64, f64) -> f64 = $e;
                r!(regs, d) = f(r!(regs, a), r!(regs, b));
                next!(ip, regs, cx, base)
            }
        }
    };
}

macro_rules! un {
    ($name:ident, $variant:ident, $e:expr) => {
        fn $name(ip: *const I, regs: *mut f64, cx: &Ctx, base: *const I) -> f64 {
            unsafe {
                let Op::$variant { d, a } = (*ip).op else { std::hint::unreachable_unchecked() };
                let f: fn(f64) -> f64 = $e;
                r!(regs, d) = f(r!(regs, a));
                next!(ip, regs, cx, base)
            }
        }
    };
}

bin!(h_add, Add, |a, b| a + b);
bin!(h_sub, Sub, |a, b| a - b);
bin!(h_mul, Mul, |a, b| a * b);
bin!(h_div, Div, |a, b| a / b);
bin!(h_min, Min, js_min);
bin!(h_max, Max, js_max);
bin!(h_atan2, Atan2, |a, b| a.atan2(b));
bin!(h_hypot, Hypot, |a, b| a.hypot(b));
bin!(h_pow, Pow, js_pow);
bin!(h_and, And, |a, b| (to_int32(a) & to_int32(b)) as f64);
bin!(h_or, Or, |a, b| (to_int32(a) | to_int32(b)) as f64);
bin!(h_shl, Shl, |a, b| to_int32(a).wrapping_shl(to_int32(b) as u32 & 31) as f64);
un!(h_mov, Mov, |a| a);
un!(h_neg, Neg, |a| -a);
un!(h_abs, Abs, |a| a.abs());
un!(h_sqrt, Sqrt, |a| a.sqrt());
un!(h_sin, Sin, |a| a.sin());
un!(h_exp, Exp, |a| a.exp());
un!(h_floor, Floor, |a| a.floor());
un!(h_round, Round, js_round);
un!(h_int32, ToInt32, |a| to_int32(a) as f64);

#[inline(always)]
fn index(i: f64, len: usize) -> Option<usize> {
    let n = i as usize;
    if n as f64 == i && n < len { Some(n) } else { None }
}

fn h_load(ip: *const I, regs: *mut f64, cx: &Ctx, base: *const I) -> f64 {
    unsafe {
        let Op::Load { d, arr, i, dflt } = (*ip).op else { std::hint::unreachable_unchecked() };
        let a = *cx.arrays.get_unchecked(arr as usize);
        r!(regs, d) = match index(r!(regs, i), a.len) {
            Some(n) => *a.ptr.add(n) as f64,
            None => r!(regs, dflt),
        };
        next!(ip, regs, cx, base)
    }
}

fn h_store(ip: *const I, regs: *mut f64, cx: &Ctx, base: *const I) -> f64 {
    unsafe {
        let Op::Store { arr, i, v } = (*ip).op else { std::hint::unreachable_unchecked() };
        let a = *cx.arrays.get_unchecked(arr as usize);
        if let Some(n) = index(r!(regs, i), a.len) {
            *a.ptr.add(n) = r!(regs, v) as f32;
        }
        next!(ip, regs, cx, base)
    }
}

fn h_loadi(ip: *const I, regs: *mut f64, cx: &Ctx, base: *const I) -> f64 {
    unsafe {
        let Op::LoadI { d, arr, i, dflt } = (*ip).op else { std::hint::unreachable_unchecked() };
        let a = *cx.arrays.get_unchecked(arr as usize);
        let n = r!(regs, i) as i64 as u64 as usize;
        r!(regs, d) = if n < a.len { *a.ptr.add(n) as f64 } else { r!(regs, dflt) };
        next!(ip, regs, cx, base)
    }
}

fn h_storei(ip: *const I, regs: *mut f64, cx: &Ctx, base: *const I) -> f64 {
    unsafe {
        let Op::StoreI { arr, i, v } = (*ip).op else { std::hint::unreachable_unchecked() };
        let a = *cx.arrays.get_unchecked(arr as usize);
        let n = r!(regs, i) as i64 as u64 as usize;
        if n < a.len {
            *a.ptr.add(n) = r!(regs, v) as f32;
        }
        next!(ip, regs, cx, base)
    }
}

fn h_fill(ip: *const I, regs: *mut f64, cx: &Ctx, base: *const I) -> f64 {
    unsafe {
        let Op::Fill { arr, v } = (*ip).op else { std::hint::unreachable_unchecked() };
        let a = *cx.arrays.get_unchecked(arr as usize);
        std::slice::from_raw_parts_mut(a.ptr, a.len).fill(r!(regs, v) as f32);
        next!(ip, regs, cx, base)
    }
}

fn h_jmp(ip: *const I, regs: *mut f64, cx: &Ctx, base: *const I) -> f64 {
    unsafe {
        let Op::Jmp { t } = (*ip).op else { std::hint::unreachable_unchecked() };
        jump!(ip, t, regs, cx, base)
    }
}

fn h_jnlt(ip: *const I, regs: *mut f64, cx: &Ctx, base: *const I) -> f64 {
    unsafe {
        let Op::JNotLt { a, b, t } = (*ip).op else { std::hint::unreachable_unchecked() };
        if !(r!(regs, a) < r!(regs, b)) {
            jump!(ip, t, regs, cx, base)
        }
        next!(ip, regs, cx, base)
    }
}

fn h_jfalse(ip: *const I, regs: *mut f64, cx: &Ctx, base: *const I) -> f64 {
    unsafe {
        let Op::JFalse { a, t } = (*ip).op else { std::hint::unreachable_unchecked() };
        let v = r!(regs, a);
        if v == 0.0 || v.is_nan() {
            jump!(ip, t, regs, cx, base)
        }
        next!(ip, regs, cx, base)
    }
}

fn h_inclt(ip: *const I, regs: *mut f64, cx: &Ctx, base: *const I) -> f64 {
    unsafe {
        let Op::IncLt { i, lim, t } = (*ip).op else { std::hint::unreachable_unchecked() };
        let n = r!(regs, i) + 1.0;
        r!(regs, i) = n;
        if n < r!(regs, lim) {
            jump!(ip, t, regs, cx, base)
        }
        next!(ip, regs, cx, base)
    }
}

fn h_call(ip: *const I, regs: *mut f64, cx: &Ctx, base: *const I) -> f64 {
    unsafe {
        let Op::Call { f, args, argc, d } = (*ip).op else { std::hint::unreachable_unchecked() };
        let callee = regs.add(FRAME_STRIDE);
        for n in 0..argc as usize {
            *callee.add(n) = r!(regs, args as usize + n);
        }
        r!(regs, d) = cx.run(f as usize, callee);
        next!(ip, regs, cx, base)
    }
}

fn h_ret(ip: *const I, regs: *mut f64, _cx: &Ctx, _base: *const I) -> f64 {
    unsafe {
        let Op::Ret { a } = (*ip).op else { std::hint::unreachable_unchecked() };
        r!(regs, a)
    }
}

const FRAME_STRIDE: usize = 512;


fn handler(op: &Op) -> H {
    match op {
        Op::Mov { .. } => h_mov,
        Op::Add { .. } => h_add,
        Op::Sub { .. } => h_sub,
        Op::Mul { .. } => h_mul,
        Op::Div { .. } => h_div,
        Op::Neg { .. } => h_neg,
        Op::Min { .. } => h_min,
        Op::Max { .. } => h_max,
        Op::Abs { .. } => h_abs,
        Op::Sqrt { .. } => h_sqrt,
        Op::Sin { .. } => h_sin,
        Op::Exp { .. } => h_exp,
        Op::Floor { .. } => h_floor,
        Op::Round { .. } => h_round,
        Op::Atan2 { .. } => h_atan2,
        Op::Hypot { .. } => h_hypot,
        Op::Pow { .. } => h_pow,
        Op::ToInt32 { .. } => h_int32,
        Op::And { .. } => h_and,
        Op::Or { .. } => h_or,
        Op::Shl { .. } => h_shl,
        Op::Load { .. } => h_load,
        Op::Store { .. } => h_store,
        Op::LoadI { .. } => h_loadi,
        Op::StoreI { .. } => h_storei,
        Op::Fill { .. } => h_fill,
        Op::Jmp { .. } => h_jmp,
        Op::JNotLt { .. } => h_jnlt,
        Op::JFalse { .. } => h_jfalse,
        Op::IncLt { .. } => h_inclt,
        Op::Call { .. } => h_call,
        Op::Ret { .. } => h_ret,
    }
}

impl Ctx {
    pub fn new(kernels: &[Kernel], arrays: Vec<F32>) -> Self {
        let code = kernels.iter().map(|k| k.ops.iter().map(|op| I { h: handler(op), op: *op }).collect()).collect();
        let consts = kernels.iter().map(|k| k.consts.clone()).collect();
        let frames = kernels.iter().map(|k| k.frame).collect();
        for k in kernels {
            assert!(k.frame < FRAME_STRIDE);
        }
        Ctx { arrays, code, consts, frames }
    }

    fn run(&self, f: usize, regs: *mut f64) -> f64 {
        unsafe {
            for (r, v) in self.consts.get_unchecked(f) {
                *regs.add(*r as usize) = *v;
            }
            let code = self.code.get_unchecked(f);
            let ip = code.as_ptr();
            ((*ip).h)(ip, regs, self, ip)
        }
    }

    pub fn call(&self, f: usize, args: &[f64], stack: &mut [f64]) -> f64 {
        let _ = self.frames.len();
        stack[..args.len()].copy_from_slice(args);
        self.run(f, stack.as_mut_ptr())
    }
}
