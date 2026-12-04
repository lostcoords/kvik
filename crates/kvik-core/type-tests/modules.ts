// Type checks that `kvik:errors` matches its declaration. `tsc -p crates/kvik-core/tsconfig.json` runs them; nothing
// executes this file.

import type * as Errors from "../modules/runtime/errors.ts";
import type { Conforms } from "./conforms.ts";
import { check } from "./equal.ts";

check<Conforms<typeof Errors, typeof import("kvik:errors")>>();
