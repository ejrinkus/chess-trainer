"""Drives the Chess Trainer window under X11. Started by run.sh, which lists the steps.

Uses libX11 and libXtst directly, so there's nothing to install.
"""

import ctypes
import struct
import sys
import time
import zlib
from ctypes import POINTER, byref, c_char_p, c_int, c_uint, c_ulong, c_void_p


class XImage(ctypes.Structure):
    _fields_ = [
        ("width", c_int), ("height", c_int), ("xoffset", c_int), ("format", c_int),
        ("data", c_void_p), ("byte_order", c_int), ("bitmap_unit", c_int),
        ("bitmap_bit_order", c_int), ("bitmap_pad", c_int), ("depth", c_int),
        ("bytes_per_line", c_int), ("bits_per_pixel", c_int),
    ]


X = ctypes.CDLL("libX11.so.6")
XTEST = ctypes.CDLL("libXtst.so.6")


def declare(library, name, result, *arguments):
    function = getattr(library, name)
    function.restype, function.argtypes = result, arguments


declare(X, "XOpenDisplay", c_void_p, c_char_p)
declare(X, "XDefaultRootWindow", c_ulong, c_void_p)
declare(X, "XQueryTree", c_int, c_void_p, c_ulong, POINTER(c_ulong), POINTER(c_ulong),
        POINTER(POINTER(c_ulong)), POINTER(c_uint))
declare(X, "XFetchName", c_int, c_void_p, c_ulong, POINTER(c_char_p))
declare(X, "XGetGeometry", c_int, c_void_p, c_ulong, POINTER(c_ulong), POINTER(c_int),
        POINTER(c_int), POINTER(c_uint), POINTER(c_uint), POINTER(c_uint), POINTER(c_uint))
declare(X, "XTranslateCoordinates", c_int, c_void_p, c_ulong, c_ulong, c_int, c_int,
        POINTER(c_int), POINTER(c_int), POINTER(c_ulong))
declare(X, "XRaiseWindow", c_int, c_void_p, c_ulong)
declare(X, "XResizeWindow", c_int, c_void_p, c_ulong, c_uint, c_uint)
declare(X, "XFlush", c_int, c_void_p)
declare(X, "XStringToKeysym", c_ulong, c_char_p)
declare(X, "XKeysymToKeycode", ctypes.c_ubyte, c_void_p, c_ulong)
declare(X, "XGetImage", POINTER(XImage), c_void_p, c_ulong, c_int, c_int, c_uint, c_uint,
        c_ulong, c_int)
declare(XTEST, "XTestFakeMotionEvent", c_int, c_void_p, c_int, c_int, c_int, c_ulong)
declare(XTEST, "XTestFakeButtonEvent", c_int, c_void_p, c_uint, c_int, c_ulong)
declare(XTEST, "XTestFakeKeyEvent", c_int, c_void_p, c_uint, c_int, c_ulong)

display = X.XOpenDisplay(None)
if not display:
    sys.exit("can't open the X display")
root = X.XDefaultRootWindow(display)


def children(window):
    parent, top, items, count = c_ulong(), c_ulong(), POINTER(c_ulong)(), c_uint()
    X.XQueryTree(display, window, byref(top), byref(parent), byref(items), byref(count))
    return [items[i] for i in range(count.value)]


def title(window):
    text = c_char_p()
    X.XFetchName(display, window, byref(text))
    return text.value


def size(window):
    top, x, y = c_ulong(), c_int(), c_int()
    width, height, border, depth = c_uint(), c_uint(), c_uint(), c_uint()
    X.XGetGeometry(display, window, byref(top), byref(x), byref(y), byref(width),
                   byref(height), byref(border), byref(depth))
    return width.value, height.value


def find(window):
    # GTK also makes a tiny helper window with the same title.
    found = [window] if title(window) == b"Chess Trainer" and size(window)[0] > 200 else []
    for child in children(window):
        found += find(child)
    return found


def wait_for_app():
    for _ in range(40):
        if found := find(root):
            return found[-1]
        time.sleep(0.25)
    sys.exit("window not found")


app = wait_for_app()


def move(x, y):
    left, top, child = c_int(), c_int(), c_ulong()
    X.XTranslateCoordinates(display, app, root, 0, 0, byref(left), byref(top), byref(child))
    XTEST.XTestFakeMotionEvent(display, -1, left.value + int(x), top.value + int(y), 0)
    X.XFlush(display)
    time.sleep(0.04)


def button(pressed, number=1):
    XTEST.XTestFakeButtonEvent(display, number, pressed, 0)
    X.XFlush(display)
    time.sleep(0.05)


def click(x, y):
    move(x, y)
    button(True)
    button(False)


def drag(x1, y1, x2, y2):
    move(x1, y1)
    button(True)
    for i in range(1, 9):
        move(x1 + (x2 - x1) * i / 8, y1 + (y2 - y1) * i / 8)
    button(False)
    time.sleep(0.6)  # A click too soon after a drag gets lost.


def wheel(x, y, count):
    move(x, y)
    for _ in range(int(count)):
        button(True, 5)
        button(False, 5)


def resize(width, height):
    X.XResizeWindow(display, app, int(width), int(height))
    X.XFlush(display)
    time.sleep(1)
    print("resized to %dx%d" % size(app))


def key(name):
    code = X.XKeysymToKeycode(display, X.XStringToKeysym(name.encode()))
    if not code:
        sys.exit(f"unknown key: {name}")
    XTEST.XTestFakeKeyEvent(display, code, True, 0)
    XTEST.XTestFakeKeyEvent(display, code, False, 0)
    X.XFlush(display)


def shot(path):
    width, height = size(app)
    image = X.XGetImage(display, app, 0, 0, width, height, 0xFFFFFFFF, 2).contents
    stride = image.bytes_per_line
    pixels = ctypes.string_at(image.data, stride * height)
    rows = bytearray()
    for y in range(height):
        bgrx = pixels[y * stride : y * stride + width * 4]
        rgb = bytearray(width * 3)
        rgb[0::3], rgb[1::3], rgb[2::3] = bgrx[2::4], bgrx[1::4], bgrx[0::4]
        rows += b"\0" + rgb

    def chunk(kind, data):
        checksum = struct.pack(">I", zlib.crc32(kind + data))
        return struct.pack(">I", len(data)) + kind + data + checksum

    with open(path, "wb") as file:
        file.write(b"\x89PNG\r\n\x1a\n")
        file.write(chunk(b"IHDR", struct.pack(">IIBBBBB", width, height, 8, 2, 0, 0, 0)))
        file.write(chunk(b"IDAT", zlib.compress(bytes(rows))))
        file.write(chunk(b"IEND", b""))
    print(f"shot:{path}: {width}x{height}")


NUMERIC = {"click": click, "drag": drag, "wheel": wheel, "resize": resize, "wait": time.sleep}
TEXT = {"key": key, "shot": shot}

X.XRaiseWindow(display, app)
X.XFlush(display)
for step in sys.argv[1:]:
    action, _, value = step.partition(":")
    if action in NUMERIC:
        NUMERIC[action](*map(float, value.split(",")))
    elif action in TEXT:
        TEXT[action](value)
    else:
        sys.exit(f"not an x11 step: {step}")
