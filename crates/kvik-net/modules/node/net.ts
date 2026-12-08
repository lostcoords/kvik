/**
 * The code of `node:net`: `Socket` and `Server` over TCP and Unix sockets, `connect`, `createConnection`,
 * `createServer`, and `isIP`. Its declaration is `types/net.d.ts`. A `Socket` is a `Duplex` of `node:stream`: the
 * reads pull one chunk of the native at a time, so a paused socket reads nothing.
 */

import { nextTick } from "kvik:internal/native";
import {
  type NetConnection,
  type NetListener,
  netAccept,
  netAddress,
  netClose,
  netConnect,
  netConnectTcp,
  netListen,
  netListenerAddress,
  netListenTcp,
  netRead,
  netSetKeepAlive,
  netSetNoDelay,
  netShutdown,
  netUnlisten,
  netWrite,
} from "kvik:internal/net/native";
import { coded, describe, invalidArgType } from "kvik:internal/node/errors";
import { Buffer } from "node:buffer";
import EventEmitter from "node:events";
import type * as Declared from "node:net";
import { Duplex } from "node:stream";

type Callback = (error?: Error | null) => void;

/** The method of a socket that takes the connection of a server or of `connect`. */
const attach = Symbol("attach");

/** Where a socket connects or a server listens: a Unix socket, or a host and a port. */
interface Target {
  path?: string;
  host?: string;
  port?: number;
}

/** The addresses of a TCP connection, as `netAddress` gives them. */
interface Addresses {
  localAddress?: string;
  localPort?: number;
  localFamily?: string;
  remoteAddress?: string;
  remotePort?: number;
  remoteFamily?: string;
}

const v4Seg = "(?:25[0-5]|2[0-4][0-9]|1[0-9][0-9]|[1-9][0-9]|[0-9])";
const v4Str = `(?:${v4Seg}\\.){3}${v4Seg}`;
const IPv4Reg = new RegExp(`^${v4Str}$`);
const v6Seg = "(?:[0-9a-fA-F]{1,4})";
const IPv6Reg = new RegExp(
  "^(?:" +
    `(?:${v6Seg}:){7}(?:${v6Seg}|:)|` +
    `(?:${v6Seg}:){6}(?:${v4Str}|:${v6Seg}|:)|` +
    `(?:${v6Seg}:){5}(?::${v4Str}|(?::${v6Seg}){1,2}|:)|` +
    `(?:${v6Seg}:){4}(?:(?::${v6Seg}){0,1}:${v4Str}|(?::${v6Seg}){1,3}|:)|` +
    `(?:${v6Seg}:){3}(?:(?::${v6Seg}){0,2}:${v4Str}|(?::${v6Seg}){1,4}|:)|` +
    `(?:${v6Seg}:){2}(?:(?::${v6Seg}){0,3}:${v4Str}|(?::${v6Seg}){1,5}|:)|` +
    `(?:${v6Seg}:){1}(?:(?::${v6Seg}){0,4}:${v4Str}|(?::${v6Seg}){1,6}|:)|` +
    `(?::(?:(?::${v6Seg}){0,5}:${v4Str}|(?::${v6Seg}){1,7}|:))` +
    ")(?:%[0-9a-zA-Z-.:]{1,})?$",
);

/** Whether `input` is an IPv4 address in dotted decimal. */
export function isIPv4(input: unknown): boolean {
  return IPv4Reg.test(`${input}`);
}

/** Whether `input` is an IPv6 address. */
export function isIPv6(input: unknown): boolean {
  const text = `${input}`;
  return text.includes(":") && IPv6Reg.test(text);
}

/** 4 for an IPv4 address, 6 for an IPv6 address, and 0 for anything else. */
export function isIP(input: unknown): number {
  if (isIPv4(input)) return 4;
  if (isIPv6(input)) return 6;
  return 0;
}

/** `port` as a number, or a throw of `ERR_SOCKET_BAD_PORT`, as Node checks it. */
function checkPort(port: unknown, name = "Port"): number {
  const number = typeof port === "string" && port.trim() !== "" ? Number(port) : port;
  if (
    (typeof port !== "number" && typeof port !== "string") ||
    typeof number !== "number" ||
    !Number.isInteger(number) ||
    number < 0 ||
    number > 65_535
  ) {
    throw coded(RangeError, "ERR_SOCKET_BAD_PORT", `${name} should be >= 0 and < 65536. Received ${describe(port)}.`);
  }
  return number;
}

/** Whether `value` is a port in a string, which `listen` and `connect` take for a port. */
function isPortText(value: unknown): boolean {
  return typeof value === "string" && /^\d+$/.test(value);
}

/** The target and the callback of the arguments of `connect`: `(options, cb)`, `(port, host, cb)`, or `(path, cb)`. */
function connectArguments(args: unknown[]): [Target & SocketConnectOptions, Callback | undefined] {
  const last = args.at(-1);
  const callback = typeof last === "function" ? (last as Callback) : undefined;
  const first = args[0];
  if (first !== null && typeof first === "object") return [first as Target, callback];
  if (typeof first === "string" && !isPortText(first)) return [{ path: first }, callback];
  return [{ port: first as number, host: typeof args[1] === "string" ? args[1] : undefined }, callback];
}

/** The options of a socket that `connect` takes. */
interface SocketConnectOptions {
  timeout?: number;
  noDelay?: boolean;
  keepAlive?: boolean;
  keepAliveInitialDelay?: number;
}

/** The options of `new Socket`. */
interface SocketOptions {
  allowHalfOpen?: boolean;
  readable?: boolean;
  writable?: boolean;
}

/** A TCP or Unix socket: a `Duplex` whose writes go to the peer and whose reads come from it. */
export class Socket extends Duplex {
  #connection: NetConnection | undefined;
  #addresses: Addresses | undefined;
  #reading = false;
  /** The writes and the end that came before the connection. */
  readonly #waiting: (() => void)[] = [];
  #timeout = 0;
  #timer: ReturnType<typeof setTimeout> | undefined;
  #hadError = false;
  connecting = false;
  bytesRead = 0;
  #written = 0;

  constructor(options?: SocketOptions) {
    super({
      allowHalfOpen: options?.allowHalfOpen ?? false,
      readable: options?.readable,
      writable: options?.writable,
      emitClose: false,
      decodeStrings: false,
    });
  }

  /** Use `connection`, which a server accepted or `connect` opened. */
  [attach](connection: NetConnection): void {
    this.#connection = connection;
    this.connecting = false;
    this.#addresses = netAddress(connection);
    for (const run of this.#waiting.splice(0)) run();
    if (this.#reading) {
      this.#reading = false;
      this._read();
    }
    this.#touch();
  }

  /** Connect to a path, or to a host and a port. A failure destroys the socket with the error of Node. */
  connect(...args: unknown[]): this {
    const [target, callback] = connectArguments(args);
    if (callback) this.once("connect", callback);
    const path = target.path;
    let opened: Promise<NetConnection>;
    if (path !== undefined) {
      if (typeof path !== "string") throw invalidArgType("options.path", "of type string", path);
      opened = netConnect(path);
    } else {
      const port = checkPort(target.port);
      opened = netConnectTcp(target.host ?? "localhost", port);
    }
    if (target.timeout !== undefined) this.setTimeout(target.timeout);
    this.connecting = true;
    opened.then(
      (connection) => {
        if (this.destroyed) {
          netClose(connection);
          return;
        }
        this[attach](connection);
        if (target.noDelay) this.setNoDelay(true);
        if (target.keepAlive) this.setKeepAlive(true, target.keepAliveInitialDelay);
        this.emit("connect");
        this.emit("ready");
      },
      (error: Error) => {
        this.connecting = false;
        this.destroy(error);
      },
    );
    return this;
  }

  override _read(): void {
    const connection = this.#connection;
    if (connection === undefined || this.#reading) {
      this.#reading = true;
      return;
    }
    this.#reading = true;
    netRead(connection).then(
      (chunk) => {
        this.#reading = false;
        if (this.destroyed) return;
        this.#touch();
        if (chunk === undefined) {
          this.push(null);
          return;
        }
        this.bytesRead += chunk.length;
        if (this.push(chunk)) this._read();
      },
      (error: Error) => {
        this.#reading = false;
        this.#fail(error);
      },
    );
  }

  override _write(chunk: Uint8Array | string, encoding: string, callback: Callback): void {
    const connection = this.#connection;
    if (connection === undefined) {
      this.#waiting.push(() => this._write(chunk, encoding, callback));
      return;
    }
    const bytes = typeof chunk === "string" ? Buffer.from(chunk, encoding as never) : chunk;
    netWrite(connection, bytes).then(
      () => {
        this.#written += bytes.length;
        this.#touch();
        callback();
      },
      (error: Error) => {
        this.#hadError = true;
        callback(error);
      },
    );
  }

  override _final(callback: Callback): void {
    const connection = this.#connection;
    if (connection === undefined) {
      this.#waiting.push(() => this._final(callback));
      return;
    }
    try {
      netShutdown(connection);
      callback();
    } catch (error) {
      callback(error as Error);
    }
  }

  override _destroy(error: Error | null, callback: Callback): void {
    if (this.#timer !== undefined) clearTimeout(this.#timer);
    const connection = this.#connection;
    this.#connection = undefined;
    this.connecting = false;
    if (connection !== undefined) netClose(connection);
    if (error) this.#hadError = true;
    callback(error);
    setImmediate(() => this.emit("close", this.#hadError));
  }

  /** Destroy the socket with a failure of a read. */
  #fail(error: Error): void {
    this.#hadError = true;
    this.destroy(error);
  }

  /** Start the idle timer again, after an activity. It keeps no program alive, as in Node. */
  #touch(): void {
    if (this.#timeout === 0) return;
    if (this.#timer !== undefined) clearTimeout(this.#timer);
    this.#timer = setTimeout(() => {
      this.#timer = undefined;
      this.emit("timeout");
    }, this.#timeout).unref();
  }

  /** Emit `timeout` after `timeout` milliseconds without a read or a write; 0 turns it off. */
  setTimeout(timeout: number, callback?: () => void): this {
    if (typeof timeout !== "number" || !Number.isFinite(timeout) || timeout < 0) {
      throw coded(
        RangeError,
        "ERR_OUT_OF_RANGE",
        `The value of "msecs" is out of range. It must be a non-negative finite number. Received ${describe(timeout)}`,
      );
    }
    this.#timeout = timeout;
    if (this.#timer !== undefined) clearTimeout(this.#timer);
    this.#timer = undefined;
    if (callback) {
      if (timeout === 0) this.removeListener("timeout", callback);
      else this.once("timeout", callback);
    }
    this.#touch();
    return this;
  }

  setNoDelay(noDelay = true): this {
    if (this.#connection) netSetNoDelay(this.#connection, Boolean(noDelay));
    else this.#waiting.push(() => this.setNoDelay(noDelay));
    return this;
  }

  setKeepAlive(enable = false, initialDelay = 0): this {
    if (this.#connection) netSetKeepAlive(this.#connection, Boolean(enable), Math.floor(initialDelay / 1000));
    else this.#waiting.push(() => this.setKeepAlive(enable, initialDelay));
    return this;
  }

  /** The local address of a TCP socket, or `{}`. */
  address(): { address: string; family: string; port: number } | Record<string, never> {
    const addresses = this.#addresses;
    if (addresses?.localAddress === undefined) return {};
    return {
      address: addresses.localAddress,
      family: addresses.localFamily as string,
      port: addresses.localPort as number,
    };
  }

  /** A pending read or a listening server keeps the process alive; `ref` and `unref` change nothing yet. */
  ref(): this {
    return this;
  }

  unref(): this {
    return this;
  }

  get bytesWritten(): number {
    return this.#written + this.writableLength;
  }

  get pending(): boolean {
    return this.#connection === undefined;
  }

  get readyState(): string {
    if (this.connecting) return "opening";
    if (this.readable && this.writable) return "open";
    if (this.readable) return "readOnly";
    if (this.writable) return "writeOnly";
    return "closed";
  }

  get localAddress(): string | undefined {
    return this.#addresses?.localAddress;
  }

  get localPort(): number | undefined {
    return this.#addresses?.localPort;
  }

  get localFamily(): string | undefined {
    return this.#addresses?.localFamily;
  }

  get remoteAddress(): string | undefined {
    return this.#addresses?.remoteAddress;
  }

  get remotePort(): number | undefined {
    return this.#addresses?.remotePort;
  }

  get remoteFamily(): string | undefined {
    return this.#addresses?.remoteFamily;
  }
}

/** The options of `createServer`. */
interface ServerOptions {
  allowHalfOpen?: boolean;
  pauseOnConnect?: boolean;
}

/** The target of `listen`. */
interface ListenOptions {
  port?: number | string;
  host?: string;
  path?: string;
  backlog?: number;
}

/** A server of TCP or Unix sockets: it emits a `Socket` as `connection` for each peer. */
export class Server extends EventEmitter {
  #listener: NetListener | undefined;
  readonly #options: ServerOptions;
  readonly #connections = new Set<Socket>();
  #closing = false;
  maxConnections: number | undefined;

  constructor(options?: ServerOptions | ((socket: Socket) => void), connectionListener?: (socket: Socket) => void) {
    super();
    if (typeof options === "function") {
      connectionListener = options;
      options = {};
    }
    this.#options = options ?? {};
    if (connectionListener) this.on("connection", connectionListener);
  }

  /**
   * Listen on a port and a host, on a path, or on a free port without one. A failure to bind emits `error`; the bind
   * emits `listening`.
   */
  listen(...args: unknown[]): this {
    const last = args.at(-1);
    if (typeof last === "function") {
      this.once("listening", last as () => void);
      args.pop();
    }
    if (this.#listener !== undefined) {
      throw coded(Error, "ERR_SERVER_ALREADY_LISTEN", "Listen method has been called more than once without closing.");
    }
    const first = args[0];
    let target: ListenOptions;
    if (first !== null && typeof first === "object") target = first as ListenOptions;
    else if (typeof first === "string" && !isPortText(first)) target = { path: first };
    else target = { port: first as number | undefined, host: typeof args[1] === "string" ? args[1] : undefined };
    let listener: NetListener;
    try {
      if (target.path !== undefined) listener = netListen(target.path);
      else {
        const port = target.port === undefined || target.port === null ? 0 : checkPort(target.port, "options.port");
        listener = netListenTcp(target.host ?? null, port);
      }
    } catch (error) {
      nextTick(() => this.emit("error", error));
      return this;
    }
    this.#listener = listener;
    this.#closing = false;
    nextTick(() => this.emit("listening"));
    this.#accept(listener);
    return this;
  }

  /** Accept connections until the listener closes. */
  #accept(listener: NetListener): void {
    netAccept(listener).then(
      (connection) => {
        if (this.#listener !== listener) {
          netClose(connection);
          return;
        }
        this.#accept(listener);
        const socket = new Socket({ allowHalfOpen: this.#options.allowHalfOpen });
        socket[attach](connection);
        if (this.#options.pauseOnConnect) socket.pause();
        this.#connections.add(socket);
        socket.once("close", () => {
          this.#connections.delete(socket);
          this.#closed();
        });
        this.emit("connection", socket);
      },
      (error: Error) => {
        if (this.#listener === listener) this.emit("error", error);
      },
    );
  }

  /** Emit `close` once the server stopped and its last connection closed. */
  #closed(): void {
    if (this.#closing && this.#listener === undefined && this.#connections.size === 0) {
      this.#closing = false;
      this.emit("close");
    }
  }

  /** Stop listening. `close` comes once every connection closed; a server that is not listening fails `callback`. */
  close(callback?: Callback): this {
    if (typeof callback === "function") {
      if (this.#listener === undefined) {
        this.once("close", () => callback(coded(Error, "ERR_SERVER_NOT_RUNNING", "Server is not running.")));
      } else {
        this.once("close", () => callback());
      }
    }
    const listener = this.#listener;
    this.#listener = undefined;
    if (listener !== undefined) {
      netUnlisten(listener);
      this.#closing = true;
      nextTick(() => this.#closed());
    } else {
      nextTick(() => this.emit("close"));
    }
    return this;
  }

  /** The bound address and port, the path, or `null` before `listen`. */
  address(): { address: string; family: string; port: number } | string | null {
    return this.#listener === undefined ? null : netListenerAddress(this.#listener);
  }

  get listening(): boolean {
    return this.#listener !== undefined;
  }

  getConnections(callback: (error: Error | null, count: number) => void): this {
    const count = this.#connections.size;
    nextTick(() => callback(null, count));
    return this;
  }

  /** A listening server keeps the process alive; `ref` and `unref` change nothing yet. */
  ref(): this {
    return this;
  }

  unref(): this {
    return this;
  }

  [Symbol.asyncDispose](): Promise<void> {
    return new Promise((resolve) => {
      if (this.#listener === undefined) resolve();
      else this.close(() => resolve());
    });
  }
}

/** A new `Socket` that connects with the arguments of `socket.connect`. */
export function connect(...args: unknown[]): Socket {
  const [target] = connectArguments(args);
  const socket = new Socket(target as SocketOptions);
  return socket.connect(...args);
}

export { connect as createConnection };

/** A new `Server`, with `connectionListener` for its `connection` event. */
export function createServer(
  options?: ServerOptions | ((socket: Socket) => void),
  connectionListener?: (socket: Socket) => void,
): Server {
  return new Server(options, connectionListener);
}

export { Socket as Stream };

const net = { Socket, Stream: Socket, Server, connect, createConnection: connect, createServer, isIP, isIPv4, isIPv6 };

export default net satisfies typeof Declared.default;
