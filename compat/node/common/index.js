/**
 * Minimal Node.js `test/common` shim for promoted upstream `test/parallel/test-*.js` suites.
 */

const assert = require("node:assert");

const mustCallChecks = [];

/** Register a callback that must be invoked `exact` times before process exit. */
function mustCall(fn, exact = 1) {
  if (typeof fn === "number") {
    exact = fn;
    fn = () => {};
  } else if (fn === undefined) {
    fn = () => {};
  }
  const context = { expected: exact, actual: 0, name: fn.name || "<anonymous>" };
  mustCallChecks.push(context);
  return function (...args) {
    context.actual += 1;
    return fn.apply(this, args);
  };
}

/** Register a callback that must be invoked at least `minimum` times before process exit. */
function mustCallAtLeast(fn = () => {}, minimum = 1) {
  const context = { expected: minimum, actual: 0, minimum: true, name: fn.name || "<anonymous>" };
  mustCallChecks.push(context);
  return function (...args) {
    context.actual += 1;
    return fn.apply(this, args);
  };
}

/** Return a callback that fails immediately if invoked. */
function mustNotCall(message = "function should not have been called") {
  return (...args) => {
    assert.fail(`${message}${args.length ? ` with ${args.join(", ")}` : ""}`);
  };
}

/** Wrap a callback expecting a falsy first error argument. */
function mustSucceed(fn = () => {}, exact = 1) {
  return mustCall(function (error, ...args) {
    assert.ifError(error);
    return fn.apply(this, args);
  }, exact);
}

/** Build an error validator matching Node's `common.expectsError`. */
function expectsError(settings) {
  return (error) => {
    assert.ok(error instanceof Error);
    if (settings.type) assert.ok(error instanceof settings.type);
    if (settings.code !== undefined) assert.strictEqual(error.code, settings.code);
    if (settings.name !== undefined) assert.strictEqual(error.name, settings.name);
    if (settings.message instanceof RegExp) assert.match(error.message, settings.message);
    else if (typeof settings.message === "string") assert.strictEqual(error.message, settings.message);
    return true;
  };
}

process.on("exit", (code) => {
  if (code !== 0) return;
  for (const check of mustCallChecks) {
    if (check.minimum) {
      assert.ok(check.actual >= check.expected, `Mismatched ${check.name} calls: ${check.actual} < ${check.expected}`);
    } else {
      assert.strictEqual(
        check.actual,
        check.expected,
        `Mismatched ${check.name} calls: ${check.actual} !== ${check.expected}`,
      );
    }
  }
});

module.exports = {
  isWindows: process.platform === "win32",
  isLinux: process.platform === "linux",
  isOSX: process.platform === "darwin",
  isMacOS: process.platform === "darwin",
  isFreeBSD: process.platform === "freebsd",
  isOpenBSD: process.platform === "openbsd",
  isSunOS: process.platform === "sunos",
  isAIX: process.platform === "aix",
  isIBMi: false,
  isMainThread: true,
  hasCrypto: false,
  hasIntl: false,
  mustCall,
  mustCallAtLeast,
  mustNotCall,
  mustSucceed,
  expectsError,
  platformTimeout: (ms) => ms,
  skip: (msg) => {
    console.log(`1..0 # Skipped: ${msg}`);
    process.exit(0);
  },
  printSkipMessage: (msg) => console.log(`1..0 # Skipped: ${msg}`),
};
