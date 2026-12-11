"""Run the animated examples of the npm package tui on kvik and Node, each in a terminal of 200x60 cells for a few
seconds, and print the frames and the CPU seconds of each run.

An example draws at most 60 frames a second. A runtime that reaches the cap shows its speed in its CPU seconds, not in
its frames: compare the CPU at equal frames.

Environment: KVIK names the kvik under test, KVIK_BEFORE an optional kvik to compare with, and NODE the Node reference
(else `node` of PATH). The first run installs tui into target/bench-tui. `mise run bench-tui` builds a release kvik
first; see docs/benchmarks.md.

usage: run.py [--runs N] [--seconds S] [example ...]
"""
import argparse, json, os, pty, re, select, shutil, signal, statistics, struct, subprocess, sys, termios, time, fcntl

TUI = "tui@0.4.1"
EXAMPLES = ["fluid", "ink", "earth", "shader", "koi", "maze", "radar", "desktop", "fireworks"]
ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
APP = os.path.join(ROOT, "target", "bench-tui")


def setup():
    """Install tui into APP, and copy its examples there with their imports of the package's source made `tui`."""
    if os.path.isdir(os.path.join(APP, "examples")):
        return
    os.makedirs(APP, exist_ok=True)
    with open(os.path.join(APP, "package.json"), "w") as f:
        json.dump({"name": "bench-tui", "type": "module", "private": True}, f)
    subprocess.run(["npm", "install", "--silent", "--prefix", APP, TUI], check=True)
    shutil.copytree(os.path.join(APP, "node_modules", "tui", "examples"), os.path.join(APP, "examples"))
    for folder, _, files in os.walk(os.path.join(APP, "examples")):
        for name in files:
            path = os.path.join(folder, name)
            text = open(path).read()
            open(path, "w").write(re.sub(r'"(\.\./)+packages/tui/src/index\.ts"', '"tui"', text))


def once(command, seconds):
    """Run command in a PTY until `seconds` after its first output, then Ctrl+C: its frames and CPU seconds."""
    pid, fd = pty.fork()
    if pid == 0:
        os.chdir(APP)
        os.environ["TERM"] = "xterm-256color"
        os.execvp(command[0], command)
    fcntl.ioctl(fd, termios.TIOCSWINSZ, struct.pack("HHHH", 60, 200, 0, 0))
    out, first, quit_at, deadline = bytearray(), None, None, time.monotonic() + seconds + 10
    while True:
        now = time.monotonic()
        if quit_at is None and first is not None and now - first > seconds:
            os.write(fd, b"\x03")
            quit_at = now
        if now > deadline or (quit_at and now - quit_at > 2):
            os.kill(pid, signal.SIGKILL)
            break
        if select.select([fd], [], [], 0.01)[0]:
            try:
                chunk = os.read(fd, 1 << 16)
            except OSError:
                break
            if not chunk:
                break
            first = first or time.monotonic()
            out += chunk
    _, _, usage = os.wait4(pid, 0)
    os.close(fd)
    # a frame of tui starts a synchronized update
    return out.count(b"\x1b[?2026h"), usage.ru_utime + usage.ru_stime


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--runs", type=int, default=3)
    parser.add_argument("--seconds", type=float, default=3)
    parser.add_argument("examples", nargs="*", default=EXAMPLES)
    options = parser.parse_args()
    binaries = []
    if os.environ.get("KVIK_BEFORE"):
        binaries.append(("before", os.environ["KVIK_BEFORE"]))
    binaries.append(("after" if binaries else "kvik", os.environ.get("KVIK", "kvik")))
    binaries.append(("node", os.environ.get("NODE", "node")))
    setup()
    print("example     " + "".join(f"{name:>22}" for name, _ in binaries))
    print("            " + "".join(f"{'frames  cpu s (range)':>22}" for _ in binaries))
    for example in options.examples:
        results = {name: [] for name, _ in binaries}
        # the runs alternate between the binaries, so a change of the load hits each one
        for _ in range(options.runs):
            for name, binary in binaries:
                results[name].append(once([binary, f"examples/{example}.ts"], options.seconds))
        cells = []
        for name, _ in binaries:
            frames = statistics.median(r[0] for r in results[name])
            cpu = sorted(r[1] for r in results[name])
            cells.append(f"{frames:>6.0f} {statistics.median(cpu):5.2f} ({cpu[0]:.2f}-{cpu[-1]:.2f})")
        print(f"{example:<12}" + "".join(f"{cell:>22}" for cell in cells), flush=True)


if __name__ == "__main__":
    sys.exit(main())
