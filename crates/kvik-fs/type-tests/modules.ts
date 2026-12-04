import type { Conforms } from "../../kvik-core/type-tests/conforms.ts";
import { check } from "../../kvik-core/type-tests/equal.ts";
import type * as Fs from "../modules/runtime/fs.ts";

check<Conforms<typeof Fs, typeof import("kvik:fs")>>();
