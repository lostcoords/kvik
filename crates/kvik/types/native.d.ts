// The general native module of kvik: Rust functions for the built-in modules (crates/kvik/src/native). A tuple argument
// crosses as JSON, so an `undefined` item reaches Rust as `null`, and an optional item can take `undefined`.

// The general natives, which kvik keeps: the file system, HTTP, processes, sockets, URLs, the console.
declare module "kvik:internal/native" {
  /** The UTF-8 bytes of `text`, a well-formed string. */
  export function encodeText(text: string): Uint8Array;

  /**
   * The UTF-8 text of `bytes`. A fatal decode throws a `TypeError` at an invalid sequence. With `stream`, `rest`
   * counts the bytes of an incomplete sequence at the end, which stay undecoded.
   */
  export function decodeText(
    bytes: Uint8Array,
    fatal: boolean,
    stream: boolean,
  ): { readonly text: string; readonly rest: number };

  /** The values of the getters of a `URL`. */
  export interface UrlParts {
    readonly href: string;
    readonly origin: string;
    readonly protocol: string;
    readonly username: string;
    readonly password: string;
    readonly host: string;
    readonly hostname: string;
    readonly port: string;
    readonly pathname: string;
    readonly search: string;
    readonly hash: string;
  }

  /** The components of a `URL` that `updateUrl` sets. */
  export type UrlComponent =
    | "protocol"
    | "username"
    | "password"
    | "host"
    | "hostname"
    | "port"
    | "pathname"
    | "search"
    | "hash";

  /** The URL of `input` against `base`, or `undefined` when `input` or `base` is not valid. */
  export function parseUrl(input: string, base: string | undefined): UrlParts | undefined;

  /** The URL `href` after the setter of `component` with `value`. These setters take each value. */
  export function updateUrl(href: string, component: "pathname" | "search" | "hash", value: string): UrlParts;

  /** The URL `href` after the setter of `component` with `value`, or `undefined` when the setter refuses `value`. */
  export function updateUrl(href: string, component: UrlComponent, value: string): UrlParts | undefined;

  /** The name-value pairs of `text`, an `application/x-www-form-urlencoded` string. */
  export function parseQuery(text: string): [name: string, value: string][];

  /** The `application/x-www-form-urlencoded` string of `pairs`. */
  export function serializeQuery(pairs: readonly (readonly [name: string, value: string])[]): string;

  /** The body of a fetched response. When QuickJS frees it, the connection closes. */
  export interface HttpBody {
    readonly __httpBody: never;
  }

  /** The head of a fetched response, and its body. Each header string holds one character for each byte. */
  export interface HttpHead {
    readonly status: number;
    readonly statusText: string;
    readonly headers: [name: string, value: string][];
    readonly body: HttpBody;
  }

  /**
   * Send one request and give its head. It follows no redirect. A failure rejects with `{ code, message }`, and a stop
   * with `{ cancelled: true }`.
   */
  export function httpSend(
    method: string,
    url: string,
    headers: readonly (readonly [name: string, value: string])[],
    body: Uint8Array,
  ): Operation<HttpHead>;

  /** The next chunk of `body`, or `undefined` at the end. It rejects as `httpSend` does. */
  export function httpRead(body: HttpBody): Operation<Uint8Array | undefined>;

  /** Close `body`. Its connection closes too, unless the whole body already arrived. */
  export function httpClose(body: HttpBody): void;

  /** Wait until the runtime of the thread has nothing to run, for a test. */
  export function testWaitForSettled(): Promise<undefined>;

  /** Send an entry of `console` to the console function of the host. */
  export function writeConsole(level: "debug" | "info" | "warn" | "error", text: string): void;

  /** One operation in flight: its promise, and the function that asks it to stop. */
  export interface Operation<T> {
    readonly promise: Promise<T>;
    readonly cancel: () => void;
  }
}
