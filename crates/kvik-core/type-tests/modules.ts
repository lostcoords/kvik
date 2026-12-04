import type * as Errors from "../modules/runtime/errors.ts";
import type { Conforms } from "./conforms.ts";
import { check } from "./equal.ts";

check<Conforms<typeof Errors, typeof import("kvik:errors")>>();
