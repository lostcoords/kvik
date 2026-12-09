//! A builder that lowers the way a naive compiler does: a fresh register for each value, one constant register for
//! each distinct constant, no common subexpressions, no hoisting.

use crate::vm::{Kernel, Op};

pub struct B {
    name: &'static str,
    ops: Vec<Op>,
    next: u16,
    consts: Vec<(u16, f64)>,
    labels: Vec<Option<u32>>,
    fixups: Vec<(usize, usize)>,
    params: usize,
}

pub type R = u16;
pub struct L(usize);

impl B {
    /// A kernel with `params` number parameters in registers 0.. .
    pub fn new(name: &'static str, params: usize) -> Self {
        B { name, ops: vec![], next: params as u16, consts: vec![], labels: vec![], fixups: vec![], params }
    }
    pub fn param(&self, n: usize) -> R {
        n as R
    }
    pub fn reg(&mut self) -> R {
        let r = self.next;
        self.next += 1;
        r
    }
    /// A captured module variable or a literal: a register that each call fills.
    pub fn k(&mut self, v: f64) -> R {
        if let Some((r, _)) = self.consts.iter().find(|(_, c)| c.to_bits() == v.to_bits()) {
            return *r;
        }
        let r = self.reg();
        self.consts.push((r, v));
        r
    }
    /// A captured module variable: never shared with a literal of the same value.
    pub fn var(&mut self, v: f64) -> R {
        let r = self.reg();
        self.consts.push((r, v));
        r
    }
    fn bin(&mut self, f: fn(R, R, R) -> Op, a: R, b: R) -> R {
        let d = self.reg();
        self.ops.push(f(d, a, b));
        d
    }
    fn un(&mut self, f: fn(R, R) -> Op, a: R) -> R {
        let d = self.reg();
        self.ops.push(f(d, a));
        d
    }
    pub fn add(&mut self, a: R, b: R) -> R {
        self.bin(|d, a, b| Op::Add { d, a, b }, a, b)
    }
    pub fn sub(&mut self, a: R, b: R) -> R {
        self.bin(|d, a, b| Op::Sub { d, a, b }, a, b)
    }
    pub fn mul(&mut self, a: R, b: R) -> R {
        self.bin(|d, a, b| Op::Mul { d, a, b }, a, b)
    }
    pub fn div(&mut self, a: R, b: R) -> R {
        self.bin(|d, a, b| Op::Div { d, a, b }, a, b)
    }
    pub fn min(&mut self, a: R, b: R) -> R {
        self.bin(|d, a, b| Op::Min { d, a, b }, a, b)
    }
    pub fn max(&mut self, a: R, b: R) -> R {
        self.bin(|d, a, b| Op::Max { d, a, b }, a, b)
    }
    pub fn atan2(&mut self, a: R, b: R) -> R {
        self.bin(|d, a, b| Op::Atan2 { d, a, b }, a, b)
    }
    pub fn hypot(&mut self, a: R, b: R) -> R {
        self.bin(|d, a, b| Op::Hypot { d, a, b }, a, b)
    }
    pub fn pow(&mut self, a: R, b: R) -> R {
        self.bin(|d, a, b| Op::Pow { d, a, b }, a, b)
    }
    pub fn and(&mut self, a: R, b: R) -> R {
        self.bin(|d, a, b| Op::And { d, a, b }, a, b)
    }
    pub fn or(&mut self, a: R, b: R) -> R {
        self.bin(|d, a, b| Op::Or { d, a, b }, a, b)
    }
    pub fn shl(&mut self, a: R, b: R) -> R {
        self.bin(|d, a, b| Op::Shl { d, a, b }, a, b)
    }
    pub fn neg(&mut self, a: R) -> R {
        self.un(|d, a| Op::Neg { d, a }, a)
    }
    pub fn abs(&mut self, a: R) -> R {
        self.un(|d, a| Op::Abs { d, a }, a)
    }
    pub fn sqrt(&mut self, a: R) -> R {
        self.un(|d, a| Op::Sqrt { d, a }, a)
    }
    pub fn sin(&mut self, a: R) -> R {
        self.un(|d, a| Op::Sin { d, a }, a)
    }
    pub fn exp(&mut self, a: R) -> R {
        self.un(|d, a| Op::Exp { d, a }, a)
    }
    pub fn floor(&mut self, a: R) -> R {
        self.un(|d, a| Op::Floor { d, a }, a)
    }
    pub fn round(&mut self, a: R) -> R {
        self.un(|d, a| Op::Round { d, a }, a)
    }
    pub fn int32(&mut self, a: R) -> R {
        self.un(|d, a| Op::ToInt32 { d, a }, a)
    }
    pub fn mov(&mut self, d: R, a: R) {
        self.ops.push(Op::Mov { d, a });
    }
    /// `arr[i] ?? dflt`.
    pub fn load(&mut self, arr: u16, i: R, dflt: R) -> R {
        let d = self.reg();
        self.ops.push(Op::Load { d, arr, i, dflt });
        d
    }
    pub fn store(&mut self, arr: u16, i: R, v: R) {
        self.ops.push(Op::Store { arr, i, v });
    }
    /// `arr[i] ?? dflt` with `i` proven an integer.
    pub fn loadi(&mut self, arr: u16, i: R, dflt: R) -> R {
        let d = self.reg();
        self.ops.push(Op::LoadI { d, arr, i, dflt });
        d
    }
    pub fn storei(&mut self, arr: u16, i: R, v: R) {
        self.ops.push(Op::StoreI { arr, i, v });
    }
    /// The back edge of a counted loop.
    pub fn inclt(&mut self, i: R, lim: R, l: &L) {
        self.fixups.push((self.ops.len(), l.0));
        self.ops.push(Op::IncLt { i, lim, t: 0 });
    }
    pub fn fill(&mut self, arr: u16, v: R) {
        self.ops.push(Op::Fill { arr, v });
    }
    /// A call: the arguments move to fresh consecutive registers.
    pub fn call(&mut self, f: u16, args: &[R]) -> R {
        let start = self.next;
        for a in args {
            let t = self.reg();
            self.mov(t, *a);
        }
        let d = self.reg();
        self.ops.push(Op::Call { f, args: start, argc: args.len() as u16, d });
        d
    }
    pub fn ret(&mut self, a: R) {
        self.ops.push(Op::Ret { a });
    }
    pub fn label(&mut self) -> L {
        self.labels.push(None);
        L(self.labels.len() - 1)
    }
    pub fn place(&mut self, l: &L) {
        self.labels[l.0] = Some(self.ops.len() as u32);
    }
    pub fn jmp(&mut self, l: &L) {
        self.fixups.push((self.ops.len(), l.0));
        self.ops.push(Op::Jmp { t: 0 });
    }
    /// Jump to `l` when `!(a < b)`.
    pub fn jnlt(&mut self, a: R, b: R, l: &L) {
        self.fixups.push((self.ops.len(), l.0));
        self.ops.push(Op::JNotLt { a, b, t: 0 });
    }
    /// Jump to `l` when `a` is falsy.
    pub fn jfalse(&mut self, a: R, l: &L) {
        self.fixups.push((self.ops.len(), l.0));
        self.ops.push(Op::JFalse { a, t: 0 });
    }
    pub fn finish(mut self) -> Kernel {
        for (at, l) in &self.fixups {
            let t = self.labels[*l].expect("label placed");
            match &mut self.ops[*at] {
                Op::Jmp { t: x } | Op::JNotLt { t: x, .. } | Op::JFalse { t: x, .. } | Op::IncLt { t: x, .. } => {
                    *x = t
                }
                _ => unreachable!(),
            }
        }
        Kernel { name: self.name, ops: self.ops, frame: self.next as usize, params: self.params, consts: self.consts }
    }
}
