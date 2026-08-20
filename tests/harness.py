#!/usr/bin/env python3
"""Drives the panel inside a real pty and snapshots the rendered screen."""
import codecs, fcntl, os, pty, re, select, signal, struct, subprocess, sys, termios, time

HERE = os.path.dirname(os.path.abspath(__file__))
# The launcher under test is the one in this checkout; argv[1] overrides it so
# the harness can also be pointed at a deployed copy.
SCRIPT = sys.argv[1] if len(sys.argv) > 1 else os.path.join(
    os.path.dirname(HERE), "scripts", "cmux-changes.sh")
FAKE_CMUX = os.path.join(HERE, "fake-cmux")

# Build once, up front: a cold compile inside the pty would outlive pump()'s
# window and leave every snapshot blank, and cargo chatter would corrupt the
# emulated screen. After this, the launcher's own build pass is a warm no-op.
if SCRIPT.endswith(os.path.join("scripts", "cmux-changes.sh")):
    subprocess.run(
        ["cargo", "build", "--quiet", "--release",
         "--manifest-path", os.path.join(os.path.dirname(HERE), "Cargo.toml"),
         "--target-dir", os.path.join(os.path.dirname(HERE), "target")],
        check=True)
CMUX_LOG = os.path.join(HERE, "cmux.log")


class Screen:
    """Just enough of a terminal: CUP, EL, ED, and the SGR bits we assert on."""

    def __init__(self, rows, cols):
        self.rows, self.cols = rows, cols
        self.pending = ""
        self.overflow = []
        self.clear()

    def clear(self):
        self.ch = [[" "] * self.cols for _ in range(self.rows)]
        self.ul = [[False] * self.cols for _ in range(self.rows)]
        self.bg = [[False] * self.cols for _ in range(self.rows)]
        self.bold = [[False] * self.cols for _ in range(self.rows)]
        self.y = self.x = 0
        self.a_ul = self.a_bg = self.a_bold = False

    def sgr(self, params):
        for p in params:
            if p == 0:
                self.a_ul = self.a_bg = self.a_bold = False
            elif p == 1:
                self.a_bold = True
            elif p == 22:
                self.a_bold = False
            elif p == 4:
                self.a_ul = True
            elif p == 24:
                self.a_ul = False
            elif p == 49:
                self.a_bg = False
            elif p == 48:
                self.a_bg = True

    def put(self, c):
        # Writing past the last column is what wraps a row and scrolls the frame.
        if self.x >= self.cols and c != " ":
            self.overflow.append((self.y + 1, self.x + 1, c))
        if self.y < self.rows and self.x < self.cols:
            self.ch[self.y][self.x] = c
            self.ul[self.y][self.x] = self.a_ul
            self.bg[self.y][self.x] = self.a_bg
            self.bold[self.y][self.x] = self.a_bold
        self.x += 1

    def feed(self, text):
        # A read() can split an escape sequence in half; hold the tail back.
        text = self.pending + text
        self.pending = ""
        i, n = 0, len(text)
        while i < n:
            c = text[i]
            if c == "\x1b":
                m = re.match(r"\x1b\[([\?0-9;<]*)([A-Za-z])", text[i:])
                if not m:
                    if n - i < 32:
                        self.pending = text[i:]
                        return
                    i += 1
                    continue
                args, cmd = m.group(1), m.group(2)
                if cmd == "H":
                    parts = (args or "1;1").split(";")
                    self.y = int(parts[0] or 1) - 1
                    self.x = int(parts[1] or 1) - 1 if len(parts) > 1 else 0
                elif cmd == "K" and not args.startswith("?"):
                    if self.y < self.rows:
                        for x in range(self.x, self.cols):
                            self.ch[self.y][x] = " "
                            self.ul[self.y][x] = self.bg[self.y][x] = False
                            self.bold[self.y][x] = False
                elif cmd == "J":
                    self.clear()
                elif cmd == "m" and not args.startswith("?"):
                    ps = [int(p) if p else 0 for p in (args or "0").split(";")]
                    self.sgr(ps)
                i += m.end()
                continue
            if c == "\r":
                self.x = 0
            elif c == "\n":
                self.y += 1
                self.x = 0
            else:
                self.put(c)
            i += 1

    def dump(self, label):
        out = ["=" * 12 + " " + label + " " + "=" * 12]
        for r in range(self.rows):
            line = "".join(self.ch[r]).rstrip()
            marks = []
            for name, grid in (("ul", self.ul), ("bg", self.bg)):
                cs = [c + 1 for c in range(self.cols) if grid[r][c]]
                if cs:
                    marks.append("%s %d-%d" % (name, cs[0], cs[-1]))
            suffix = ("   [" + ", ".join(marks) + "]") if marks else ""
            out.append("%2d|%s|%s" % (r + 1, line, suffix))
        return "\n".join(out)


class Dock:
    def __init__(self, repo, rows, cols):
        self.screen = Screen(rows, cols)
        self.pid, self.fd = pty.fork()
        if self.pid == 0:
            os.chdir(repo)
            env = dict(os.environ)
            for k in list(env):
                if k.startswith("CMUX_"):
                    del env[k]
            env["CMUX_BUNDLED_CLI_PATH"] = FAKE_CMUX
            env["CMUX_LOG"] = CMUX_LOG
            env["LANG"] = "en_US.UTF-8"
            # Never the developer's real config: icons= and ide= would make the
            # snapshots differ machine to machine.
            env["XDG_CONFIG_HOME"] = os.path.join(HERE, "xdg-fixture")
            os.execve("/bin/bash", ["bash", SCRIPT, "run"], env)
        fcntl.ioctl(self.fd, termios.TIOCSWINSZ, struct.pack("HHHH", rows, cols, 0, 0))
        self.decoder = codecs.getincrementaldecoder("utf-8")("replace")
        self.pump(0.9)

    def pump(self, seconds):
        end = time.time() + seconds
        while time.time() < end:
            r, _, _ = select.select([self.fd], [], [], max(0, end - time.time()))
            if not r:
                continue
            try:
                data = os.read(self.fd, 65536)
            except OSError:
                break
            if not data:
                break
            self.screen.feed(self.decoder.decode(data))

    def send(self, data, settle=0.35):
        os.write(self.fd, data.encode() if isinstance(data, str) else data)
        self.pump(settle)

    def click(self, x, y, settle=0.35):
        self.send("\x1b[<0;%d;%dM" % (x, y), 0.02)
        self.send("\x1b[<0;%d;%dm" % (x, y), settle)

    def wheel(self, up, settle=0.35):
        self.send("\x1b[<%d;10;10M" % (64 if up else 65), settle)

    def snap(self, label):
        return self.screen.dump(label)

    def close(self):
        try:
            os.write(self.fd, b"q")
            self.pump(0.3)
        except OSError:
            pass
        try:
            os.kill(self.pid, signal.SIGKILL)
        except ProcessLookupError:
            pass
        os.waitpid(self.pid, 0)
        os.close(self.fd)


def cmux_log():
    try:
        with open(CMUX_LOG) as f:
            return [l.rstrip() for l in f if l.strip()]
    except FileNotFoundError:
        return []


def reset_log():
    open(CMUX_LOG, "w").close()
