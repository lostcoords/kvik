/** The bare names of the modules of Node: `import path from "path"` is `import path from "node:path"`. */

declare module "buffer" {
  export * from "node:buffer";
  export { default } from "node:buffer";
}

declare module "path" {
  export * from "node:path";
  export { default } from "node:path";
}

declare module "path/posix" {
  export * from "node:path/posix";
  export { default } from "node:path/posix";
}

declare module "url" {
  export * from "node:url";
  export { default } from "node:url";
}

declare module "async_hooks" {
  export * from "node:async_hooks";
  export { default } from "node:async_hooks";
}

declare module "events" {
  export * from "node:events";
  export { default } from "node:events";
}

declare module "stream" {
  export * from "node:stream";
  export { default } from "node:stream";
}

declare module "stream/promises" {
  export * from "node:stream/promises";
  export { default } from "node:stream/promises";
}

declare module "util" {
  export * from "node:util";
  export { default } from "node:util";
}

declare module "util/types" {
  export * from "node:util/types";
  export { default } from "node:util/types";
}
