import type { Conforms } from "../../kvik-core/type-tests/conforms.ts";
import { check } from "../../kvik-core/type-tests/equal.ts";
import type * as Test from "../modules/node/test.ts";

check<Conforms<typeof Test, typeof import("node:test")>>();
