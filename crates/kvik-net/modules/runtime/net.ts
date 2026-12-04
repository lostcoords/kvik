/** The code of the public module `kvik:net`. Its declaration is `types/net.d.ts`, and `type-tests/modules.ts` compares the two. */

import { type OsErrorRecord, osError } from "kvik:internal/errors";
import { Connection, Listener } from "kvik:internal/net/connection";
import { netConnect } from "kvik:internal/net/native";
import type { UnixConn, UnixConnectOptions, UnixListener, UnixListenOptions } from "kvik:net";

export async function connect(options: UnixConnectOptions): Promise<UnixConn> {
  try {
    return new Connection(await netConnect(options.path));
  } catch (error) {
    throw error instanceof Error ? error : osError(error as OsErrorRecord);
  }
}

export function listen(options: UnixListenOptions): UnixListener {
  return new Listener(options.path);
}
