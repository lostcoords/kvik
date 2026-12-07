//! Process-global signal subscriptions: coexistence with `signal-hook` (`kvik-term` / `kvik-tui`) in every order and
//! sharing across concurrent runtimes.
#![expect(clippy::unwrap_used, reason = "a test fails by panicking")]

use std::io::Read as _;
use std::time::Duration;

use kvik_core::Runtime;
use signal_hook::consts::{SIGCONT, SIGWINCH};
use signal_hook::low_level::{pipe, unregister};

async fn runtime(name: &str) -> Runtime {
    let runtime = kvik_core::testing::runtime(name);
    kvik_web::install(&runtime).await.unwrap();
    kvik_node::install(&runtime).await.unwrap();
    kvik_process::install(&runtime).await.unwrap();
    runtime
}

/// Wait up to 2 seconds for one byte on `reader`, returning whether one arrived.
fn read_byte(reader: &mut std::io::PipeReader) -> bool {
    let deadline = std::time::Instant::now() + Duration::from_secs(2);
    while std::time::Instant::now() < deadline {
        let mut byte = [0_u8; 1];
        match reader.read(&mut byte) {
            Ok(1) => return true,
            Err(error) if error.kind() == std::io::ErrorKind::Interrupted => {}
            Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                std::thread::sleep(Duration::from_millis(5));
            }
            _ => return false,
        }
    }
    false
}

/// Set `O_NONBLOCK` on `reader` so [`read_byte`] polls with a bounded timeout instead of hanging on regression.
fn nonblocking(reader: &std::io::PipeReader) {
    let flags = rustix::fs::fcntl_getfl(reader).unwrap();
    rustix::fs::fcntl_setfl(reader, flags | rustix::fs::OFlags::NONBLOCK).unwrap();
}

#[tokio::test(flavor = "local")]
async fn signal_hook_keeps_receiving_before_during_and_after_js_listeners() {
    let (mut reader, writer) = std::io::pipe().unwrap();
    nonblocking(&reader);
    let hook = pipe::register(SIGWINCH, writer).unwrap();

    let runtime = runtime("kvik-process-signal-hook-first").await;
    let result = kvik_core::testing::run_module(
        &runtime,
        "kvik-process-signal-hook-first",
        r#"
            let seen = 0;
            const keep = setTimeout(() => {}, 2000);
            const heard = new Promise((resolve) => {
              const onWinch = () => {
                seen += 1;
                process.off("SIGWINCH", onWinch);
                clearTimeout(keep);
                resolve();
              };
              process.on("SIGWINCH", onWinch);
            });
            process.kill(process.pid, "SIGWINCH");
            await heard;
            globalThis.result = String(seen);
        "#,
    )
    .await;
    assert_eq!(result, "1");
    assert!(read_byte(&mut reader), "signal-hook must still fire while JS listens");

    rustix::process::kill_process(rustix::process::getpid(), rustix::process::Signal::WINCH).unwrap();
    assert!(
        read_byte(&mut reader),
        "signal-hook must keep firing after JS removes its last listener"
    );
    unregister(hook);
}

#[tokio::test(flavor = "local")]
async fn signal_hook_registered_after_js_on_off_and_while_js_listens_keeps_working() {
    let runtime = runtime("kvik-process-js-first").await;
    let result = kvik_core::testing::run_module(
        &runtime,
        "kvik-process-js-first",
        r#"
            const noop = () => {};
            process.on("SIGCONT", noop);
            process.off("SIGCONT", noop);
            globalThis.heard = 0;
            globalThis.waiters = [];
            globalThis.nextSignal = () => new Promise((resolve) => {
              const timer = setTimeout(() => resolve("timeout"), 2000);
              globalThis.waiters.push(() => { clearTimeout(timer); resolve("ok"); });
            });
            globalThis.onCont = () => {
              globalThis.heard += 1;
              const done = globalThis.waiters.shift();
              if (done) done();
            };
            process.on("SIGCONT", globalThis.onCont);
            globalThis.firstWait = globalThis.nextSignal();
            globalThis.result = "ready";
        "#,
    )
    .await;
    assert_eq!(result, "ready");

    let (mut reader, writer) = std::io::pipe().unwrap();
    nonblocking(&reader);
    let hook = pipe::register(SIGCONT, writer).unwrap();

    rustix::process::kill_process(rustix::process::getpid(), rustix::process::Signal::CONT).unwrap();
    assert!(
        read_byte(&mut reader),
        "signal-hook registered after JS on/off must receive signals"
    );

    let result = kvik_core::testing::run_module(
        &runtime,
        "kvik-process-js-wrapped-off-and-on",
        r#"
            const firstStatus = await globalThis.firstWait;
            const first = globalThis.heard;
            process.off("SIGCONT", globalThis.onCont);
            process.kill(process.pid, "SIGCONT");
            await new Promise((resolve) => setTimeout(resolve, 40));
            const afterOff = globalThis.heard;
            process.on("SIGCONT", globalThis.onCont);
            const secondWait = globalThis.nextSignal();
            process.kill(process.pid, "SIGCONT");
            const secondStatus = await secondWait;
            const afterReOn = globalThis.heard;
            process.off("SIGCONT", globalThis.onCont);
            globalThis.result = `${firstStatus} ${first} ${afterOff} ${secondStatus} ${afterReOn}`;
        "#,
    )
    .await;
    assert_eq!(result, "ok 1 1 ok 2");
    assert!(read_byte(&mut reader), "signal-hook must receive after wrapped JS off");
    assert!(
        read_byte(&mut reader),
        "signal-hook must receive after wrapped JS re-on"
    );
    unregister(hook);
}

#[tokio::test(flavor = "local")]
async fn two_runtimes_share_a_signal_and_dropping_one_keeps_the_other_alive() {
    let (ready_tx, ready_rx) = std::sync::mpsc::channel();
    let (heard_tx, heard_rx) = std::sync::mpsc::channel();
    let (drop_tx, drop_rx) = std::sync::mpsc::channel();
    let (dropped_tx, dropped_rx) = std::sync::mpsc::channel();

    let worker = std::thread::spawn(move || {
        let local = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build_local(tokio::runtime::LocalOptions::default())
            .unwrap();
        local.block_on(async move {
            let first = runtime("kvik-process-share-1").await;
            let _ = kvik_core::testing::run_module(
                &first,
                "kvik-process-share-1",
                r#"
                    globalThis.seen = 0;
                    globalThis.keep = setTimeout(() => {}, 2000);
                    globalThis.firstHeard = new Promise((resolve) => {
                      process.on("SIGUSR2", () => {
                        globalThis.seen += 1;
                        clearTimeout(globalThis.keep);
                        resolve();
                      });
                    });
                    globalThis.result = "ok";
                "#,
            )
            .await;
            ready_tx.send(()).unwrap();
            let count = kvik_core::testing::run_module(
                &first,
                "kvik-process-share-1-wait",
                "await globalThis.firstHeard; globalThis.result = String(globalThis.seen);",
            )
            .await;
            heard_tx.send(count).unwrap();
            drop_rx.recv().unwrap();
            drop(first);
            dropped_tx.send(()).unwrap();
        });
    });

    ready_rx.recv().unwrap();

    let second = runtime("kvik-process-share-2").await;
    let _ = kvik_core::testing::run_module(
        &second,
        "kvik-process-share-2",
        r#"
            globalThis.seen = 0;
            globalThis.waiters = [];
            globalThis.nextSignal = () => new Promise((resolve) => {
              const timer = setTimeout(() => resolve("timeout"), 2000);
              globalThis.waiters.push(() => { clearTimeout(timer); resolve("ok"); });
            });
            process.on("SIGUSR2", () => {
              globalThis.seen += 1;
              const done = globalThis.waiters.shift();
              if (done) done();
            });
            globalThis.firstWait = globalThis.nextSignal();
            globalThis.result = "ok";
        "#,
    )
    .await;

    rustix::process::kill_process(rustix::process::getpid(), rustix::process::Signal::USR2).unwrap();
    let both = kvik_core::testing::run_module(
        &second,
        "kvik-process-share-2-both",
        "const status = await globalThis.firstWait; globalThis.result = `${status} ${globalThis.seen}`;",
    )
    .await;
    assert_eq!(both, "ok 1");
    assert_eq!(heard_rx.recv().unwrap(), "1");

    drop_tx.send(()).unwrap();
    dropped_rx.recv().unwrap();
    worker.join().unwrap();

    let result = kvik_core::testing::run_module(
        &second,
        "kvik-process-share-2-after-drop",
        r#"
            const next = globalThis.nextSignal();
            process.kill(process.pid, "SIGUSR2");
            const status = await next;
            globalThis.result = `${status} ${globalThis.seen}`;
        "#,
    )
    .await;
    assert_eq!(result, "ok 2");
}
