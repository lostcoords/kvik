import { check } from "../../kvik-core/type-tests/equal.ts";
import type * as Fetch from "../modules/internal/fetch/fetch.ts";
import type * as HeadersModule from "../modules/internal/fetch/headers.ts";

check<
  [typeof HeadersModule.Headers, typeof Fetch.Request, typeof Fetch.Response] extends [
    typeof Headers,
    typeof Request,
    typeof Response,
  ]
    ? true
    : false
>();
