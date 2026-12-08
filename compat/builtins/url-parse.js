// The WHATWG URL class.
const urls = [
  "https://user:pw@example.com:8080/a/b/../c?x=1&y=2#frag",
  "http://EXAMPLE.com",
  "file:///a/b c",
  "mailto:a@b.c",
  "https://example.com/a b?q=ü#é",
  "http://[::1]:3000/",
  "HTTP://a.com:80/",
  "blob:https://a.com/uuid",
  "data:text/plain,hi",
];
for (const input of urls) {
  const url = new URL(input);
  console.log(
    url.href,
    url.protocol,
    url.host,
    url.hostname,
    url.port,
    url.pathname,
    url.search,
    url.hash,
    url.origin,
    url.username,
    url.password,
  );
}
console.log(new URL("../x?q#h", "https://a.com/b/c/d").href, new URL("//b.com/p", "https://a.com").href);
console.log(URL.canParse("nope"), URL.canParse("a:b"), URL.canParse("/x", "http://a"));
const url = new URL("https://a.com/p");
url.searchParams.set("k", "v w");
url.hash = "h";
url.pathname = "/q r";
url.port = "81";
console.log(url.href, url.toString(), JSON.stringify(url), String(url));
try {
  new URL("nope");
} catch (error) {
  console.log(error.name, error.code, error.message, error instanceof TypeError);
}
