---
title: Runtime & APIs
description: Use familiar Node modules, web globals, and the built-in terminal library in kvik.
---

# Runtime & APIs

kvik is built for Node.js scripts, command-line tools, and terminal apps. Its focus is fast startup and a small footprint for I/O-heavy tools, rather than web servers or sustained computation.

## JavaScript support

kvik supports modern JavaScript, including these [ES2026 additions](https://github.com/tc39/proposals/blob/main/finished-proposals.md):

- `Array.fromAsync` to collect an async iterable or iterable into an array.
- `Error.isError` to identify error objects.
- `Math.sumPrecise` for accurate floating-point summation.
- `Uint8Array` methods to encode and decode base64 and hexadecimal text.
- `Iterator.concat` to combine iterables.
- `JSON.parse` reviver access to the source text of primitive values.
- `Map` and `WeakMap` methods `getOrInsert` and `getOrInsertComputed`.

This is not a claim of complete ES2026 conformance. `Atomics.waitAsync` is not available. The separate `Intl` internationalization API is not provided either.

## Node APIs

`node:*` is kvik's system API. The standard library implements a growing subset of the Node APIs that command-line packages use. Use the familiar module names:

```ts
import { readFile } from "node:fs/promises";
import { join } from "node:path";
import { execFile } from "node:child_process";
```

These module families are available. This is not a claim that every export or option in each Node module is implemented.

| Work | Modules |
| --- | --- |
| Files and paths | `node:fs`, `node:fs/promises`, `node:path`, `node:path/posix`, `node:path/win32` |
| Processes and the system | `node:process`, `node:child_process`, `node:os` |
| Terminal I/O | `node:tty`, `node:readline`, `node:readline/promises` |
| Networking | `node:net` |
| Data and streams | `node:buffer`, `node:stream`, `node:stream/promises`, `node:string_decoder` |
| Utilities | `node:events`, `node:util`, `node:util/types`, `node:url`, `node:timers`, `node:timers/promises` |
| Tests | `node:test`, `node:assert`, `node:assert/strict` |

`process`, `Buffer`, and timers are globals too. System errors use Node-style fields such as `code`, `errno`, and `syscall`.

Compatibility is still in progress. Test the packages and code paths that your tool uses; kvik is not a drop-in replacement for every Node application. Native Node addons are not supported.

## Web APIs

The runtime includes `fetch`, `Headers`, `Request`, `Response`, `URL`, `URLSearchParams`, `TextEncoder`, `TextDecoder`, web streams, events, and abort signals.

```ts
const response = await fetch("https://example.com");

if (!response.ok) {
  throw new Error(`HTTP ${response.status}`);
}

console.log(await response.text());
```

## Modules and TypeScript

Use ES modules with `import` and `export`, including top-level `await`. CommonJS modules and packages in `node_modules` are supported too. A package's `type`, `exports`, and `imports` fields participate in resolution.

kvik strips erasable TypeScript syntax; it does not type-check the program. Features that need generated JavaScript, such as enums, namespaces, and parameter properties, are not supported. Set `erasableSyntaxOnly: true` in your TypeScript configuration to catch these before running.

kvik does not bundle a TypeScript compiler or resolve `tsconfig.json` path aliases.

For JSON, use an import attribute:

```ts
import config from "./config.json" with { type: "json" };

console.log(config);
```

## Terminal interfaces

[`kvik:tui`](/docs/tui) adds what Node does not provide: a terminal screen, input events, a frame loop, drawing, and layout helpers. Rust handles the cell grid and writes only the changed parts of the screen.

The CLI helper library is work in progress. For current command-line tools, read arguments through `process.argv` and use Node APIs for files, processes, and terminal I/O.

## Packages

kvik resolves packages from `node_modules`, including directories installed by other package managers. A built-in package installer is in development; `kvik install` is not available yet.

Package compatibility depends on the APIs the package uses. In particular, do not assume that native addons, framework tooling, or the full Node server ecosystem will work.


## Implementation details

kvik uses [QuickJS-NG](https://github.com/quickjs-ng/quickjs) to execute JavaScript and tokio for I/O. The bundled engine is v0.18.0 plus 48 commits, at `d06a85c11f3cb8827be25414bcfe14eca40faf4e`. See the [engine version file](https://github.com/lostcoords/kvik/blob/site/crates/kvik-engine-sys/quickjs/VERSION) and [upstream language support](https://quickjs-ng.github.io/quickjs/es_features/) for more information.
