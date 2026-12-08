// fetch, Request, Response, Headers, and URL: the class, the message, the code, and the cause of each error.
const show = (e) =>
  [
    `${e.name}: ${e.message}`,
    e.code === undefined ? "" : `code=${e.code}`,
    e.input === undefined ? "" : `input=${e.input}`,
    e.cause === undefined ? "" : `cause=${e.cause.name}: ${e.cause.message} ${e.cause.code ?? ""}`,
  ]
    .filter(Boolean)
    .join(" ");
const check = async (label, run) => {
  try {
    await run();
    console.log(label, "ok");
  } catch (e) {
    console.log(label, show(e));
  }
};
const used = new Response("x");
await used.text();
const usedRequest = new Request("http://a/", { method: "POST", body: "x" });
await usedRequest.text();
const locked = new ReadableStream();
locked.getReader();

await check("url", () => new URL("nope"));
await check("url base", () => new URL("x", "nope"));
await check("url href", () => {
  new URL("http://a/").href = "nope";
});
await check("request url", () => new Request("nope"));
await check("request creds", () => new Request("http://u:p@a/"));
await check("request method", () => new Request("http://a/", { method: "a b" }));
await check("request forbidden", () => new Request("http://a/", { method: "connect" }));
await check("request redirect", () => new Request("http://a/", { redirect: "x" }));
await check("request get body", () => new Request("http://a/", { body: "x" }));
await check("request used", () => new Request(usedRequest));
await check("request stream no duplex", () => new Request("http://a/", { method: "POST", body: new ReadableStream() }));
await check("request locked", () => new Request("http://a/", { method: "POST", body: locked, duplex: "half" }));
await check("request this", () => Request.prototype.url);
await check("response status", () => new Response("", { status: 99 }));
await check("response status text", () => new Response("", { statusText: "\n" }));
await check("response null body", () => new Response("x", { status: 204 }));
await check("response json", () => Response.json(undefined));
await check("response used", () => used.text());
await check("response locked", () => new Response(locked));
await check("response this", () => Response.prototype.status);
await check("headers init", () => new Headers(5));
await check("headers init name", () => new Headers({ "a b": "1" }));
await check("headers init value", () => new Headers({ a: "x\ny" }));
await check("headers get", () => new Headers().get("a b"));
await check("headers set", () => new Headers().set("a b", "1"));
await check("headers has", () => new Headers().has("a b"));
await check("headers delete", () => new Headers().delete("a b"));
await check("headers set value", () => new Headers().set("a", "x\0"));
await check("headers immutable", () => Response.error().headers.set("a", "1"));
await check("headers this", () => Headers.prototype.get.call({}, "a"));
await check("fetch url", () => fetch("nope"));
await check("fetch scheme", () => fetch("ftp://a/"));
await check("fetch bad port", () => fetch("http://127.0.0.1:1/"));
await check("url receiver", () => Object.getOwnPropertyDescriptor(URL.prototype, "href").get.call({}));
await check("query receiver", () => URLSearchParams.prototype.get.call({}, "a"));
await check("query tuple", () => new URLSearchParams([["a"]]));
await check("query not iterable", () => new URLSearchParams([5]));
await check("headers pair", () => new Headers([["a"]]));
await check("headers not iterable", () => new Headers([5]));
await check("byte string", () => new Headers({ a: "x\u0100" }));
await check("method byte string", () => new Request("http://a/", { method: "G\u0100T" }));
await check("request init", () => new Request("http://a/", 5));
await check("response init", () => new Response(null, 5));
await check("request signal", () => new Request("http://a/", { signal: 5 }));
await check("request mode", () => new Request("http://a/", { mode: "x" }));
await check("request cache", () => new Request("http://a/", { cache: "x" }));
await check("request credentials", () => new Request("http://a/", { credentials: "x" }));
await check("request duplex", () => new Request("http://a/", { duplex: "full" }));
await check("request get locked", () => new Request("http://a/", { body: locked }));
await check("request duplex getter", () => {
  if (new Request("http://a/").duplex !== "half") throw new Error("duplex");
});
await check("fetch file", () => fetch("file:///etc/hosts"));
await check("fetch about", () => fetch("about:blank"));
