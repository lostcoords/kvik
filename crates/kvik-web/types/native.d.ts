declare module "kvik:internal/web/native" {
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

  /**
   * The terminal columns of `text`, as `util.inspect` of Node counts them for each code point: 2 for a wide East Asian
   * character or an emoji, 0 for a control or a combining character, and 1 for the rest.
   */
  export function textWidth(text: string): number;

  /** The values of the getters of a `URL` in their fixed order. */
  export type UrlParts = readonly [
    href: string,
    origin: string,
    protocol: string,
    username: string,
    password: string,
    host: string,
    hostname: string,
    port: string,
    pathname: string,
    search: string,
    hash: string,
  ];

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

  /** The state of `promise`, and its value or its reason once it settled. A rejected promise stays unhandled. */
  export function promiseState(
    promise: Promise<unknown>,
  ): { readonly state: "pending" } | { readonly state: "fulfilled" | "rejected"; readonly value: unknown };
}
