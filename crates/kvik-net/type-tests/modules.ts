import type { Conforms } from "../../kvik-core/type-tests/conforms.ts";
import { check } from "../../kvik-core/type-tests/equal.ts";
import type * as Net from "../modules/node/net.ts";

check<Conforms<typeof Net, typeof import("node:net")>>();
