// minimist: parse an argument list.
import minimist from "minimist";

console.log(
  JSON.stringify(
    minimist(["-a", "1", "--b=2", "--no-c", "-xyz", "pos", "--", "--rest"], { boolean: ["c"], alias: { a: "alpha" } }),
  ),
);
console.log(JSON.stringify(minimist(["--n", "5", "--s", "5"], { string: ["s"] })));
