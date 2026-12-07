/** The warnings of the modules of Node, such as `MaxListenersExceededWarning`. */

/**
 * Emit `warning` with `process.emitWarning`, which writes it to the standard error on the next tick, or write it at
 * once without `process`.
 *
 * @param warning The warning, with the name of its kind.
 */
export function emitWarning(warning: Error): void {
  const process = (globalThis as { process?: { emitWarning?: (warning: Error) => void } }).process;
  if (typeof process?.emitWarning === "function") process.emitWarning(warning);
  else console.error(`${warning.name}: ${warning.message}`);
}
