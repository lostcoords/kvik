// Type checks that `kvik:fs` matches its declaration. `tsc -p crates/kvik-fs/tsconfig.json` runs them; nothing executes
// this file.

import type { Conforms } from "../../kvik-core/type-tests/conforms.ts";
import { check } from "../../kvik-core/type-tests/equal.ts";
import type * as Fs from "../modules/runtime/fs.ts";

check<Conforms<typeof Fs, typeof import("kvik:fs")>>();
