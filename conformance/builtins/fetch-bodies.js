// fetch: stream request bodies, a request made from another request, aborts during the body, and data: URLs.
import http from "node:net";

const show = (e) => `${e.name}: ${e.message}${e.cause ? ` cause=${e.cause.name}: ${e.cause.message}` : ""}`;
const check = async (label, run) => {
  try {
    console.log(label, await run());
  } catch (e) {
    console.log(label, show(e));
  }
};
/** A server that answers each request with its method, its length or chunked framing, and its body. */
const server = await new Promise((resolve) => {
  const s = http.createServer((socket) => {
    let data = "";
    socket.on("data", (chunk) => {
      data += chunk;
      const end = data.indexOf("\r\n\r\n");
      if (end === -1) return;
      const head = data.slice(0, end);
      let body = data.slice(end + 4);
      const length = /content-length: (\d+)/i.exec(head);
      const chunked = /transfer-encoding: chunked/i.test(head);
      if (length && body.length < Number(length[1])) return;
      if (chunked) {
        if (!body.endsWith("0\r\n\r\n")) return;
        body = body.replace(/(^|\r\n)[0-9a-f]+\r\n/gi, "").replace(/\r\n$/, "");
      }
      const reply = `${head.split(" ")[0]} ${length ? "length" : chunked ? "chunked" : "none"} ${body}`;
      socket.end(`HTTP/1.1 200 OK\r\nContent-Length: ${reply.length}\r\nConnection: close\r\n\r\n${reply}`);
      data = "";
    });
  });
  s.listen(0, "127.0.0.1", () => resolve(s));
});
const url = `http://127.0.0.1:${server.address().port}/`;
const streamOf = (...chunks) =>
  new ReadableStream({
    start(controller) {
      for (const chunk of chunks) controller.enqueue(new TextEncoder().encode(chunk));
      controller.close();
    },
  });
const body = async (response) => (await response.text()).replace(/ (length|chunked) /, " <framing> ");

await check("stream body", async () =>
  body(await fetch(url, { method: "POST", body: streamOf("a", "b"), duplex: "half" })),
);
await check("request from stream request", async () => {
  const first = new Request(url, { method: "POST", body: streamOf("c"), duplex: "half" });
  const second = new Request(first);
  return [first.bodyUsed, second.body !== null, await body(await fetch(second))].join(" ");
});
await check("used stream request", async () => {
  const request = new Request(url, { method: "POST", body: streamOf("d"), duplex: "half" });
  await request.text();
  return fetch(request);
});
await check("erroring stream", () =>
  fetch(url, {
    method: "POST",
    duplex: "half",
    body: new ReadableStream({
      pull(controller) {
        controller.error(new Error("boom"));
      },
    }),
  }),
);
await check("abort during a stream body", async () => {
  const controller = new AbortController();
  setTimeout(() => controller.abort(), 20);
  return fetch(url, { method: "POST", duplex: "half", body: new ReadableStream(), signal: controller.signal });
});
await check("scheme with a stream body leaves it unlocked", async () => {
  const stream = streamOf("e");
  await fetch("ftp://127.0.0.1/", { method: "POST", body: stream, duplex: "half" }).catch(() => {});
  return stream.locked;
});
await check("data text", async () => {
  const response = await fetch("data:,hello%20world");
  return [response.status, response.statusText, response.headers.get("content-type"), await response.text()].join("|");
});
await check("data base64", async () => {
  const response = await fetch("data:application/json;base64,eyJhIjoxfQ==");
  return [response.headers.get("content-type"), JSON.stringify(await response.json())].join("|");
});
await check("data without comma", () => fetch("data:nothing"));
server.close();
