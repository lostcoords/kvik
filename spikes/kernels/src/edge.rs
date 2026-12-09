//! Edge values of the inline ops of the tuned JIT, against the interpreter: every bit of every result must match.

use crate::build::B;
use crate::vm::{Kernel, Vm};

fn kernel(name: &'static str, f: impl Fn(&mut B, u16, u16) -> u16) -> Kernel {
    let mut b = B::new(name, 2);
    let r = f(&mut b, 0, 1);
    b.ret(r);
    b.finish()
}

pub fn run() {
    let kernels = vec![
        kernel("min", |b, x, y| b.min(x, y)),
        kernel("max", |b, x, y| b.max(x, y)),
        kernel("int32", |b, x, _| b.int32(x)),
        kernel("and", |b, x, y| b.and(x, y)),
        kernel("or", |b, x, y| b.or(x, y)),
        kernel("shl", |b, x, y| b.shl(x, y)),
    ];
    let names: Vec<&str> = kernels.iter().map(|k| k.name).collect();
    let values = [
        0.0, -0.0, 1.0, -1.0, 0.5, -0.5, 1.5, -1.5, 2.5, f64::NAN, f64::INFINITY, f64::NEG_INFINITY,
        2147483647.0, 2147483648.0, -2147483648.0, -2147483649.0, 4294967295.0, 4294967296.0, 4294967297.5,
        -4294967297.5, 1e10, -1e10, 9007199254740991.0, 9007199254740993.0, 9223372036854775807.0,
        9223372036854775808.0, -9223372036854775808.0, 1.8446744073709552e19, 3.6893488147419103e19, 1e20, -1e20,
        1e300, -1e300, 5e-324, -5e-324, 31.0, 32.0, 33.0, -1.0e-300, 123456789.987,
    ];
    let mut vm = Vm::new(kernels, vec![]);
    let jit_kernels: Vec<Kernel> = names
        .iter()
        .map(|n| match *n {
            "min" => kernel("min", |b, x, y| b.min(x, y)),
            "max" => kernel("max", |b, x, y| b.max(x, y)),
            "int32" => kernel("int32", |b, x, _| b.int32(x)),
            "and" => kernel("and", |b, x, y| b.and(x, y)),
            "or" => kernel("or", |b, x, y| b.or(x, y)),
            _ => kernel("shl", |b, x, y| b.shl(x, y)),
        })
        .collect();
    let mut jit = crate::jit::Jit::tuned(&jit_kernels, vec![]);
    let mut regs = vec![0.0f64; 64];
    let (mut checked, mut wrong) = (0, 0);
    for (f, name) in names.iter().enumerate() {
        for a in values {
            for b in values {
                let want = vm.call(f, &[a, b]);
                let got = jit.call(f, &[a, b], &mut regs);
                checked += 1;
                if want.to_bits() != got.to_bits() {
                    wrong += 1;
                    if wrong <= 10 {
                        println!("{name}({a:e}, {b:e}): interpreter {want:e} ({:#x}), jit {got:e} ({:#x})", want.to_bits(), got.to_bits());
                    }
                }
            }
        }
    }
    println!("edge: {checked} cases, {wrong} wrong");
    for (f, name) in names.iter().enumerate() {
        let mut h: u32 = 2166136261;
        for a in values {
            for b in values {
                let bits = vm.call(f, &[a, b]).to_bits();
                h = (h ^ bits as u32).wrapping_mul(16777619);
                h = (h ^ (bits >> 32) as u32).wrapping_mul(16777619);
            }
        }
        println!("{name} {h}");
    }
}
