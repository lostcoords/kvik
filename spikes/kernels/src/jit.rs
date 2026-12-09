//! The kernel ops compiled to machine code by SLJIT (csrc/jit.c), a baseline JIT with registers in memory.

use crate::vm::{F32, Kernel, Op, js_max, js_min, js_pow, js_round, to_int32};

#[repr(C)]
#[derive(Clone, Copy)]
struct KOp {
    kind: u32,
    d: u16,
    a: u16,
    b: u16,
    c: u16,
    t: u32,
    f: *const (),
}

type KFn = unsafe extern "C" fn(*mut f64, *mut F32) -> f64;

unsafe extern "C" {
    fn kjit_compile(ops: *const KOp, n: usize, code: *mut *mut ()) -> Option<KFn>;
    fn kjit2_compile(ops: *const KOp, n: usize, nregs: i32, livein: *const u8, code: *mut *mut ()) -> Option<KFn>;
}

const MIN: u32 = 17;
const MAX: u32 = 18;
const INT32: u32 = 19;
const AND: u32 = 20;
const OR: u32 = 21;
const SHL: u32 = 22;

/// The ops that the tuned JIT runs inline.
fn lower2(op: &Op) -> KOp {
    let k = |kind, d, a, b| KOp { kind, d, a, b, c: 0, t: 0, f: std::ptr::null() };
    match *op {
        Op::Min { d, a, b } => k(MIN, d, a, b),
        Op::Max { d, a, b } => k(MAX, d, a, b),
        Op::ToInt32 { d, a } => k(INT32, d, a, 0),
        Op::And { d, a, b } => k(AND, d, a, b),
        Op::Or { d, a, b } => k(OR, d, a, b),
        Op::Shl { d, a, b } => k(SHL, d, a, b),
        _ => lower(op),
    }
}

const MOV: u32 = 0;
const ADD: u32 = 1;
const SUB: u32 = 2;
const MUL: u32 = 3;
const DIV: u32 = 4;
const NEG: u32 = 5;
const ABS: u32 = 6;
const CALL1: u32 = 7;
const CALL2: u32 = 8;
const LOADI: u32 = 9;
const STOREI: u32 = 10;
const FILL: u32 = 11;
const JMP: u32 = 12;
const JNOTLT: u32 = 13;
const JFALSE: u32 = 14;
const INCLT: u32 = 15;
const RET: u32 = 16;

extern "C" fn h_min(a: f64, b: f64) -> f64 { js_min(a, b) }
extern "C" fn h_max(a: f64, b: f64) -> f64 { js_max(a, b) }
extern "C" fn h_atan2(a: f64, b: f64) -> f64 { a.atan2(b) }
extern "C" fn h_hypot(a: f64, b: f64) -> f64 { a.hypot(b) }
extern "C" fn h_pow(a: f64, b: f64) -> f64 { js_pow(a, b) }
extern "C" fn h_and(a: f64, b: f64) -> f64 { (to_int32(a) & to_int32(b)) as f64 }
extern "C" fn h_or(a: f64, b: f64) -> f64 { (to_int32(a) | to_int32(b)) as f64 }
extern "C" fn h_shl(a: f64, b: f64) -> f64 { to_int32(a).wrapping_shl(to_int32(b) as u32 & 31) as f64 }
extern "C" fn h_sqrt(a: f64) -> f64 { a.sqrt() }
extern "C" fn h_sin(a: f64) -> f64 { a.sin() }
extern "C" fn h_exp(a: f64) -> f64 { a.exp() }
extern "C" fn h_floor(a: f64) -> f64 { a.floor() }
extern "C" fn h_round(a: f64) -> f64 { js_round(a) }
extern "C" fn h_int32(a: f64) -> f64 { to_int32(a) as f64 }
unsafe extern "C" fn h_fill(a: *const F32, v: f64) {
    unsafe {
        let a = *a;
        std::slice::from_raw_parts_mut(a.ptr, a.len).fill(v as f32);
    }
}

fn lower(op: &Op) -> KOp {
    let k = |kind, d, a, b, c, t, f: *const ()| KOp { kind, d, a, b, c, t, f };
    let n = std::ptr::null();
    let c1 = |d, a, f: extern "C" fn(f64) -> f64| k(CALL1, d, a, 0, 0, 0, f as *const ());
    let c2 = |d, a, b, f: extern "C" fn(f64, f64) -> f64| k(CALL2, d, a, b, 0, 0, f as *const ());
    match *op {
        Op::Mov { d, a } => k(MOV, d, a, 0, 0, 0, n),
        Op::Add { d, a, b } => k(ADD, d, a, b, 0, 0, n),
        Op::Sub { d, a, b } => k(SUB, d, a, b, 0, 0, n),
        Op::Mul { d, a, b } => k(MUL, d, a, b, 0, 0, n),
        Op::Div { d, a, b } => k(DIV, d, a, b, 0, 0, n),
        Op::Neg { d, a } => k(NEG, d, a, 0, 0, 0, n),
        Op::Abs { d, a } => k(ABS, d, a, 0, 0, 0, n),
        Op::Min { d, a, b } => c2(d, a, b, h_min),
        Op::Max { d, a, b } => c2(d, a, b, h_max),
        Op::Atan2 { d, a, b } => c2(d, a, b, h_atan2),
        Op::Hypot { d, a, b } => c2(d, a, b, h_hypot),
        Op::Pow { d, a, b } => c2(d, a, b, h_pow),
        Op::And { d, a, b } => c2(d, a, b, h_and),
        Op::Or { d, a, b } => c2(d, a, b, h_or),
        Op::Shl { d, a, b } => c2(d, a, b, h_shl),
        Op::Sqrt { d, a } => c1(d, a, h_sqrt),
        Op::Sin { d, a } => c1(d, a, h_sin),
        Op::Exp { d, a } => c1(d, a, h_exp),
        Op::Floor { d, a } => c1(d, a, h_floor),
        Op::Round { d, a } => c1(d, a, h_round),
        Op::ToInt32 { d, a } => c1(d, a, h_int32),
        Op::LoadI { d, arr, i, dflt } => k(LOADI, d, i, dflt, arr, 0, n),
        Op::StoreI { arr, i, v } => k(STOREI, 0, i, v, arr, 0, n),
        Op::Fill { arr, v } => k(FILL, 0, v, 0, arr, 0, h_fill as *const ()),
        Op::Jmp { t } => k(JMP, 0, 0, 0, 0, t, n),
        Op::JNotLt { a, b, t } => k(JNOTLT, 0, a, b, 0, t, n),
        Op::JFalse { a, t } => k(JFALSE, 0, a, 0, 0, t, n),
        Op::IncLt { i, lim, t } => k(INCLT, 0, i, lim, 0, t, n),
        Op::Ret { a } => k(RET, 0, a, 0, 0, 0, n),
        Op::Load { .. } | Op::Store { .. } | Op::Call { .. } => panic!("jit: {op:?} is not in the optimized lowering"),
    }
}

pub struct Jit {
    fns: Vec<Option<(KFn, Vec<(u16, f64)>)>>,
    pub arrays: Vec<F32>,
}

impl Jit {
    /// Compile each kernel that has only ops of the optimized lowering.
    pub fn new(kernels: &[Kernel], arrays: Vec<F32>) -> Self {
        Self::build(kernels, arrays, false)
    }

    /// The tuned JIT: register allocation, hot arrays in registers, inline min/max/ToInt32/bit ops.
    pub fn tuned(kernels: &[Kernel], arrays: Vec<F32>) -> Self {
        Self::build(kernels, arrays, true)
    }

    fn build(kernels: &[Kernel], arrays: Vec<F32>, tuned: bool) -> Self {
        let fns = kernels
            .iter()
            .map(|k| {
                if k.ops.iter().any(|o| matches!(o, Op::Load { .. } | Op::Store { .. } | Op::Call { .. })) {
                    return None;
                }
                let mut code = std::ptr::null_mut();
                let f = if tuned {
                    let ops: Vec<KOp> = k.ops.iter().map(lower2).collect();
                    let mut livein = vec![0u8; k.frame];
                    livein[..k.params].fill(1);
                    for (r, _) in &k.consts {
                        livein[*r as usize] = 1;
                    }
                    unsafe { kjit2_compile(ops.as_ptr(), ops.len(), k.frame as i32, livein.as_ptr(), &mut code) }
                } else {
                    let ops: Vec<KOp> = k.ops.iter().map(lower).collect();
                    unsafe { kjit_compile(ops.as_ptr(), ops.len(), &mut code) }
                }
                .expect("sljit compiled");
                Some((f, k.consts.clone()))
            })
            .collect();
        Jit { fns, arrays }
    }

    pub fn call(&mut self, f: usize, args: &[f64], regs: &mut [f64]) -> f64 {
        let (code, consts) = self.fns[f].as_ref().expect("compiled kernel");
        regs[..args.len()].copy_from_slice(args);
        for (r, v) in consts {
            regs[*r as usize] = *v;
        }
        unsafe { code(regs.as_mut_ptr(), self.arrays.as_mut_ptr()) }
    }
}
