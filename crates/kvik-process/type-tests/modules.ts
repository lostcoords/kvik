import type { Conforms } from "../../kvik-core/type-tests/conforms.ts";
import { check } from "../../kvik-core/type-tests/equal.ts";
import type * as ChildProcess from "../modules/node/child_process.ts";
import type * as NodeProcess from "../modules/node/process.ts";
import type * as Tty from "../modules/node/tty.ts";
import type * as Process from "../modules/runtime/process.ts";

check<Conforms<typeof Process, typeof import("kvik:process")>>();
check<Conforms<typeof NodeProcess, typeof import("node:process")>>();
check<Conforms<typeof ChildProcess, typeof import("node:child_process")>>();
check<Conforms<typeof Tty, typeof import("node:tty")>>();
