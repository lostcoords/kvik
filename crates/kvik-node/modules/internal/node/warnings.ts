/** The warnings of the modules of Node, such as `MaxListenersExceededWarning`: each one goes to the standard error. */

/**
 * Write `warning` to the standard error as `Name: message`.
 *
 * @param warning The warning, with the name of its kind.
 */
export function emitWarning(warning: Error): void {
  console.error(`${warning.name}: ${warning.message}`);
}
