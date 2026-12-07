//! `kvik:net` fails and closes as Deno does: the classes of `kvik:errors` with the POSIX `code`, and `BadResource` and
//! `Interrupted` after a close.

#[tokio::test(flavor = "local")]
async fn a_failure_and_a_close_give_the_errors_of_deno() {
    // External: a socket path has at most 104 bytes on macOS, and its temporary folder is longer.
    let folder = std::path::PathBuf::from(format!("/tmp/kvik-net-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    drop(std::os::unix::net::UnixListener::bind(folder.join("dead.sock")).unwrap());
    let runtime = kvik_core::testing::runtime("kvik-net-errors");
    kvik_web::install(&runtime).await.unwrap();
    kvik_net::install(&runtime).await.unwrap();

    let source = r#"
        import * as errors from "kvik:errors";
        import { connect, listen } from "kvik:net";
        const at = (name) => `FOLDER/${name}`;
        const show = (error) => `${error instanceof errors[error.name] ? "class" : "other"} ${error.name} ${error.code} ${error.message}`;
        const nameAndCode = (error) => `${error.name} ${error.code}`;
        const lines = [];

        lines.push(await connect({ transport: "unix", path: at("none.sock") }).then(() => "connected", show));
        lines.push(await connect({ transport: "unix", path: at("dead.sock") }).then(() => "connected", nameAndCode));

        const listener = listen({ transport: "unix", path: at("server.sock") });
        try { listen({ transport: "unix", path: at("server.sock") }); } catch (error) { lines.push(nameAndCode(error)); }

        const client = await connect({ transport: "unix", path: at("server.sock") });
        const peer = await listener.accept();
        const reader = client.readable.getReader();
        const pendingRead = reader.read().then(() => "read", show);
        const pendingWrite = client.write(new Uint8Array(64 * 1024 * 1024)).then(() => "written", show);
        client.close();
        lines.push(await pendingRead);
        lines.push(await pendingWrite);
        lines.push(await client.write(new Uint8Array(1)).then(() => "written", show));
        try { client.close(); } catch (error) { lines.push(show(error)); }
        { using disposed = client; }
        lines.push("using after close");

        const second = await connect({ transport: "unix", path: at("server.sock") });
        const secondPeer = await listener.accept();
        await second.readable.cancel();
        lines.push(await second.write(new Uint8Array(1)).then(() => "written", show));
        lines.push(JSON.stringify(await secondPeer.readable.getReader().read()));
        try { secondPeer.close(); } catch (error) { lines.push(`after the end: ${show(error)}`); }

        const third = await connect({ transport: "unix", path: at("server.sock") });
        const thirdPeer = await listener.accept();
        thirdPeer.close();
        lines.push(await third.write(new Uint8Array(100)).then(() => "written", nameAndCode));
        third.close();

        const pendingAccept = listener.accept().then(() => "accepted", show);
        listener.close();
        lines.push(await pendingAccept);
        lines.push(await listener.accept().then(() => "accepted", show));
        try { listener.close(); } catch (error) { lines.push(show(error)); }
        peer.close();
        globalThis.result = lines.join("\n");
    "#
    .replace("FOLDER", &folder.display().to_string());
    let result = kvik_core::testing::run_module(&runtime, "kvik-net-errors", &source).await;
    tokio::time::timeout(std::time::Duration::from_secs(5), runtime.wait_for_idle())
        .await
        .expect("a closed listener and closed connections keep nothing alive");
    std::fs::remove_dir_all(&folder).unwrap();

    assert_eq!(
        result.lines().collect::<Vec<_>>(),
        [
            "class NotFound ENOENT No such file or directory (os error 2)",
            "ConnectionRefused ECONNREFUSED",
            "AddrInUse EADDRINUSE",
            "class BadResource undefined The stream's underlying resource was closed or consumed",
            "class Interrupted EINTR operation canceled",
            "class BadResource undefined Bad resource ID",
            "class BadResource undefined Bad resource ID",
            "using after close",
            "class BadResource undefined Bad resource ID",
            r#"{"done":true}"#,
            "after the end: class BadResource undefined Bad resource ID",
            "BrokenPipe EPIPE",
            "class BadResource undefined Listener has been closed",
            "class BadResource undefined Listener has been closed",
            "class BadResource undefined Bad resource ID",
        ]
    );
}
