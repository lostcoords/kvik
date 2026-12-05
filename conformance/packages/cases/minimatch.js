// minimatch: match paths against globs.
import { minimatch } from "minimatch";

console.log(
  minimatch("a/b.js", "a/*.js"),
  minimatch("a/b/c.js", "a/*.js"),
  minimatch("a/b/c.js", "a/**/*.js"),
  minimatch(".hidden", "*"),
  minimatch(".hidden", "*", { dot: true }),
);
console.log(
  JSON.stringify(minimatch.match(["a.js", "b.ts", "c.js"], "*.js")),
  minimatch("x{1,2}", "x{1,2}"),
  minimatch("x1", "x{1,2}"),
  JSON.stringify(minimatch.makeRe("*.js").source),
);
