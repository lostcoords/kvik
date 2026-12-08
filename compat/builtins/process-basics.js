// The stable parts of the process object.
console.log(typeof process, Object.prototype.toString.call(process), process === globalThis.process);
console.log(typeof process.pid, typeof process.platform, process.platform === "darwin" || process.platform === "linux");
console.log(
  Array.isArray(process.argv),
  process.argv.length,
  typeof process.argv[0],
  process.argv[1].endsWith("process-basics.js"),
);
console.log(typeof process.env, process.env.CI, process.env.TZ, process.env.NOPE_NOT_SET, "HOME" in process.env);
console.log(typeof process.cwd(), process.cwd() === process.env.HOME);
console.log(
  typeof process.version,
  process.version.startsWith("v"),
  typeof process.versions,
  typeof process.versions.node,
);
console.log(
  typeof process.arch,
  typeof process.execPath,
  typeof process.hrtime,
  typeof process.hrtime.bigint(),
  typeof process.uptime(),
  typeof process.memoryUsage().rss,
);
console.log(
  typeof process.stdout.write,
  typeof process.stderr.write,
  typeof process.stdin,
  process.stdout.isTTY,
  process.stderr.isTTY,
);
console.log(
  typeof process.on,
  typeof process.once,
  typeof process.emitWarning,
  typeof process.exit,
  typeof process.kill,
  typeof process.umask(),
);
process.env.KVIK_COMPAT = "set";
console.log(process.env.KVIK_COMPAT, delete process.env.KVIK_COMPAT, process.env.KVIK_COMPAT);
process.env.NUM = 5;
console.log(typeof process.env.NUM, Object.keys(process.env).includes("NUM"));
