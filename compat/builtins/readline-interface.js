// node:readline: lines, questions, the cursor helpers, keypress events, and the line editor of a terminal.
import readline, {
  clearLine,
  clearScreenDown,
  createInterface,
  cursorTo,
  emitKeypressEvents,
  Interface,
  moveCursor,
} from "node:readline";
import * as rlp from "node:readline/promises";
import { PassThrough } from "node:stream";
import { promisify } from "node:util";

const log = (...a) => console.log(...a);
log(Object.keys(readline).join(), Object.keys(rlp.default ?? rlp).join(), readline.promises === (rlp.default ?? rlp));
// lines
{
  const input = new PassThrough();
  const rl = createInterface({ input, crlfDelay: Infinity });
  const lines = [];
  rl.on("line", (l) => lines.push(l));
  const closed = new Promise((r) => rl.on("close", r));
  input.write("a\r\nb\rc\n");
  input.write("d e");
  input.end("tail");
  await closed;
  log(JSON.stringify(lines), rl.closed, rl.terminal, rl instanceof Interface, typeof rl.question);
}
// async iterator
{
  const input = new PassThrough();
  const rl = createInterface({ input });
  input.end("x\ny\nz");
  const got = [];
  for await (const line of rl) got.push(line);
  log(JSON.stringify(got));
}
// question callback + promisify + promises
{
  const input = new PassThrough();
  const output = new PassThrough();
  let out = "";
  output.on("data", (d) => (out += d));
  const rl = createInterface({ input, output });
  const answer = await new Promise((r) => {
    rl.question("name? ", r);
    input.write("bob\n");
  });
  const p = promisify(rl.question).call(rl, "age? ");
  input.write("42\n");
  log(answer, await p, JSON.stringify(out));
  rl.close();
  const rl2 = rlp.createInterface({ input: new PassThrough(), output: new PassThrough() });
  const q = rl2.question("q? ");
  rl2.input.write("yes\n");
  log(await q);
  const ac = new AbortController();
  const q2 = rl2.question("q2? ", { signal: ac.signal });
  ac.abort();
  try {
    await q2;
  } catch (e) {
    log(e.name, e.code);
  }
  rl2.close();
  await rl2.question("x").catch((e) => log("closed promise", e.code, e.message));
}
// cursor helpers
{
  const out = new PassThrough();
  let s = "";
  out.on("data", (d) => (s += d));
  log(
    cursorTo(out, 3),
    cursorTo(out, 2, 5),
    moveCursor(out, -2, 3),
    moveCursor(out, 1, -1),
    clearLine(out, -1),
    clearLine(out, 0),
    clearLine(out, 1),
    clearScreenDown(out),
    cursorTo(null, 1),
    moveCursor(out, 0, 0),
  );
  await new Promise((r) => setImmediate(r));
  log(JSON.stringify(s));
  try {
    cursorTo(out, undefined, 1);
  } catch (e) {
    log(e.code, e.message);
  }
  try {
    cursorTo(out, NaN);
  } catch (e) {
    log(e.code, e.message);
  }
  const r = new rlp.Readline(out);
  s = "";
  r.cursorTo(1).moveCursor(1, 2).clearLine(0).clearScreenDown();
  await r.commit();
  log(JSON.stringify(s));
}
// keypress
{
  const input = new PassThrough();
  emitKeypressEvents(input);
  const keys = [];
  input.on("keypress", (s, k) => keys.push([s, k.name, k.ctrl, k.meta, k.shift, k.sequence, k.code]));
  for (const seq of [
    "a",
    "A",
    "\r",
    "\n",
    "\t",
    "\x7f",
    "\x03",
    "\x1b[A",
    "\x1b[1;5C",
    "\x1bOP",
    "\x1b[3~",
    "\x1b[200~",
    "é",
    "😀",
    " ",
    "\x1bb",
    "\x1b[Z",
    "\x1b[15;2~",
  ])
    input.write(seq);
  await new Promise((r) => setImmediate(r));
  log(JSON.stringify(keys));
}
// terminal editor
{
  const input = new PassThrough();
  const output = new PassThrough();
  output.columns = 40;
  let out = "";
  output.on("data", (d) => (out += d));
  const rl = createInterface({
    input,
    output,
    terminal: true,
    prompt: "> ",
    historySize: 5,
    completer: (line) => [["apple", "apricot", "banana"].filter((c) => c.startsWith(line)), line],
  });
  const lines = [];
  rl.on("line", (l) => lines.push(l));
  rl.on("history", (h) => lines.push(`H:${h.join("|")}`));
  rl.prompt();
  for (const seq of [
    "hello",
    "\x1b[D",
    "\x1b[D",
    "X",
    "\x01",
    "<",
    "\x05",
    "!",
    "\r",
    "wor",
    "\x7f",
    "rld",
    "\x17",
    "again",
    "\r",
    "\x1b[A",
    "\x1b[A",
    "\r",
    "ap",
    "\t",
    "\t",
    "r",
    "\t",
    "\r",
    "abc",
    "\x15",
    "\x19",
    "zz",
    "\x1f",
    "\r",
    "\x03",
  ]) {
    input.write(seq);
    await new Promise((r) => setImmediate(r));
  }
  log(JSON.stringify(lines), rl.closed, JSON.stringify(rl.line));
  log(JSON.stringify(out));
}
