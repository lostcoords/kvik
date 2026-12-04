// The native module of `fetch`: the HTTP functions of crates/kvik-fetch/src/http.rs. A tuple argument crosses as JSON,
// so an `undefined` item reaches Rust as `null`, and an optional item can take `undefined`.

declare module "kvik:internal/fetch/native" {
  import type { Operation } from "kvik:internal/native";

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
}
