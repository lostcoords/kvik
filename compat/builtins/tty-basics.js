// node:tty: isatty, the streams of a terminal on a descriptor that is none, and the colors of each environment.
import tty, { isatty, ReadStream, WriteStream } from "node:tty";
import tty2 from "tty";

console.log(
  Object.keys(tty).join(),
  tty2 === tty,
  isatty(0),
  isatty(1),
  isatty(2),
  isatty(-1),
  isatty(1.5),
  isatty("1"),
  isatty(99),
);
for (const make of [
  () => new WriteStream(1),
  () => new ReadStream(0),
  () => WriteStream(-1),
  () => new WriteStream(99),
]) {
  try {
    make();
    console.log("made");
  } catch (e) {
    console.log(e.name, e.code, e.message);
  }
}
console.log(
  process.stdout.isTTY,
  process.stdin.isTTY,
  process.stdout instanceof WriteStream,
  typeof process.stdout.getColorDepth,
);
const depth = WriteStream.prototype.getColorDepth;
const has = WriteStream.prototype.hasColors;
const envs = [
  {},
  { TERM: "dumb" },
  { TERM: "xterm-256color" },
  { TERM: "xterm" },
  { COLORTERM: "truecolor" },
  { FORCE_COLOR: "0" },
  { FORCE_COLOR: "3" },
  { FORCE_COLOR: "" },
  { NO_COLOR: "1", TERM: "xterm" },
  { CI: "1" },
  { CI: "1", GITHUB_ACTIONS: "true" },
  { TERM_PROGRAM: "iTerm.app", TERM_PROGRAM_VERSION: "3.4" },
  { TERM_PROGRAM: "Apple_Terminal" },
  { TMUX: "x" },
  { TEAMCITY_VERSION: "10.1" },
  { TERM: "screen" },
  { TERM: "konsole" },
];
console.log(envs.map((env) => depth(env)).join(","));
console.log(
  has(),
  has({ TERM: "xterm" }),
  has(256, { TERM: "xterm-256color" }),
  has(2 ** 24, { COLORTERM: "truecolor" }),
);
try {
  has(1);
} catch (e) {
  console.log(e.code, e.message);
}
console.log(typeof ReadStream.prototype.setRawMode, typeof WriteStream.prototype.cursorTo, WriteStream.prototype.isTTY);
