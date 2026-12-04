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

  /** A connection to a Unix socket. When QuickJS frees it, the socket closes. */
  export interface NetConnection {
    readonly __netConnection: never;
  }

  /** A listener on a Unix socket. When QuickJS frees it, the listener closes and removes its socket file. */
  export interface NetListener {
    readonly __netListener: never;
  }

  /**
   * Connect to the socket at `path`. A failure rejects with `{ code, message }`, where `code` is a POSIX name or
   * `undefined`. A stop rejects with `{ cancelled: true }`.
   */
  export function netConnect(path: string): Operation<NetConnection>;

  /** The next chunk from the peer, or `undefined` at the end. It rejects as `netConnect` does, and a closed connection as a stop. */
  export function netRead(connection: NetConnection): Promise<Uint8Array<ArrayBuffer> | undefined>;

  /** Write each byte of `bytes`. A closed connection rejects as a stop does. */
  export function netWrite(connection: NetConnection, bytes: Uint8Array): Promise<void>;

  /** Close `connection`. Each pending read and write then rejects as a stop does. */
  export function netClose(connection: NetConnection): void;

  /** Listen at `path`. An existing path stays as it is. A failure throws `{ code, message }`. */
  export function netListen(path: string): NetListener;

  /** The next connection to `listener`. A closed listener rejects as a stop does. */
  export function netAccept(listener: NetListener): Promise<NetConnection>;

  /**
   * Close `listener`, and remove its socket file. Each pending accept then rejects as a stop does. A second call does
   * nothing. A failed removal throws `{ code, message }`.
   */
  export function netUnlisten(listener: NetListener): void;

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
