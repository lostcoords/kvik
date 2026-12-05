// The errors of node:path for arguments that are not strings.
import path from "node:path";

for (const run of [
  () => path.join(1),
  () => path.resolve({}),
  () => path.basename(null),
  () => path.dirname(),
  () => path.extname(5),
  () => path.parse(undefined),
  () => path.format(null),
]) {
  try {
    run();
    console.log("no error");
  } catch (error) {
    console.log(error.name, error.code, error.message);
  }
}
