/** The errors of Node: an error with a `code` and the message of Node. */

/** A line of a stack for a frame in a built-in helper, such as `    at coded (kvik:internal/node/errors:15:27)`. */
const INTERNAL_FRAME = /^\s+at .*kvik:internal\//;

/**
 * An error of `Class` with the `code` of Node, for the errors that one module raises. The stack drops the leading
 * frames of the built-in helpers that built the error, so its first frame is the public function, as with
 * `hideStackFrames` of Node.
 *
 * @param Class The class of the error.
 * @param code The code, such as `ERR_OUT_OF_RANGE`.
 * @param message The message.
 */
export function coded<T extends Error>(
  Class: new (message: string) => T,
  code: string,
  message: string,
): T & { code: string } {
  const error = new Class(message) as T & { code: string };
  error.code = code;
  return withoutInternalFrames(error);
}

/** `error`, its stack without the frames of the built-in modules at its top, as Node shows only the frames of the user. */
function withoutInternalFrames<T extends Error>(error: T): T {
  const stack = error.stack ?? "";
  const start = stack.indexOf("\n    at ") + 1;
  const lines = stack.slice(start).split("\n");
  const hidden = lines.findIndex((line) => !INTERNAL_FRAME.test(line));
  if (start > 0 && hidden > 0) {
    const kept = `${stack.slice(0, start)}${lines.slice(hidden).join("\n")}`;
    Object.defineProperty(error, "stack", { value: kept, writable: true, enumerable: false, configurable: true });
  }
  return error;
}

/**
 * The text of `value` as Node names it in a message: the type and the value of a primitive, or the class of an object.
 *
 * @param value The received value.
 */
export function describe(value: unknown): string {
  if (value === null || value === undefined) return String(value);
  switch (typeof value) {
    case "bigint":
      return `type bigint (${value}n)`;
    case "number":
      return `type number (${Object.is(value, -0) ? "-0" : value})`;
    case "boolean":
      return `type boolean (${value})`;
    case "symbol":
      return `type symbol (${String(value)})`;
    case "function":
      return `function ${value.name}`;
    case "string": {
      const text = value.length > 28 ? `${value.slice(0, 25)}...` : value;
      return text.includes("'") ? `type string (${JSON.stringify(text)})` : `type string ('${text}')`;
    }
    default: {
      const name = (value as { constructor?: { name?: unknown } }).constructor?.name;
      return typeof name === "string" && name !== "" ? `an instance of ${name}` : "[Object: null prototype] {}";
    }
  }
}

/**
 * The text that Node gives for a value in an error: a string in quotes, a bigint with `n`, and the rest as it prints.
 *
 * @param value The value.
 */
export function show(value: unknown): string {
  if (typeof value === "string") return value.includes("'") ? JSON.stringify(value) : `'${value}'`;
  if (typeof value === "bigint") return `${value}n`;
  if (Object.is(value, -0)) return "-0";
  if (typeof value === "function") return `[Function: ${value.name}]`;
  if (value instanceof Uint8Array) {
    const hex = Array.from(value, (byte) => byte.toString(16).padStart(2, "0")).join(" ");
    return value.constructor.name === "Buffer" ? `<Buffer ${hex}>` : `Uint8Array(${value.length}) [${hex}]`;
  }
  if (typeof value === "object" && value !== null) return Array.isArray(value) ? "[Array]" : "[Object]";
  return String(value);
}

/**
 * `ERR_INVALID_ARG_TYPE`: the argument has not the type that the function wants.
 *
 * @param name The name of the argument, such as `path`.
 * @param expected The wanted types in words, such as `of type string` or `an instance of Buffer`.
 * @param value The received value.
 */
export function invalidArgType(name: string, expected: string, value: unknown): TypeError {
  const subject = name.endsWith(" argument") ? name : `"${name}" ${name.includes(".") ? "property" : "argument"}`;
  return coded(TypeError, "ERR_INVALID_ARG_TYPE", `The ${subject} must be ${expected}. Received ${describe(value)}`);
}

/**
 * `ERR_INVALID_ARG_VALUE`: the argument has the right type and an invalid value.
 *
 * @param name The name of the argument.
 * @param value The received value.
 * @param reason What is wrong, such as `is invalid`.
 */
export function invalidArgValue(name: string, value: unknown, reason = "is invalid"): TypeError {
  const shown = show(value);
  const text = shown.length > 128 ? `${shown.slice(0, 128)}...` : shown;
  const kind = name.includes(".") ? "property" : "argument";
  return coded(TypeError, "ERR_INVALID_ARG_VALUE", `The ${kind} '${name}' ${reason}. Received ${text}`);
}

/**
 * `ERR_OUT_OF_RANGE`: a number or a bigint is out of its range.
 *
 * @param name The name of the argument.
 * @param range The range in words, such as `>= 0 and <= 3`.
 * @param value The received value.
 */
export function outOfRange(name: string, range: string, value: unknown): RangeError {
  let received: string;
  if (Number.isInteger(value) && Math.abs(value as number) > 2 ** 32) {
    received = separate(String(value));
  } else if (typeof value === "bigint") {
    received = `${Math.abs(Number(value)) > 2 ** 32 ? separate(String(value)) : String(value)}n`;
  } else {
    received = show(value);
  }
  return coded(
    RangeError,
    "ERR_OUT_OF_RANGE",
    `The value of "${name}" is out of range. It must be ${range}. Received ${received}`,
  );
}

/**
 * The digits of `digits` in groups of three with `_`, as Node writes a large number.
 *
 * @param digits The decimal text of an integer.
 */
function separate(digits: string): string {
  const start = digits.startsWith("-") ? 1 : 0;
  let result = "";
  let end = digits.length;
  for (; end >= start + 4; end -= 3) result = `_${digits.slice(end - 3, end)}${result}`;
  return `${digits.slice(0, end)}${result}`;
}

/**
 * `ERR_BUFFER_OUT_OF_BOUNDS`: an access leaves the memory of a buffer.
 *
 * @param name The name of the argument that is outside, when there is one.
 */
export function bufferOutOfBounds(name?: string): RangeError {
  return coded(
    RangeError,
    "ERR_BUFFER_OUT_OF_BOUNDS",
    name ? `"${name}" is outside of buffer bounds` : "Attempt to access memory outside buffer bounds",
  );
}

/**
 * `ERR_UNKNOWN_ENCODING`: the name is not an encoding of a buffer.
 *
 * @param encoding The name.
 */
export function unknownEncoding(encoding: unknown): TypeError {
  return coded(TypeError, "ERR_UNKNOWN_ENCODING", `Unknown encoding: ${String(encoding)}`);
}

/**
 * `ERR_INVALID_BUFFER_SIZE`: the size of a buffer is not a multiple of `unit`.
 *
 * @param unit The unit, such as `16-bits`.
 */
export function invalidBufferSize(unit: string): RangeError {
  return coded(RangeError, "ERR_INVALID_BUFFER_SIZE", `Buffer size must be a multiple of ${unit}`);
}

/** The `AbortError` of Node: an aborted operation, with the reason of the signal as its `cause`. */
class AbortError extends Error {
  code = "ABORT_ERR";

  constructor(signal?: AbortSignal) {
    super("The operation was aborted", signal === undefined ? undefined : { cause: signal.reason });
    this.name = "AbortError";
  }
}

/**
 * The `AbortError` of an operation that `signal` aborted.
 *
 * @param signal The signal, whose reason becomes the `cause`.
 */
export function abortError(signal?: AbortSignal): Error {
  return withoutInternalFrames(new AbortError(signal));
}
