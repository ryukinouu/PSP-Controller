#!/usr/bin/env python3
"""Run the PSP app's screen tour in PPSSPP and collect its screenshots.

Installs the built EBOOT.PBP (out/psp/PSPController) with an autotest.txt into a folder of its
own on PPSSPP's memory stick (PSP/GAME/PSPControllerTest), starts PPSSPP, waits for the tour
to finish, converts the BMP files it saved to PNG and removes the folder again. The tour draws
every screen of the app with made-up states and puts a made-up game scene through the frame
decoder (see psp/app/shots.c). USB cannot be tried in PPSSPP.

The pictures the app saves are its own memory, read with its own idea of the PSP's colours, so
on Windows the script also takes PPSSPP's picture of its own window (the one it started, never
another) while each screen is shown, and compares the two: PPSSPP turns the PSP's 16-bit
pixels into colours the way the PSP does, so red and blue the wrong way round show up here.
Those pictures go to screen/ in the output folder.

    python tools/run_in_ppsspp.py --ppsspp C:/path/to/ppsspp_win
"""

from __future__ import annotations

import argparse
import os
import shutil
import stat
import subprocess
import sys
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
EXECUTABLES = ("PPSSPPWindows64.exe", "PPSSPPWindows.exe", "PPSSPPSDL", "ppsspp")
TEST_FOLDER = "PSPControllerTest"
EXPECTED = ROOT / "psp" / "tests" / "tour.expected"


def find_window(pid: int):
    """The biggest visible top-level window of the PPSSPP process the script started."""
    import ctypes
    from ctypes import wintypes

    user32 = ctypes.windll.user32
    user32.GetWindow.restype = wintypes.HWND
    user32.GetWindow.argtypes = [wintypes.HWND, wintypes.UINT]
    found = []

    @ctypes.WINFUNCTYPE(wintypes.BOOL, wintypes.HWND, wintypes.LPARAM)
    def each(hwnd, _):
        owner = wintypes.DWORD()
        user32.GetWindowThreadProcessId(hwnd, ctypes.byref(owner))
        if owner.value == pid and user32.IsWindowVisible(hwnd) and not user32.GetWindow(hwnd, 4):  # GW_OWNER
            rc = wintypes.RECT()
            user32.GetClientRect(hwnd, ctypes.byref(rc))
            found.append((rc.right * rc.bottom, hwnd))
        return True

    user32.EnumWindows(each, 0)
    return max(found)[1] if found else None


def grab(hwnd):
    """The window's inside as PPSSPP draws it (PrintWindow: only this window, nothing else on
    the screen), or None."""
    import ctypes
    from ctypes import wintypes
    from PIL import Image

    user32, gdi32 = ctypes.windll.user32, ctypes.windll.gdi32
    user32.GetDC.restype = wintypes.HDC
    user32.GetDC.argtypes = [wintypes.HWND]
    user32.ReleaseDC.argtypes = [wintypes.HWND, wintypes.HDC]
    user32.PrintWindow.argtypes = [wintypes.HWND, wintypes.HDC, wintypes.UINT]
    gdi32.CreateCompatibleDC.restype = wintypes.HDC
    gdi32.CreateCompatibleDC.argtypes = [wintypes.HDC]
    gdi32.CreateCompatibleBitmap.restype = wintypes.HBITMAP
    gdi32.CreateCompatibleBitmap.argtypes = [wintypes.HDC, ctypes.c_int, ctypes.c_int]
    gdi32.SelectObject.restype = wintypes.HGDIOBJ
    gdi32.SelectObject.argtypes = [wintypes.HDC, wintypes.HGDIOBJ]
    gdi32.GetDIBits.argtypes = [wintypes.HDC, wintypes.HBITMAP, wintypes.UINT, wintypes.UINT, ctypes.c_void_p, ctypes.c_void_p, wintypes.UINT]
    gdi32.DeleteObject.argtypes = [wintypes.HGDIOBJ]
    gdi32.DeleteDC.argtypes = [wintypes.HDC]

    class BITMAPINFOHEADER(ctypes.Structure):
        _fields_ = [("biSize", wintypes.DWORD), ("biWidth", wintypes.LONG), ("biHeight", wintypes.LONG),
                    ("biPlanes", wintypes.WORD), ("biBitCount", wintypes.WORD), ("biCompression", wintypes.DWORD),
                    ("biSizeImage", wintypes.DWORD), ("biXPelsPerMeter", wintypes.LONG), ("biYPelsPerMeter", wintypes.LONG),
                    ("biClrUsed", wintypes.DWORD), ("biClrImportant", wintypes.DWORD)]

    rc = wintypes.RECT()
    user32.GetClientRect(hwnd, ctypes.byref(rc))
    w, h = rc.right, rc.bottom
    if w <= 0 or h <= 0:
        return None
    hdc = user32.GetDC(hwnd)
    mem = gdi32.CreateCompatibleDC(hdc)
    bmp = gdi32.CreateCompatibleBitmap(hdc, w, h)
    old = gdi32.SelectObject(mem, bmp)
    ok = user32.PrintWindow(hwnd, mem, 3)  # PW_CLIENTONLY | PW_RENDERFULLCONTENT
    gdi32.SelectObject(mem, old)
    head = BITMAPINFOHEADER(40, w, -h, 1, 32, 0, 0, 0, 0, 0, 0)
    buf = ctypes.create_string_buffer(w * h * 4)
    rows = gdi32.GetDIBits(mem, bmp, 0, h, buf, ctypes.byref(head), 0)
    gdi32.DeleteObject(bmp)
    gdi32.DeleteDC(mem)
    user32.ReleaseDC(hwnd, hdc)
    if not ok or rows != h:
        return None
    return Image.frombuffer("RGB", (w, h), buf.raw, "raw", "BGRX", 0, 1)


def screen_area(img):
    """The PSP's screen in PPSSPP's window: 480 x 272 scaled to fit, in the middle."""
    w, h = img.size
    s = min(w / 480, h / 272)
    dw, dh = round(480 * s), round(272 * s)
    x0, y0 = (w - dw) // 2, (h - dh) // 2
    return img.crop((x0, y0, x0 + dw, y0 + dh))


def difference(a, b) -> float:
    """Mean difference per colour channel (0-255) between two pictures, both made 60 x 34."""
    from PIL import Image

    pa = a.convert("RGB").resize((60, 34), Image.BOX).tobytes()
    pb = b.convert("RGB").resize((60, 34), Image.BOX).tobytes()
    return sum(abs(x - y) for x, y in zip(pa, pb)) / len(pa)


def red_blue_swapped(img):
    from PIL import Image

    r, g, b = img.convert("RGB").split()
    return Image.merge("RGB", (b, g, r))


def compare_screens(saved: list[Path], screens: dict[str, object], out: Path) -> bool:
    """Each picture the app saved against PPSSPP's picture of the screen at the time."""
    from PIL import Image

    out.mkdir(parents=True, exist_ok=True)
    ok = True
    checked = 0
    for png in saved:
        number = png.stem[:2]
        if number not in screens:
            continue
        shown = screen_area(screens[number]).resize((480, 272), Image.BOX)
        shown.save(out / png.name, optimize=True)
        app = Image.open(png)
        d = difference(app, shown)
        swapped = difference(red_blue_swapped(app), shown)
        verdict = "ok" if d <= 4 and d < swapped else "DIFFERS"
        if verdict != "ok":
            ok = False
        checked += 1
        print(f"    {png.stem}: differs from PPSSPP's screen by {d:.1f}, red and blue changed over {swapped:.1f}: {verdict}")
    if checked == 0:
        print("--- PPSSPP's own pictures of the screen could not be taken: colours not checked")
    else:
        print(f"--- {checked} pictures checked against PPSSPP's screen (in {out})")
    return ok


def convert_shots(shots: Path, out: Path) -> list[Path]:
    from PIL import Image

    out.mkdir(parents=True, exist_ok=True)
    written = []
    for bmp in sorted(shots.glob("*.bmp")):
        target = out / (bmp.stem + ".png")
        Image.open(bmp).convert("RGB").save(target, optimize=True)
        written.append(target)
    return written


def remove_test_folder(app_dir: Path) -> None:
    """Deletes the tour's own folder, never any other."""
    if app_dir.name != TEST_FOLDER or app_dir.parent.name != "GAME":
        return

    def writable_again(func, path, _error):
        # OneDrive marks the folders it keeps read-only, and Windows does not remove a
        # read-only folder.
        try:
            os.chmod(path, stat.S_IWRITE)
            func(path)
        except OSError:
            pass

    for _ in range(40):         # PPSSPP may hold a file for a moment after it is closed
        shutil.rmtree(app_dir, onexc=writable_again)
        if not app_dir.exists():
            return
        time.sleep(0.25)
    print(f"--- {app_dir} could not be removed: remove it by hand")


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    ap.add_argument("--ppsspp", type=Path, required=True, help="the folder with PPSSPP and memstick/")
    ap.add_argument("--eboot", type=Path, default=ROOT / "out" / "psp" / "PSPController" / "EBOOT.PBP")
    ap.add_argument("--out", type=Path, default=ROOT / "out" / "ppsspp_shots")
    ap.add_argument("--timeout", type=float, default=60.0)
    args = ap.parse_args()

    if not args.eboot.is_file():
        raise SystemExit(f"{args.eboot} not found: build the PSP parts first (tools/build-psp.sh).")
    exe = next((args.ppsspp / n for n in EXECUTABLES if (args.ppsspp / n).is_file()), None)
    if exe is None:
        raise SystemExit(f"No PPSSPP executable in {args.ppsspp}")

    app_dir = args.ppsspp / "memstick" / "PSP" / "GAME" / TEST_FOLDER
    remove_test_folder(app_dir)
    app_dir.mkdir(parents=True)
    shutil.copy2(args.eboot, app_dir / "EBOOT.PBP")
    (app_dir / "autotest.txt").write_text("tour\n", encoding="ascii")

    done = app_dir / "shots" / "done.txt"
    showing = app_dir / "shots" / "showing.txt"
    on_windows = sys.platform == "win32"
    if on_windows:
        import ctypes

        # Real pixels, not the system's scaled stand-ins, on a screen with scaling.
        ctypes.windll.user32.SetProcessDpiAwarenessContext(ctypes.c_void_p(-4))
    screens: dict[str, object] = {}
    process = subprocess.Popen([str(exe), str(app_dir / "EBOOT.PBP")], cwd=str(args.ppsspp))
    deadline = time.monotonic() + args.timeout
    window = None
    try:
        while not done.exists():
            if process.poll() is not None:
                print(f"PPSSPP exited early with code {process.returncode}")
                break
            if time.monotonic() > deadline:
                print(f"timed out after {args.timeout:.0f} s")
                break
            if on_windows:
                window = window or find_window(process.pid)
                number = showing.read_text(encoding="ascii", errors="replace").strip() if showing.exists() else ""
                if window and len(number) == 2 and number not in screens:
                    time.sleep(0.25)  # shown for 0.7 s: well on the screen by now
                    picture = grab(window)
                    if picture is not None:
                        screens[number] = picture
            time.sleep(0.05)
    finally:
        time.sleep(0.8)
        if process.poll() is None:
            process.terminate()
            try:
                process.wait(10)
            except subprocess.TimeoutExpired:
                process.kill()

    states = app_dir / "shots" / "states.txt"
    got = states.read_text(encoding="utf-8").splitlines() if states.exists() else []
    finished = done.exists()
    written = convert_shots(app_dir / "shots", args.out)
    remove_test_folder(app_dir)
    print("\n".join(got))
    print(f"--- {len(written)} screenshots in {args.out}")

    ok = finished
    if on_windows:
        ok = compare_screens(written, screens, args.out / "screen") and ok
    if EXPECTED.exists():
        want = EXPECTED.read_text(encoding="utf-8").splitlines()
        if got != want:
            print("--- the tour differs from psp/tests/tour.expected")
            for a, b in zip(got + ["(missing)"] * len(want), want + ["(nothing)"] * len(got)):
                if a != b:
                    print(f"    got {a!r}, expected {b!r}")
            ok = False
        else:
            print(f"--- all {len(want)} lines as expected")
    return 0 if ok and len(written) > 0 else 1


if __name__ == "__main__":
    sys.exit(main())
