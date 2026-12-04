// Type checks that `kvik:net` matches its declaration. `tsc -p crates/kvik-net/tsconfig.json` runs them; nothing executes
// this file.

import type { Conforms } from "../../kvik-core/type-tests/conforms.ts";
import { check } from "../../kvik-core/type-tests/equal.ts";
import type * as Net from "../modules/runtime/net.ts";

check<Conforms<typeof Net, typeof import("kvik:net")>>();
