//! The life of the sockets of `node:net`: what keeps the process alive, and what a close leaves on disk. The parity
//! of the events and the errors with Node is in the conformance suite.
#![expect(clippy::unwrap_used, reason = "a test fails by panicking")]

/// A runtime with the modules that `node:net` builds on.
async fn runtime(name: &str) -> kvik_core::Runtime {
    let runtime = kvik_core::testing::runtime(name);
    kvik_web::install(&runtime).await.unwrap();
    kvik_node::install(&runtime).await.unwrap();
    kvik_net::install(&runtime).await.unwrap();
    runtime
}

#[tokio::test(flavor = "local")]
async fn a_closed_server_and_destroyed_sockets_keep_nothing_alive_and_leave_no_socket_file() {
    // External: a socket path has at most 104 bytes on macOS, and its temporary folder is longer.
    let path = format!("/tmp/kvik-net-{}.sock", std::process::id());
    let runtime = runtime("kvik-net-life").await;
    let source = r#"
        import net from "node:net";
        import { once } from "node:events";
        const lines = [];
        const unix = net.createServer((socket) => socket.resume()).listen("PATH");
        await once(unix, "listening");
        const tcp = net.createServer((socket) => socket.resume()).listen(0, "127.0.0.1");
        await once(tcp, "listening");
        const clients = [net.connect("PATH"), net.connect(tcp.address().port, "127.0.0.1")];
        await Promise.all(clients.map((client) => once(client, "connect")));
        for (const client of clients) client.write(new Uint8Array(64 * 1024 * 1024));
        for (const client of clients) client.destroy();
        lines.push((await Promise.all(clients.map((client) => once(client, "close")))).join(","));
        unix.close();
        tcp.close();
        await Promise.all([once(unix, "close"), once(tcp, "close")]);
        lines.push(String(unix.address()));
        globalThis.result = lines.join("\n");
    "#
    .replace("PATH", &path);
    let result = kvik_core::testing::run_module(&runtime, "kvik-net-life", &source).await;
    tokio::time::timeout(std::time::Duration::from_secs(5), runtime.wait_for_idle())
        .await
        .expect("a closed server and destroyed sockets keep nothing alive");

    assert_eq!(result, "false,false\nnull");
    assert!(
        !std::path::Path::new(&path).exists(),
        "the close of a Unix server removes its socket file"
    );
}
