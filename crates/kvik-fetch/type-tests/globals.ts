// Type checks that each class of `kvik:internal/fetch/globals` matches its global. `tsc -p crates/kvik-fetch/tsconfig.json`
// runs them; nothing executes this file.

import { check } from "../../kvik-core/type-tests/equal.ts";
import type * as Fetch from "../modules/internal/fetch/fetch.ts";
import type * as HeadersModule from "../modules/internal/fetch/headers.ts";

// The classes fit the global declarations of the authors, in this order.
check<
  [typeof HeadersModule.Headers, typeof Fetch.Request, typeof Fetch.Response] extends [
    typeof Headers,
    typeof Request,
    typeof Response,
  ]
    ? true
    : false
>();
