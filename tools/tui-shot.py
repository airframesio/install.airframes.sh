#!/usr/bin/env python3
"""Drive the TUI in a pseudo-terminal and save screenshots as PNG.

Usage: tools/tui-shot.py OUTDIR COLSxROWS STEP...
A STEP is  wait:SECONDS | key:NAME | type:TEXT | shot:NAME  and they run in
order. Keys: up down left right enter space esc tab pgup pgdn, or one character.
Needs pyte and pillow. The command to run is in $TUI_CMD (default: the debug
build with --engine ./installer).
"""
import os, pty, select, struct, sys, time, fcntl, termios, shlex
import pyte
from PIL import Image, ImageDraw, ImageFont

KEYS = {"up": "\x1b[A", "down": "\x1b[B", "right": "\x1b[C", "left": "\x1b[D", "enter": "\r",
        "space": " ", "esc": "\x1b", "tab": "\t", "pgup": "\x1b[5~", "pgdn": "\x1b[6~", "end": "\x1b[F", "home": "\x1b[H", "ctrl-c": "\x03"}
BASIC = {"black": (0, 0, 0), "red": (205, 49, 49), "green": (13, 188, 121), "brown": (229, 229, 16),
         "blue": (36, 114, 200), "magenta": (188, 63, 188), "cyan": (17, 168, 205), "white": (229, 229, 229)}
FONT = "/usr/share/fonts/truetype/jetbrains-mono/JetBrainsMono-Regular.ttf"
FALLBACK = "/usr/share/fonts/truetype/dejavu/DejaVuSansMono.ttf"
CW, CH, SIZE = 18, 38, 30
BG = (9, 13, 24)

def color(c, default):
    if c == "default":
        return default
    if c in BASIC:
        return BASIC[c]
    if len(c) == 6:
        try:
            return tuple(int(c[i:i + 2], 16) for i in (0, 2, 4))
        except ValueError:
            pass
    return default

def render(screen, path):
    font = ImageFont.truetype(FONT if os.path.exists(FONT) else FALLBACK, SIZE)
    fb = ImageFont.truetype(FALLBACK, SIZE)
    img = Image.new("RGB", (screen.columns * CW, screen.lines * CH), BG)
    d = ImageDraw.Draw(img)
    bars = "▁▂▃▄▅▆▇█"
    for y in range(screen.lines):
        row = screen.buffer[y]
        for x in range(screen.columns):
            ch = row[x]
            fg, bg = color(ch.fg, (222, 228, 238)), color(ch.bg, BG)
            if ch.reverse:
                fg, bg = bg, fg
            x0, y0 = x * CW, y * CH
            d.rectangle([x0, y0, x0 + CW - 1, y0 + CH - 1], fill=bg)
            c = ch.data
            if c == "▀":
                d.rectangle([x0, y0, x0 + CW - 1, y0 + CH // 2 - 1], fill=fg)
            elif c in bars:
                hgt = (bars.index(c) + 1) * CH // 8
                d.rectangle([x0, y0 + CH - hgt, x0 + CW - 1, y0 + CH - 1], fill=fg)
            elif c.strip():
                f = font if font.getmask(c).getbbox() else fb
                d.text((x0, y0 + 1), c, font=f, fill=fg)
    img.save(path)

def main():
    out, size, steps = sys.argv[1], sys.argv[2], sys.argv[3:]
    cols, rows = (int(v) for v in size.split("x"))
    os.makedirs(out, exist_ok=True)
    root = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
    cmd = shlex.split(os.environ.get("TUI_CMD", f"{root}/tui/target/debug/airframes-installer-tui --engine {root}/installer"))
    pid, fd = pty.fork()
    if pid == 0:
        os.environ.update(TERM="xterm-256color", COLORTERM="truecolor")
        os.execvp(cmd[0], cmd)
    fcntl.ioctl(fd, termios.TIOCSWINSZ, struct.pack("HHHH", rows, cols, 0, 0))
    screen = pyte.Screen(cols, rows)
    stream = pyte.ByteStream(screen)

    def pump(seconds):
        end = time.time() + seconds
        while time.time() < end:
            r, _, _ = select.select([fd], [], [], 0.02)
            if r:
                try:
                    data = os.read(fd, 65536)
                except OSError:
                    return
                if not data:
                    return
                stream.feed(data)

    pump(0.3)
    for s in steps:
        kind, _, arg = s.partition(":")
        if kind == "wait":
            pump(float(arg))
        elif kind == "key":
            os.write(fd, KEYS.get(arg, arg).encode())
            pump(0.25)
        elif kind == "type":
            os.write(fd, arg.encode())
            pump(0.25)
        elif kind == "shot":
            render(screen, os.path.join(out, arg + ".png"))
            print("saved", arg)
        elif kind == "text":
            print("\n".join(screen.display))
    try:
        os.kill(pid, 9)
    except ProcessLookupError:
        pass

if __name__ == "__main__":
    main()
