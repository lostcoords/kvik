// which: find a program on PATH.
import path from "node:path";
import which from "which";

console.log(path.basename(await which("sh")), path.basename(which.sync("echo")));
console.log(which.sync("definitely-not-a-program-xyz", { nothrow: true }));
try {
  await which("definitely-not-a-program-xyz");
} catch (error) {
  console.log(error.code, error.message);
}
