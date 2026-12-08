/** The checks of arguments, with the errors of Node. */
import { invalidArgType, outOfRange } from "kvik:internal/node/errors";

/**
 * Check that `value` is a string.
 *
 * @param value The argument.
 * @param name Its name in the message.
 */
export function validateString(value: unknown, name: string): asserts value is string {
  if (typeof value !== "string") throw invalidArgType(name, "of type string", value);
}

/**
 * Check that `value` is a function.
 *
 * @param value The argument.
 * @param name Its name in the message.
 */
export function validateFunction(value: unknown, name: string): asserts value is (...args: unknown[]) => unknown {
  if (typeof value !== "function") throw invalidArgType(name, "of type function", value);
}

/**
 * Check that `value` is a number in the range, when the range is given.
 *
 * @param value The argument.
 * @param name Its name in the message.
 * @param min The least value.
 * @param max The greatest value.
 */
export function validateNumber(value: unknown, name: string, min?: number, max?: number): asserts value is number {
  if (typeof value !== "number") throw invalidArgType(name, "of type number", value);
  if (
    (min !== undefined && value < min) ||
    (max !== undefined && value > max) ||
    ((min !== undefined || max !== undefined) && Number.isNaN(value))
  ) {
    const low = min === undefined ? "" : `>= ${min}`;
    const high = max === undefined ? "" : `<= ${max}`;
    throw outOfRange(name, `${low}${low && high ? " && " : ""}${high}`, value);
  }
}

/**
 * Check that `value` is an integer in the range.
 *
 * @param value The argument.
 * @param name Its name in the message.
 * @param min The least value.
 * @param max The greatest value.
 */
export function validateInteger(
  value: unknown,
  name: string,
  min = Number.MIN_SAFE_INTEGER,
  max = Number.MAX_SAFE_INTEGER,
): asserts value is number {
  if (typeof value !== "number") throw invalidArgType(name, "of type number", value);
  if (!Number.isInteger(value)) throw outOfRange(name, "an integer", value);
  if (value < min || value > max) throw outOfRange(name, `>= ${min} && <= ${max}`, value);
}

/**
 * Check that `value` is an object that is not an array.
 *
 * @param value The argument.
 * @param name Its name in the message.
 */
export function validateObject(value: unknown, name: string): asserts value is object {
  if (value === null || Array.isArray(value) || typeof value !== "object") {
    throw invalidArgType(name, "of type object", value);
  }
}
