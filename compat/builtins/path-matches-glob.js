// path.matchesGlob matches a path against a glob.
import path from "node:path";

console.log(
  path.matchesGlob("/a/b.js", "/a/*.js"),
  path.matchesGlob("/a/b/c.js", "/a/*.js"),
  path.matchesGlob("/a/b/c.js", "/a/**/*.js"),
);
