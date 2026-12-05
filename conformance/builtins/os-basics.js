// node:os: the values that do not depend on the machine.
import os from "node:os";

console.log(
  os.EOL === "\n",
  typeof os.homedir(),
  typeof os.tmpdir(),
  typeof os.platform(),
  os.platform() === process.platform,
);
console.log(
  typeof os.cpus().length,
  typeof os.totalmem(),
  typeof os.hostname(),
  typeof os.release(),
  typeof os.type(),
  typeof os.arch(),
);
console.log(os.homedir() === process.env.HOME, os.endianness(), typeof os.constants.signals.SIGINT, os.devNull);
