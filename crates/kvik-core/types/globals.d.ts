/** What the host tells a module of itself, with the field names of Node. */
interface ImportMeta {
  readonly url: string;
  readonly filename?: string;
  readonly dirname?: string;
  readonly main: boolean;
  readonly resolve?: (specifier: string) => string;
}

declare module "*.md" {
  const text: string;
  export default text;
}

declare module "*.txt" {
  const text: string;
  export default text;
}

interface Timeout extends Disposable {
  ref: () => this;
  unref: () => this;
  hasRef: () => boolean;
  refresh: () => this;
  close: () => this;
  [Symbol.toPrimitive]: () => number;
}

interface Immediate extends Disposable {
  ref: () => this;
  unref: () => this;
  hasRef: () => boolean;
}

declare function setTimeout<A extends unknown[]>(callback: (...args: A) => void, delay?: number, ...args: A): Timeout;
// biome-ignore lint/suspicious/noConfusingVoidType: a callback with one ignored parameter runs with no arguments.
declare function setTimeout(callback: (_: void) => void, delay?: number): Timeout;
declare function setInterval<A extends unknown[]>(callback: (...args: A) => void, delay?: number, ...args: A): Timeout;
declare function clearTimeout(timer?: Timeout | string | number | null): void;
declare function clearInterval(timer?: Timeout | string | number | null): void;
declare function setImmediate<A extends unknown[]>(callback: (...args: A) => void, ...args: A): Immediate;
declare function clearImmediate(immediate?: Immediate | null): void;
declare function reportError(error: unknown): void;
declare function queueMicrotask(callback: () => void): void;
declare function atob(data: string): string;
declare function btoa(data: string): string;

interface DOMException extends Error {
  readonly name: string;
  readonly message: string;
  readonly code: number;
}

declare var DOMException: {
  readonly prototype: DOMException;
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

interface ErrorConstructor {
  captureStackTrace: (target: object, hide?: (...args: never[]) => unknown) => void;
  stackTraceLimit: number;
}
