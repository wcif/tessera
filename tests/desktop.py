"""Real keyboard, mouse and screen access, for X11 (xdotool) and Windows."""

import subprocess
import sys
import time

WINDOWS = sys.platform == "win32"

if WINDOWS:
    import ctypes
    from ctypes import wintypes

    user32 = ctypes.WinDLL("user32")
    kernel32 = ctypes.WinDLL("kernel32")
    kernel32.OpenProcess.restype = wintypes.HANDLE
    kernel32.WaitForSingleObject.argtypes = [wintypes.HANDLE, wintypes.DWORD]
    user32.SetForegroundWindow.argtypes = [wintypes.HWND]
    user32.GetWindowThreadProcessId.argtypes = [wintypes.HWND, ctypes.c_void_p]
    user32.SetProcessDPIAware()
    CODES = {"Escape": 0x1B, "ctrl": 0x11, "alt": 0x12, "shift": 0x10, "Return": 0x0D, "space": 0x20}

    def _window(pid):
        found = []

        @ctypes.WINFUNCTYPE(wintypes.BOOL, wintypes.HWND, wintypes.LPARAM)
        def visit(window, _):
            owner = wintypes.DWORD()
            user32.GetWindowThreadProcessId(window, ctypes.byref(owner))
            name = ctypes.create_unicode_buffer(64)
            user32.GetClassNameW(window, name, 64)
            if owner.value == pid and name.value == "MozillaWindowClass" \
                    and user32.IsWindowVisible(window):
                found.append(window)
            return True

        user32.EnumWindows(visit, 0)
        return found[0]

    def focus(pid):
        window = _window(pid)
        # Only the foreground program may hand over the foreground, so act as it.
        ours = kernel32.GetCurrentThreadId()
        theirs = user32.GetWindowThreadProcessId(user32.GetForegroundWindow(), None)
        user32.AttachThreadInput(ours, theirs, True)
        user32.SetForegroundWindow(window)
        user32.AttachThreadInput(ours, theirs, False)
        time.sleep(0.1)

    def press(combination):
        codes = [CODES.get(k) or ord(k.upper()) for k in combination.split("+")]
        for code in codes:
            user32.keybd_event(code, user32.MapVirtualKeyW(code, 0), 0, 0)
        for code in reversed(codes):
            user32.keybd_event(code, user32.MapVirtualKeyW(code, 0), 2, 0)
        time.sleep(0.06)

    def move(x, y):
        user32.SetCursorPos(int(x), int(y))

    def button(down):
        user32.mouse_event(2 if down else 4, 0, 0, 0, 0)

    def powershell(script):
        return subprocess.run(["powershell", "-NoProfile", "-Command", script],
                              capture_output=True, text=True, check=True).stdout.strip()

    def screenshot(path):
        script = (
            "Add-Type -AssemblyName System.Windows.Forms,System.Drawing;"
            "$b=[Windows.Forms.Screen]::PrimaryScreen.Bounds;"
            "$i=New-Object Drawing.Bitmap $b.Width,$b.Height;"
            "[Drawing.Graphics]::FromImage($i).CopyFromScreen(0,0,0,0,$i.Size);"
            f"$i.Save('{path}')"
        )
        powershell(script)

    def kill(pid):
        subprocess.run(["taskkill", "/F", "/T", "/PID", str(pid)], capture_output=True)

    def wait(pid, seconds):
        handle = kernel32.OpenProcess(0x00100000, False, pid)
        if handle:
            kernel32.WaitForSingleObject(handle, seconds * 1000)
            kernel32.CloseHandle(wintypes.HANDLE(handle))

else:
    import os
    import signal

    def focus(pid):
        found = subprocess.run(
            ["xdotool", "search", "--onlyvisible", "--class", "tessera"],
            capture_output=True, text=True, check=True,
        ).stdout.split()
        subprocess.run(["xdotool", "windowfocus", "--sync", found[-1]], check=True)

    def press(combination):
        subprocess.run(["xdotool", "key", combination], check=True)
        time.sleep(0.06)

    def move(x, y):
        subprocess.run(["xdotool", "mousemove", "--sync", str(int(x)), str(int(y))])

    def button(down):
        subprocess.run(["xdotool", "mousedown" if down else "mouseup", "1"], check=True)

    def screenshot(path):
        subprocess.run(["import", "-window", "root", str(path)], check=True)

    def kill(pid):
        try:
            os.kill(pid, signal.SIGKILL)
        except ProcessLookupError:
            pass

    def wait(pid, seconds):
        """The engine is our own child here, so `Popen.wait` covers it."""
