// picomatch: compile globs into matchers.
import picomatch from "picomatch";

const isJs = picomatch("**/*.js");
console.log(
  isJs("a/b.js"),
  isJs("a/b.ts"),
  picomatch("*.{js,ts}")("x.ts"),
  picomatch.isMatch("a/b", "a/*"),
  picomatch.scan("a/*/c").base,
);
console.log(
  JSON.stringify(picomatch.parse("*.js").output),
  picomatch(["*.a", "*.b"])("x.b"),
  picomatch("!*.js")("x.ts"),
);
