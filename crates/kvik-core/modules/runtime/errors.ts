/**
 * The code of the public module `kvik:errors`: the error classes of `Deno.errors`. Its declaration is `types/errors.d.ts`,
 * and `type-tests/modules.ts` compares the two. Each class has the name of Deno. `kvik:internal/errors` builds the
 * error of a failure record from these classes.
 */

import * as self from "kvik:errors";

export class NotFound extends Error {}
export class PermissionDenied extends Error {}
export class ConnectionRefused extends Error {}
export class ConnectionReset extends Error {}
export class ConnectionAborted extends Error {}
export class NotConnected extends Error {}
export class AddrInUse extends Error {}
export class AddrNotAvailable extends Error {}
export class BrokenPipe extends Error {}
export class AlreadyExists extends Error {}
export class InvalidData extends Error {}
export class TimedOut extends Error {}
export class Interrupted extends Error {}
export class WouldBlock extends Error {}
export class WriteZero extends Error {}
export class UnexpectedEof extends Error {}
export class BadResource extends Error {}
export class FilesystemLoop extends Error {}
export class IsADirectory extends Error {}
export class NetworkUnreachable extends Error {}
export class NotADirectory extends Error {}

for (const [name, type] of Object.entries(self)) type.prototype.name = name;
