#!/usr/bin/env python3
# Drives the full-screen TUI on a pseudo-terminal: waits for text to appear on
# the screen, then presses a key. Usage:
#   tui_drive.py "<text to wait for>" <key> [<key> ...] "<text>" <key> ... -- command args
# A word that names a key (enter, space, up, down, left, right, end, home, esc,
# q) is pressed. Use type:TEXT to type literal text, find:ID to search.
# Other values are text to wait for (a grep-style pattern, ""
# waits for nothing). Prints the screen text seen (escape codes removed) and
# exits with the command's exit code (124 after 120 s).
import os, pty, re, select, struct, sys, time, fcntl, termios
KEYS = {"enter": b"\r", "space": b" ", "up": b"\x1b[A", "down": b"\x1b[B", "right": b"\x1b[C", "left": b"\x1b[D",
        "tab": b"\t", "pgdn": b"\x1b[6~", "delete": b"\x1b[3~",
        "end": b"\x1b[F", "home": b"\x1b[H", "esc": b"\x1b", "e": b"e", "q": b"q", "y": b"y", "i": b"i", "d": b"d"}
sep = sys.argv.index("--")
steps = sys.argv[1:sep]
cmd = sys.argv[sep + 1:]
pid, fd = pty.fork()
if pid == 0:
    os.execvp(cmd[0], cmd)
fcntl.ioctl(fd, termios.TIOCSWINSZ, struct.pack("HHHH", 40, 120, 0, 0))
buf = b""; seen = 0; deadline = time.time() + 120
ANSI = re.compile(rb"\x1b\[[0-9;?]*[ -/]*[@-~]|\x1b[()][0-9A-B]|\x1b[=>78]")
def text(b): return ANSI.sub(b"", b)
def pump(t):
    global buf
    end = time.time() + t
    while time.time() < end:
        r, _, _ = select.select([fd], [], [], 0.05)
        if r:
            try: chunk = os.read(fd, 65536)
            except OSError: return False
            if not chunk: return False
            buf += chunk
    return True
alive = True
for s in steps:
    if s.startswith("type:"):
        os.write(fd, s[5:].encode())
        alive = pump(0.3)
        continue
    if s.startswith("find:"):
        # Search by stable client ID instead of counting rows in the catalog.
        os.write(fd, ("/" + s[5:] + "\r").encode())
        alive = pump(0.4)
        continue
    if s in KEYS:
        os.write(fd, KEYS[s]); alive = pump(0.3)
        continue
    # Redrawing an unchanged space moves the cursor without emitting a
    # space byte, especially after a hardware scan. Wait for the words.
    pat = re.compile(s.replace("\\|", "|").replace(" ", " *").encode())
    while alive and s and not pat.search(text(buf[seen:])):
        if time.time() > deadline:
            os.kill(pid, 9); sys.stdout.write(text(buf).decode(errors="replace")); print("\nTIMEOUT waiting for", s); sys.exit(124)
        alive = pump(0.2)
    seen = len(buf)
    # Let the screen settle before the keys that follow
    alive = pump(0.4)
while alive and time.time() < deadline:
    alive = pump(0.3)
sys.stdout.write(text(buf).decode(errors="replace"))
_, status = os.waitpid(pid, 0)
sys.exit(os.waitstatus_to_exitcode(status))
