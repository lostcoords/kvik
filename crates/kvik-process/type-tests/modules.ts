import type { Conforms } from "../../kvik-core/type-tests/conforms.ts";
import { check } from "../../kvik-core/type-tests/equal.ts";
import type * as Process from "../modules/runtime/process.ts";

check<Conforms<typeof Process, typeof import("kvik:process")>>();
