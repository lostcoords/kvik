/** The globals of the Fetch Standard: `fetch`, `Headers`, `Request`, and `Response`, loaded at their first use. */

import { lazy } from "kvik:internal/web/globals";

lazy("kvik:internal/fetch/fetch", ["fetch", "Request", "Response"]);
lazy("kvik:internal/fetch/headers", ["Headers"]);
