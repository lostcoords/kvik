// arg: parse flags with types and aliases.
import arg from "arg";

const args = arg(
  { "--port": Number, "--name": String, "--verbose": Boolean, "-v": "--verbose", "--tag": [String] },
  { argv: ["--port", "80", "-v", "--tag", "a", "--tag=b", "rest"] },
);
console.log(JSON.stringify(args));
try {
  arg({ "--x": Number }, { argv: ["--y"] });
} catch (error) {
  console.log(error.code, error.message);
}
