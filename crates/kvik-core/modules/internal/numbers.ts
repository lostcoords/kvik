/** The checks of the numbers that a module gives a native, which reads them as Rust integers. */

/**
 * `value` when it is an integer from `min` to `max`, as the checks of Deno and Node do: a `TypeError` for a value that
 * is no number, and a `RangeError` for NaN, a fraction, or a number out of range.
 *
 * @param subject What the value is, for the message, such as "The option mode".
 * @param value The value to check.
 * @param min The least value.
 * @param max The greatest value.
 * @returns `value`.
 */
export function integerOf(subject: string, value: unknown, min: number, max: number): number {
  if (typeof value !== "number") {
    throw new TypeError(`${subject} must be a number, got: ${String(value)} (${typeof value})`);
  }
  if (!Number.isInteger(value) || value < min || value > max) {
    throw new RangeError(`${subject} must be an integer from ${min} to ${max}, got: ${value}`);
  }
  return value;
}
