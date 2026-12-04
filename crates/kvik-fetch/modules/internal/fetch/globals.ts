/** The globals of the Fetch Standard: `fetch`, `Headers`, `Request`, and `Response`. `kvik_fetch::install` imports it. */

import { fetch, Request, Response } from "kvik:internal/fetch/fetch";
import { Headers } from "kvik:internal/fetch/headers";
import { define } from "kvik:internal/web/globals";

define({ Headers, Request, Response, fetch: fetch satisfies typeof globalThis.fetch });
