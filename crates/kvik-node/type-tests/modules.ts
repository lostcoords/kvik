import type { Conforms } from "../../kvik-core/type-tests/conforms.ts";
import { check } from "../../kvik-core/type-tests/equal.ts";
import type * as AsyncHooks from "../modules/node/async_hooks.ts";
import type * as Buffer from "../modules/node/buffer.ts";
import type * as Events from "../modules/node/events.ts";
import type * as Path from "../modules/node/path.ts";
import type * as StreamPromises from "../modules/node/stream/promises.ts";
import type * as Stream from "../modules/node/stream.ts";
import type * as Url from "../modules/node/url.ts";

check<Conforms<typeof AsyncHooks, typeof import("node:async_hooks")>>();
check<Conforms<typeof Buffer, typeof import("node:buffer")>>();
check<Conforms<typeof Events, typeof import("node:events")>>();
check<Conforms<typeof Path, typeof import("node:path")>>();
check<Conforms<typeof Stream, typeof import("node:stream")>>();
check<Conforms<typeof StreamPromises, typeof import("node:stream/promises")>>();
check<Conforms<typeof Url, typeof import("node:url")>>();
