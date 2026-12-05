// mri: parse an argument list.
import mri from "mri";

console.log(
  JSON.stringify(
    mri(["--foo", "bar", "-vx", "--no-color", "pos", "--n=5"], {
      boolean: ["v"],
      alias: { f: "foo" },
      default: { z: 1 },
    }),
  ),
);
