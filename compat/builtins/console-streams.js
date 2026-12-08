// Which console method writes to stdout and which to stderr.
console.log("log");
console.info("info");
console.debug("debug");
console.warn("warn");
console.error("error");
console.error("%s error", "format");
console.assert(true, "not shown");
console.assert(false, "assertion message");
console.assert(false);
console.trace === undefined || console.log("has trace");
