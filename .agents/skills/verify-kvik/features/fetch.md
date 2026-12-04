# fetch

The global `fetch` of the web gives a `Response` with `status`, `headers`, and the body, over HTTP and HTTPS.

## Sub-features

- `fetch-local` reads the status, a header, and the body from a local HTTP server.
- `fetch-https` reads a public HTTPS page.

## How to get to it (user POV)

- `await fetch(url)` in a program run by `kvik run`, with no import.

## Driving it with verify-kvik

Preconditions: `python3`. Network for `fetch-https`.

- **Local server.** Start `$V serve` as a background job (it serves `hello from verify-kvik` on port 8766 until you
  stop the job), then:
  ```sh
  W=$($V workdir fetch)
  cat >"$W/local.ts" <<'EOF'
  const response = await fetch("http://127.0.0.1:8766/");
  console.log(response.status, response.headers.get("content-type"), await response.text());
  EOF
  $V drive fetch --expect-code 0 -- kvik run local.ts
  ```
  stdout is `200 text/html hello from verify-kvik`. Stop the job afterwards.
- **HTTPS.** `printf 'const response = await fetch("https://example.com/");\nconsole.log(response.status, (await response.text()).includes("Example Domain"));\n' >"$W/https.ts"`,
  then `$V drive fetch --expect-code 0 -- kvik run https.ts`. stdout is `200 true`.

## Gotchas

- `fetch-https` needs network; without it, report it as not driven, with the error.
