// Type checks that `kvik:test` and `kvik:assert` match their declarations. `tsc -p crates/kvik-test/tsconfig.json`
// runs them; nothing executes this file.

import type { Conforms } from "../../kvik-core/type-tests/conforms.ts";
import { check } from "../../kvik-core/type-tests/equal.ts";
import type * as Assert from "../modules/runtime/assert.ts";
import type * as Test from "../modules/runtime/test.ts";

check<Conforms<typeof Assert, typeof import("kvik:assert")>>();
check<Conforms<typeof Test, typeof import("kvik:test")>>();
