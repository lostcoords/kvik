// Type checks that `kvik:process` matches its declaration. `tsc -p crates/kvik-process/tsconfig.json` runs them;
// nothing executes this file.

import type { Conforms } from "../../kvik-core/type-tests/conforms.ts";
import { check } from "../../kvik-core/type-tests/equal.ts";
import type * as Process from "../modules/runtime/process.ts";

check<Conforms<typeof Process, typeof import("kvik:process")>>();
