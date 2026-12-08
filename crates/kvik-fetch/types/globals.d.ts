/** Fetch globals derived from kvik-fetch modules. */
declare var fetch: typeof import("kvik:internal/fetch/fetch").fetch;
declare var Headers: typeof import("kvik:internal/fetch/headers").Headers;
type Headers = import("kvik:internal/fetch/headers").Headers;
declare var Request: typeof import("kvik:internal/fetch/fetch").Request;
type Request = import("kvik:internal/fetch/fetch").Request;
declare var Response: typeof import("kvik:internal/fetch/fetch").Response;
type Response = import("kvik:internal/fetch/fetch").Response;

type BodyInit = import("kvik:internal/fetch/fetch").BodyInit;
type HeadersInit = import("kvik:internal/fetch/fetch").HeadersInit;
type RequestInfo = import("kvik:internal/fetch/fetch").RequestInfo;
type RequestInit = import("kvik:internal/fetch/fetch").RequestInit;
type RequestRedirect = import("kvik:internal/fetch/fetch").RequestRedirect;
type ResponseInit = import("kvik:internal/fetch/fetch").ResponseInit;
type ResponseType = import("kvik:internal/fetch/fetch").ResponseType;
type Body = import("kvik:internal/fetch/fetch").Body;
