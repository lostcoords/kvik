//! KVIK-61 stage 1: the kernels of js/bench.mjs on a typed register interpreter and in native Rust.
//! Prints the same lines as js/bench.mjs: name, median ms of a run, FNV-1a after the first run.

mod build;
mod edge;
mod kernels;
mod kernels2;
mod jit;
mod native;
mod threaded;
mod vm;

use std::time::Instant;

use kernels::Env;
use native::Fluid;
use vm::{F32, Vm};

const W: usize = 200;
const H: usize = 120;
const N: usize = W * H;

fn seeded() -> Fluid {
    let mut all: Vec<Vec<f32>> = (0..8)
        .map(|a| {
            (0..N)
                .map(|i| ((((i + a * 7919) as f64 * 2654435761.0) % 1000.0) / 1000.0 - 0.5) as f32)
                .collect()
        })
        .collect();
    let mut take = || all.remove(0);
    Fluid {
        u: take(),
        v: take(),
        u0: take(),
        v0: take(),
        red: take(),
        red0: take(),
        pressure: take(),
        divergence: take(),
    }
}

fn fnv(words: impl Iterator<Item = u32>) -> u32 {
    let mut h: u32 = 2166136261;
    for w in words {
        h = (h ^ w).wrapping_mul(16777619);
    }
    h
}

fn fnv_f32(a: &[f32]) -> u32 {
    fnv(a.iter().map(|x| x.to_bits()))
}

fn fnv_i32(a: &[i32]) -> u32 {
    fnv(a.iter().map(|x| *x as u32))
}

fn median(mut t: Vec<f64>) -> f64 {
    t.sort_by(|a, b| a.partial_cmp(b).unwrap());
    t[t.len() / 2]
}

fn bench(name: &str, reps: usize, mut reset: impl FnMut(), mut run: impl FnMut(), sum: impl Fn() -> String) {
    reset();
    run();
    let check = sum();
    let times = (0..reps)
        .map(|_| {
            let t = Instant::now();
            run();
            t.elapsed().as_secs_f64() * 1000.0
        })
        .collect();
    println!("{name} {:.3} {check}", median(times));
}

fn arrays(f: &mut Fluid) -> Vec<F32> {
    let mut v: Vec<F32> = [
        &mut f.u,
        &mut f.v,
        &mut f.u0,
        &mut f.v0,
        &mut f.red,
        &mut f.red0,
        &mut f.pressure,
        &mut f.divergence,
    ]
    .into_iter()
    .map(|a| F32 { ptr: a.as_mut_ptr(), len: a.len() })
    .collect();
    v.push(v[4]); // TO = red
    v.push(v[5]); // FROM = red0
    v
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let engine = args.get(1).map(String::as_str).unwrap_or("vm");
    let reps: usize = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(9);
    let env = Env {
        width: W as f64,
        height: H as f64,
        sin_a: 0.7f64.sin(),
        cos_a: 0.7f64.cos(),
        sin_b: 0.3f64.sin(),
        cos_b: 0.3f64.cos(),
    };
    let fluid = std::cell::RefCell::new(seeded());
    let out = std::cell::RefCell::new(vec![0i32; N]);
    let project_sum = || {
        let f = fluid.borrow();
        ((fnv_f32(&f.u) ^ fnv_f32(&f.v) ^ fnv_f32(&f.pressure) ^ fnv_f32(&f.divergence)) as i32).to_string()
    };
    let red_sum = || fnv_f32(&fluid.borrow().red).to_string();
    let out_sum = || fnv_i32(&out.borrow()).to_string();
    let reset = || *fluid.borrow_mut() = seeded();

    if engine == "edge" {
        edge::run();
        return;
    }
    match engine {
        "native" => {
            bench("project", reps, reset, || native::project(&env, &mut fluid.borrow_mut()), project_sum);
            bench("advect", reps, reset, || native::advect(&env, &mut fluid.borrow_mut(), 1.0, 0.9945), red_sum);
            let frame = |f: fn(&Env, f64, f64, f64) -> i32| {
                let mut o = out.borrow_mut();
                for y in 0..H {
                    for x in 0..W {
                        o[y * W + x] = f(&env, x as f64, y as f64, 1.25);
                    }
                }
            };
            bench("plasma", reps, || {}, || frame(native::plasma), out_sum);
            bench("torus", reps, || {}, || frame(native::torus), out_sum);
        }
        _ => {
            let kernels = if engine == "vm2" || engine == "ops2" { kernels2::all(&env) } else { kernels::all(&env) };
            if engine == "ops" || engine == "ops2" {
                for k in &kernels {
                    println!("{} ops={} frame={} consts={}", k.name, k.ops.len(), k.frame, k.consts.len());
                }
                return;
            }
            if engine == "jit" || engine == "jit2" {
                let kernels = kernels2::all(&env);
                let made = if engine == "jit2" { jit::Jit::tuned } else { jit::Jit::new };
                let jit = std::cell::RefCell::new(made(&kernels, arrays(&mut fluid.borrow_mut())));
                let regs = std::cell::RefCell::new(vec![0.0f64; 1 << 12]);
                let rebind = || jit.borrow_mut().arrays = arrays(&mut fluid.borrow_mut());
                bench("project", reps, || { reset(); rebind() }, || {
                    rebind();
                    jit.borrow_mut().call(kernels::PROJECT, &[], &mut regs.borrow_mut());
                }, project_sum);
                bench("advect", reps, || { reset(); rebind() }, || {
                    rebind();
                    jit.borrow_mut().call(kernels::ADVECT, &[1.0, 0.9945], &mut regs.borrow_mut());
                }, red_sum);
                let frame = |k: usize| {
                    let mut j = jit.borrow_mut();
                    let mut r = regs.borrow_mut();
                    let mut o = out.borrow_mut();
                    for y in 0..H {
                        for x in 0..W {
                            o[y * W + x] = j.call(k, &[x as f64, y as f64, 1.25], &mut r) as i32;
                        }
                    }
                };
                bench("plasma", reps, || {}, || frame(kernels::PLASMA), out_sum);
                bench("torus", reps, || {}, || frame(kernels::TORUS), out_sum);
                return;
            }
            if engine == "th" || engine == "th2" {
                let kernels = if engine == "th2" { kernels2::all(&env) } else { kernels };
                let cx = std::cell::RefCell::new(threaded::Ctx::new(&kernels, arrays(&mut fluid.borrow_mut())));
                let stack = std::cell::RefCell::new(vec![0.0f64; 1 << 16]);
                let rebind = || cx.borrow_mut().arrays = arrays(&mut fluid.borrow_mut());
                bench("project", reps, || { reset(); rebind() }, || {
                    rebind();
                    cx.borrow().call(kernels::PROJECT, &[], &mut stack.borrow_mut());
                }, project_sum);
                bench("advect", reps, || { reset(); rebind() }, || {
                    rebind();
                    cx.borrow().call(kernels::ADVECT, &[1.0, 0.9945], &mut stack.borrow_mut());
                }, red_sum);
                let frame = |k: usize| {
                    let c = cx.borrow();
                    let mut s = stack.borrow_mut();
                    let mut o = out.borrow_mut();
                    for y in 0..H {
                        for x in 0..W {
                            o[y * W + x] = c.call(k, &[x as f64, y as f64, 1.25], &mut s) as i32;
                        }
                    }
                };
                bench("plasma", reps, || {}, || frame(kernels::PLASMA), out_sum);
                bench("torus", reps, || {}, || frame(kernels::TORUS), out_sum);
                return;
            }
            // The arrays move when reset replaces the state, so each run rebinds them, as a call would.
            let vm = std::cell::RefCell::new(Vm::new(kernels, arrays(&mut fluid.borrow_mut())));
            let rebind = || {
                let mut v = vm.borrow_mut();
                v.arrays = arrays(&mut fluid.borrow_mut());
            };
            bench(
                "project",
                reps,
                || {
                    reset();
                    rebind()
                },
                || {
                    rebind();
                    vm.borrow_mut().call(kernels::PROJECT, &[]);
                },
                project_sum,
            );
            bench(
                "advect",
                reps,
                || {
                    reset();
                    rebind()
                },
                || {
                    rebind();
                    vm.borrow_mut().call(kernels::ADVECT, &[1.0, 0.9945]);
                },
                red_sum,
            );
            let frame = |k: usize| {
                let mut v = vm.borrow_mut();
                let mut o = out.borrow_mut();
                for y in 0..H {
                    for x in 0..W {
                        o[y * W + x] = v.call(k, &[x as f64, y as f64, 1.25]) as i32;
                    }
                }
            };
            bench("plasma", reps, || {}, || frame(kernels::PLASMA), out_sum);
            bench("torus", reps, || {}, || frame(kernels::TORUS), out_sum);
        }
    }
}
