# fetch

The global `fetch` of the web: it gives a `Response` with `status`, `headers`, and the body (`text`, `json`,
`arrayBuffer`, a stream). It follows redirects, speaks HTTPS with the certificates of the system, and rejects a
failed connection with `TypeError: fetch failed`.

## Sub-features

- `fetch-local` reads the status, a header, and the body from a local HTTP server.
- `fetch-https` reads a public HTTPS page.
- `fetch-refused` rejects a refused connection with `TypeError: fetch failed`.

## How to get to it (user POV)

- `await fetch(url)` in a program run by `kvik run`, with no import.

## Driving it with verify-kvik

Preconditions:

- Baseline of the map. `python3` and `curl` for `$V serve`. Network for `fetch-https` only.

- **Local server.** Start the server, then fetch it:
  ```sh
  $V serve
  W=$($V workdir fetch)
  cat >"$W/local.ts" <<'EOF'
  const response = await fetch("http://127.0.0.1:8766/");
  console.log(response.status, response.headers.get("content-type"), await response.text());
  EOF
  $V drive fetch --expect-code 0 -- kvik run local.ts
  ```
  stdout is `200 text/html hello from verify-kvik`.
- **HTTPS.** `printf 'const response = await fetch("https://example.com/");\nconsole.log(response.status, (await response.text()).includes("Example Domain"));\n' >"$W/https.ts"`
  and `$V drive fetch --expect-code 0 -- kvik run https.ts`. stdout is `200 true`.
- **Refused.** `printf 'try { await fetch("http://127.0.0.1:1/"); } catch (error) { console.log((error as Error).name, (error as Error).message); }\n' >"$W/refused.ts"`
  and `$V drive fetch --expect-code 0 -- kvik run refused.ts`. stdout is `TypeError fetch failed`.

## Gotchas

- `$V serve` uses port 8766; a second run side by side takes `$V serve --port 8767` and that port in the program.
- The HTTPS case depends on the network and on example.com. Without network, report `fetch-https` as not driven, with
  the error text; do not prove it with the local server.
- The python server answers `text/html` for `index.html`; the `content-type` text is the server's, not kvik's.
