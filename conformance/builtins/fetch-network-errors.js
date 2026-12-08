// fetch: the error of each network failure and of each refused redirect, with the cause that Node gives.
import net from "node:net";

const show = (e) => {
  const c = e.cause;
  const cause = c && [c.name, c.message, c.code, c.errno, c.syscall, c.address, c.port, c.hostname].join("|");
  return `${e.name}: ${e.message} ${cause ?? ""}`.replace(/:\d{4,5}\b/g, ":<port>").replace(/\|\d{4,5}\|/g, "|<port>|");
};
const check = async (label, run) => {
  try {
    const response = await run();
    await response.text();
    console.log(label, "ok");
  } catch (e) {
    console.log(label, show(e));
  }
};
/** A server that answers each connection with `answer`, and its port. */
const serve = (answer) =>
  new Promise((resolve) => {
    const server = net.createServer((socket) => socket.once("data", () => answer(socket, server.address().port)));
    server.listen(0, "127.0.0.1", () => resolve(server));
  });
const closed = await serve(() => {});
const closedPort = closed.address().port;
await new Promise((resolve) => closed.close(resolve));

await check("refused", () => fetch(`http://127.0.0.1:${closedPort}/`));
await check("refused on each address", async () => {
  try {
    await fetch(`http://localhost:${closedPort}/`);
  } catch (e) {
    console.log("refused on each address", e.cause.name, e.cause.code, e.cause.errors?.map((x) => x.syscall).join());
  }
  return new Response("");
});
await check("dns", () => fetch("http://no-such-host.invalid/"));
await check("bad port", () => fetch("http://127.0.0.1:6000/"));
await check("scheme", () => fetch("ftp://127.0.0.1/"));

const servers = [];
const at = async (answer) => {
  const server = await serve(answer);
  servers.push(server);
  return `http://127.0.0.1:${server.address().port}/`;
};
const redirect = (location) => (s) =>
  s.end(`HTTP/1.1 302 Found\r\nLocation: ${location}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n`);
await check("closed before the head", async () => fetch(await at((s) => s.end())));
await check("closed in the body", async () =>
  fetch(await at((s) => s.end("HTTP/1.1 200 OK\r\nContent-Length: 10\r\n\r\nabc"))),
);
await check("redirect error", async () => fetch(await at(redirect("/next")), { redirect: "error" }));
await check("redirect scheme", async () => fetch(await at(redirect("ftp://127.0.0.1/"))));
await check("redirect loop", async () => fetch(await at(redirect("/again"))));
await check("redirect manual", async () => {
  const response = await fetch(await at(redirect("/next")), { redirect: "manual" });
  console.log("redirect manual status", response.status, response.type, response.headers.get("location"));
  return response;
});
for (const server of servers) server.close();
