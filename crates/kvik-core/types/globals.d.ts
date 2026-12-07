/** What the host tells a module of itself, with the field names of Node, Deno, and Bun. A path keeps its links. */
interface ImportMeta {
  /** The `file:` URL of the module, or its built-in name, such as `node:fs`. */
  readonly url: string;
  /** The absolute path of the module file. A built-in module has none, as a remote module has none in Deno. */
  readonly filename?: string;
  /** The absolute folder of the module file. A built-in module has none, as a remote module has none in Deno. */
  readonly dirname?: string;
  /** `true` in the main module of the program, as in Deno: the file of `kvik run`. */
  readonly main: boolean;
}

/** Run `callback` once after `delay` milliseconds with `args`. A missing, negative, or not finite delay is 0. */
declare function setTimeout<A extends unknown[]>(callback: (...args: A) => void, delay?: number, ...args: A): number;
// biome-ignore lint/suspicious/noConfusingVoidType: a callback with one ignored parameter, such as the `resolve` of a promise, runs with no arguments.
declare function setTimeout(callback: (_: void) => void, delay?: number): number;
/** Run `callback` every `delay` milliseconds until `clearInterval`. `setTimeout` and `setInterval` share one id space. */
declare function setInterval<A extends unknown[]>(callback: (...args: A) => void, delay?: number, ...args: A): number;
/** Stop a timer. An unknown id does nothing. */
declare function clearTimeout(id?: number): void;
/** Stop a timer. An unknown id does nothing. */
declare function clearInterval(id?: number): void;
/** Run `callback` with `args` in the immediates phase of the next turn of the loop, after the I/O callbacks. */
declare function setImmediate<A extends unknown[]>(callback: (...args: A) => void, ...args: A): number;
/** Stop an immediate. An unknown id does nothing. */
declare function clearImmediate(id?: number): void;

/** Report `error` as a fault of the runtime without a throw, as the web `reportError` does. */
declare function reportError(error: unknown): void;

/** The error of the web platform that QuickJS-NG adds, for example an `AbortError` or a `TimeoutError`. */
interface DOMException extends Error {
  readonly name: string;
  readonly message: string;
  /** The legacy code of the name, for example 20 for `AbortError`, or 0. */
  readonly code: number;
}

declare var DOMException: {
  readonly prototype: DOMException;
  /** The default message is empty, and the default name is `Error`. */
  new (message?: string, name?: string): DOMException;
  readonly INDEX_SIZE_ERR: 1;
  readonly DOMSTRING_SIZE_ERR: 2;
  readonly HIERARCHY_REQUEST_ERR: 3;
  readonly WRONG_DOCUMENT_ERR: 4;
  readonly INVALID_CHARACTER_ERR: 5;
  readonly NO_DATA_ALLOWED_ERR: 6;
  readonly NO_MODIFICATION_ALLOWED_ERR: 7;
  readonly NOT_FOUND_ERR: 8;
  readonly NOT_SUPPORTED_ERR: 9;
  readonly INUSE_ATTRIBUTE_ERR: 10;
  readonly INVALID_STATE_ERR: 11;
  readonly SYNTAX_ERR: 12;
  readonly INVALID_MODIFICATION_ERR: 13;
  readonly NAMESPACE_ERR: 14;
  readonly INVALID_ACCESS_ERR: 15;
  readonly VALIDATION_ERR: 16;
  readonly TYPE_MISMATCH_ERR: 17;
  readonly SECURITY_ERR: 18;
  readonly NETWORK_ERR: 19;
  readonly ABORT_ERR: 20;
  readonly URL_MISMATCH_ERR: 21;
  readonly QUOTA_EXCEEDED_ERR: 22;
  readonly TIMEOUT_ERR: 23;
  readonly INVALID_NODE_TYPE_ERR: 24;
  readonly DATA_CLONE_ERR: 25;
};

/** Run `callback` as a microtask: after the current script, before the next timer. */
declare function queueMicrotask(callback: () => void): void;
/** The binary string of the base64 text `data`. A text that is not base64 throws a `DOMException`. */
declare function atob(data: string): string;
/** The base64 text of the binary string `data`. A character above U+00FF throws a `DOMException`. */
declare function btoa(data: string): string;
