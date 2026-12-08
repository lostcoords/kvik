/** The native module of `fetch`: the HTTP functions. */

declare module "kvik:internal/fetch/native" {
  /** The body of a fetched response. When QuickJS frees it, the connection closes. */
  export interface HttpBody {
    readonly __httpBody: never;
  }

  /** Send one request and create its body. It follows no redirect. */
  export function httpSend(
    method: string,
    url: string,
    headers: readonly (readonly [name: string, value: string])[],
    body: Uint8Array,
  ): HttpBody;

  /**
   * Read the response head as status, status text, and flat header name/value strings. A failure rejects with the error
   * that Node gives as the `cause` of a failed fetch, such as `connect ECONNREFUSED 127.0.0.1:8080`.
   */
  export function httpHead(body: HttpBody): Promise<[status: number, statusText: string, ...headers: string[]]>;

  /** The next chunk of `body`, or `undefined` at the end. It rejects as `httpHead` does. */
  export function httpRead(body: HttpBody): Promise<Uint8Array | undefined>;

  /** Close `body`. Its connection closes too, unless the whole body already arrived. */
  export function httpClose(body: HttpBody): void;
}
