---
title: Runtime & APIs
description: Use familiar Node modules, web globals, and the built-in terminal library in kvik.
---

# Runtime & APIs

kvik uses [QuickJS-NG](https://github.com/quickjs-ng/quickjs) to execute JavaScript and tokio for I/O. It is built for command-line tools, automation, and terminal interfaces.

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
| Data and streams | `node:buffer`, `node:stream`, `node:stream/promises`, `node:stream/consumers`, `node:stream/web`, `node:string_decoder` |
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

kvik strips types from TypeScript; it does not type-check the program. It does not bundle a TypeScript compiler or resolve `tsconfig.json` path aliases.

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
