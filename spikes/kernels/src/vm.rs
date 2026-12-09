//! A typed register interpreter for numeric kernels. Every register holds an f64. A kernel has number
//! parameters, array slots (Float32Array), and constant registers that each call fills from a table.

/// One instruction. Operands are register indexes in the frame of the call.
#[derive(Clone, Copy, Debug)]
pub enum Op {
    Mov { d: u16, a: u16 },
    Add { d: u16, a: u16, b: u16 },
    Sub { d: u16, a: u16, b: u16 },
    Mul { d: u16, a: u16, b: u16 },
    Div { d: u16, a: u16, b: u16 },
    Neg { d: u16, a: u16 },
    Min { d: u16, a: u16, b: u16 },
    Max { d: u16, a: u16, b: u16 },
    Abs { d: u16, a: u16 },
    Sqrt { d: u16, a: u16 },
    Sin { d: u16, a: u16 },
    Exp { d: u16, a: u16 },
    Floor { d: u16, a: u16 },
    Round { d: u16, a: u16 },
    Atan2 { d: u16, a: u16, b: u16 },
    Hypot { d: u16, a: u16, b: u16 },
    Pow { d: u16, a: u16, b: u16 },
    /// `a | 0`.
    ToInt32 { d: u16, a: u16 },
    /// `a & b` on int32.
    And { d: u16, a: u16, b: u16 },
    /// `a | b` on int32.
    Or { d: u16, a: u16, b: u16 },
    /// `a << b` on int32.
    Shl { d: u16, a: u16, b: u16 },
    /// `arr[i] ?? dflt`.
    Load { d: u16, arr: u16, i: u16, dflt: u16 },
    /// `arr[i] = v`.
    Store { arr: u16, i: u16, v: u16 },
    /// `arr[i] ?? dflt`, where the compiler proved `i` an integer.
    LoadI { d: u16, arr: u16, i: u16, dflt: u16 },
    /// `arr[i] = v`, where the compiler proved `i` an integer.
    StoreI { arr: u16, i: u16, v: u16 },
    /// The back edge of a counted loop: `i += 1`, then jump to `t` when `i < lim`.
    IncLt { i: u16, lim: u16, t: u32 },
    /// `arr.fill(v)`.
    Fill { arr: u16, v: u16 },
    Jmp { t: u32 },
    /// Jump when `!(a < b)`.
    JNotLt { a: u16, b: u16, t: u32 },
    /// Jump when `a` is falsy (0, -0, NaN).
    JFalse { a: u16, t: u32 },
    /// Call kernel `f` with `argc` arguments from `args..`; the result goes to `d`.
    Call { f: u16, args: u16, argc: u16, d: u16 },
    Ret { a: u16 },
}

/// A Float32Array that the host lends to a call.
#[derive(Clone, Copy)]
pub struct F32 {
    pub ptr: *mut f32,
    pub len: usize,
}

/// A compiled kernel.
pub struct Kernel {
    pub name: &'static str,
    pub ops: Vec<Op>,
    pub frame: usize,
    pub params: usize,
    /// Constant registers: (register, value), filled at each call.
    pub consts: Vec<(u16, f64)>,
}

/// The kernels of a program and their array slots.
pub struct Vm {
    pub kernels: Vec<Kernel>,
    pub arrays: Vec<F32>,
    stack: Vec<f64>,
}

#[inline(always)]
pub fn to_int32(a: f64) -> i32 {
    if a.is_finite() {
        let t = a.trunc();
        // Modulo 2^32, as ECMAScript ToInt32.
        let m = t.rem_euclid(4294967296.0);
        (m as u64 as u32) as i32
    } else {
        0
    }
}

#[inline(always)]
pub fn js_min(a: f64, b: f64) -> f64 {
    if a.is_nan() || b.is_nan() {
        f64::NAN
    } else if a == b {
        // min(0, -0) is -0.
        if a.is_sign_negative() { a } else { b }
    } else if a < b {
        a
    } else {
        b
    }
}

#[inline(always)]
pub fn js_max(a: f64, b: f64) -> f64 {
    if a.is_nan() || b.is_nan() {
        f64::NAN
    } else if a == b {
        if a.is_sign_positive() { a } else { b }
    } else if a > b {
        a
    } else {
        b
    }
}

/// `Math.round` of QuickJS-NG, bit for bit.
#[inline(always)]
pub fn js_round(a: f64) -> f64 {
    let mut u = a.to_bits();
    let e = ((u >> 52) & 0x7ff) as u32;
    if e < 1023 {
        if e == 1023 - 1 && u != 0xbfe0000000000000 {
            u = (u & (1u64 << 63)) | (1023u64 << 52);
        } else {
            u &= 1u64 << 63;
        }
    } else if e < 1023 + 52 {
        let s = u >> 63;
        let one = 1u64 << (52 - (e - 1023));
        let frac_mask = one - 1;
        u = u.wrapping_add((one >> 1).wrapping_sub(s));
        u &= !frac_mask;
    }
    f64::from_bits(u)
}

#[inline(always)]
pub fn js_pow(a: f64, b: f64) -> f64 {
    if !b.is_finite() && a.abs() == 1.0 { f64::NAN } else { a.powf(b) }
}

/// The index of `i` in an array of `len`, as a typed array reads it: only an integral number in range.
#[inline(always)]
fn index(i: f64, len: usize) -> Option<usize> {
    let n = i as usize;
    if n as f64 == i && n < len { Some(n) } else { None }
}

impl Vm {
    pub fn new(kernels: Vec<Kernel>, arrays: Vec<F32>) -> Self {
        for k in &kernels {
            for op in &k.ops {
                check(op, k, kernels.len(), arrays.len());
            }
        }
        Vm { kernels, arrays, stack: vec![0.0; 1 << 16] }
    }

    /// Call kernel `f` with `args`.
    pub fn call(&mut self, f: usize, args: &[f64]) -> f64 {
        let stack = self.stack.as_mut_ptr();
        // SAFETY: the stack holds 64 Ki registers, far above the frames of these kernels.
        unsafe {
            for (n, a) in args.iter().enumerate() {
                *stack.add(n) = *a;
            }
            self.exec(f, stack)
        }
    }

    /// Run kernel `f` in the frame at `base`. `Vm::new` checked every register, array, and target.
    unsafe fn exec(&self, f: usize, base: *mut f64) -> f64 {
        unsafe {
            let k = self.kernels.get_unchecked(f);
            for (r, v) in &k.consts {
                *base.add(*r as usize) = *v;
            }
            let ops = k.ops.as_ptr();
            let mut pc = 0usize;
            macro_rules! r {
                ($i:expr) => {
                    *base.add($i as usize)
                };
            }
            loop {
                match *ops.add(pc) {
                    Op::Mov { d, a } => r!(d) = r!(a),
                    Op::Add { d, a, b } => r!(d) = r!(a) + r!(b),
                    Op::Sub { d, a, b } => r!(d) = r!(a) - r!(b),
                    Op::Mul { d, a, b } => r!(d) = r!(a) * r!(b),
                    Op::Div { d, a, b } => r!(d) = r!(a) / r!(b),
                    Op::Neg { d, a } => r!(d) = -r!(a),
                    Op::Min { d, a, b } => r!(d) = js_min(r!(a), r!(b)),
                    Op::Max { d, a, b } => r!(d) = js_max(r!(a), r!(b)),
                    Op::Abs { d, a } => r!(d) = r!(a).abs(),
                    Op::Sqrt { d, a } => r!(d) = r!(a).sqrt(),
                    Op::Sin { d, a } => r!(d) = r!(a).sin(),
                    Op::Exp { d, a } => r!(d) = r!(a).exp(),
                    Op::Floor { d, a } => r!(d) = r!(a).floor(),
                    Op::Round { d, a } => r!(d) = js_round(r!(a)),
                    Op::Atan2 { d, a, b } => r!(d) = r!(a).atan2(r!(b)),
                    Op::Hypot { d, a, b } => r!(d) = r!(a).hypot(r!(b)),
                    Op::Pow { d, a, b } => r!(d) = js_pow(r!(a), r!(b)),
                    Op::ToInt32 { d, a } => r!(d) = to_int32(r!(a)) as f64,
                    Op::And { d, a, b } => r!(d) = (to_int32(r!(a)) & to_int32(r!(b))) as f64,
                    Op::Or { d, a, b } => r!(d) = (to_int32(r!(a)) | to_int32(r!(b))) as f64,
                    Op::Shl { d, a, b } => {
                        r!(d) = to_int32(r!(a)).wrapping_shl(to_int32(r!(b)) as u32 & 31) as f64
                    }
                    Op::Load { d, arr, i, dflt } => {
                        let a = *self.arrays.get_unchecked(arr as usize);
                        r!(d) = match index(r!(i), a.len) {
                            Some(n) => *a.ptr.add(n) as f64,
                            None => r!(dflt),
                        }
                    }
                    Op::Store { arr, i, v } => {
                        let a = *self.arrays.get_unchecked(arr as usize);
                        if let Some(n) = index(r!(i), a.len) {
                            *a.ptr.add(n) = r!(v) as f32;
                        }
                    }
                    Op::LoadI { d, arr, i, dflt } => {
                        let a = *self.arrays.get_unchecked(arr as usize);
                        let n = r!(i) as i64 as u64;
                        r!(d) = if (n as usize) < a.len { *a.ptr.add(n as usize) as f64 } else { r!(dflt) }
                    }
                    Op::StoreI { arr, i, v } => {
                        let a = *self.arrays.get_unchecked(arr as usize);
                        let n = r!(i) as i64 as u64;
                        if (n as usize) < a.len {
                            *a.ptr.add(n as usize) = r!(v) as f32;
                        }
                    }
                    Op::IncLt { i, lim, t } => {
                        let n = r!(i) + 1.0;
                        r!(i) = n;
                        if n < r!(lim) {
                            pc = t as usize;
                            continue;
                        }
                    }
                    Op::Fill { arr, v } => {
                        let a = *self.arrays.get_unchecked(arr as usize);
                        std::slice::from_raw_parts_mut(a.ptr, a.len).fill(r!(v) as f32);
                    }
                    Op::Jmp { t } => {
                        pc = t as usize;
                        continue;
                    }
                    Op::JNotLt { a, b, t } => {
                        if !(r!(a) < r!(b)) {
                            pc = t as usize;
                            continue;
                        }
                    }
                    Op::JFalse { a, t } => {
                        let v = r!(a);
                        if v == 0.0 || v.is_nan() {
                            pc = t as usize;
                            continue;
                        }
                    }
                    Op::Call { f, args, argc, d } => {
                        let callee = base.add(k.frame);
                        for n in 0..argc as usize {
                            *callee.add(n) = r!(args as usize + n);
                        }
                        r!(d) = self.exec(f as usize, callee);
                    }
                    Op::Ret { a } => return r!(a),
                }
                pc += 1;
            }
        }
    }
}

/// Check that every operand of `op` is in range, so `exec` can read without checks.
fn check(op: &Op, k: &Kernel, kernels: usize, arrays: usize) {
    let reg = |r: u16| assert!((r as usize) < k.frame, "{}: register {r} out of frame", k.name);
    let arr = |a: u16| assert!((a as usize) < arrays, "{}: array {a}", k.name);
    let tgt = |t: u32| assert!((t as usize) < k.ops.len(), "{}: target {t}", k.name);
    match *op {
        Op::Mov { d, a }
        | Op::Neg { d, a }
        | Op::Abs { d, a }
        | Op::Sqrt { d, a }
        | Op::Sin { d, a }
        | Op::Exp { d, a }
        | Op::Floor { d, a }
        | Op::Round { d, a }
        | Op::ToInt32 { d, a } => {
            reg(d);
            reg(a)
        }
        Op::Add { d, a, b }
        | Op::Sub { d, a, b }
        | Op::Mul { d, a, b }
        | Op::Div { d, a, b }
        | Op::Min { d, a, b }
        | Op::Max { d, a, b }
        | Op::Atan2 { d, a, b }
        | Op::Hypot { d, a, b }
        | Op::Pow { d, a, b }
        | Op::And { d, a, b }
        | Op::Or { d, a, b }
        | Op::Shl { d, a, b } => {
            reg(d);
            reg(a);
            reg(b)
        }
        Op::Load { d, arr: a, i, dflt } => {
            reg(d);
            arr(a);
            reg(i);
            reg(dflt)
        }
        Op::LoadI { d, arr: a, i, dflt } => {
            reg(d);
            arr(a);
            reg(i);
            reg(dflt)
        }
        Op::StoreI { arr: a, i, v } => {
            arr(a);
            reg(i);
            reg(v)
        }
        Op::IncLt { i, lim, t } => {
            reg(i);
            reg(lim);
            tgt(t)
        }
        Op::Store { arr: a, i, v } => {
            arr(a);
            reg(i);
            reg(v)
        }
        Op::Fill { arr: a, v } => {
            arr(a);
            reg(v)
        }
        Op::Jmp { t } => tgt(t),
        Op::JNotLt { a, b, t } => {
            reg(a);
            reg(b);
            tgt(t)
        }
        Op::JFalse { a, t } => {
            reg(a);
            tgt(t)
        }
        Op::Call { f, args, argc, d } => {
            assert!((f as usize) < kernels);
            reg(d);
            if argc > 0 {
                reg(args + argc - 1);
            }
        }
        Op::Ret { a } => reg(a),
    }
}
