import type { Conforms } from "../../kvik-core/type-tests/conforms.ts";
import { check } from "../../kvik-core/type-tests/equal.ts";
import type * as Promises from "../modules/node/fs/promises.ts";
import type * as Fs from "../modules/node/fs.ts";

check<Conforms<typeof Fs, typeof import("node:fs")>>();
check<Conforms<typeof Promises, typeof import("node:fs/promises")>>();
