"""Runs a built Tessera against a real Firefox and drives it over Marionette.

Only the standard library is used. On Linux a display is needed (Xvfb is fine),
and xdotool for the tests that press real keys.
"""

import http.server
import json
import os
import pathlib
import shutil
import socket
import subprocess
import threading
import time

import desktop

ROOT = pathlib.Path(__file__).resolve().parent.parent
BINARY = os.environ.get("TESSERA_BIN", str(ROOT / "target/release/tessera") + (".exe" if desktop.WINDOWS else ""))


# A path that EasyList, which ships inside uBlock Origin, blocks on any site.
AD_PATH = "/js/flyad.js"


# Names a tile by the last part of its address. Titles are no good for this:
# they change back and forth while a page is being restored.
NAME = """const name = tab => {
    const { spec } = tab.linkedBrowser.currentURI;
    const last = spec.split("/").pop();
    return ["about:blank", "blanktab.html"].includes(last) ? "blank" : last;
};
"""


def serve_pages():
    """Serves /<name> as a page titled <name>. Returns its address and a list
    that collects the paths requested."""
    requests = []

    class Handler(http.server.BaseHTTPRequestHandler):
        def do_GET(self):
            requests.append(self.path)
            name = self.path.strip("/") or "index"
            hue = sum(map(ord, name)) * 47 % 360
            body = f"""<!doctype html><title>{name}</title>
                <body style="background:hsl({hue} 45% 22%);color:#eee;font:20px sans-serif">
                <h1>{name}</h1><input id=box autofocus> <a href="/{name}-link">link</a>
                <script>document.body.dataset.keys="";
                addEventListener("keydown",e=>document.body.dataset.keys+=e.key)</script>"""
            if name.startswith("with-ads"):
                body += f'<script src="{AD_PATH}"></script><script src="/plain.js"></script>'
            self.send_response(200)
            self.send_header("Content-Type", "text/html")
            self.end_headers()
            self.wfile.write(body.encode())

        def log_message(self, *args):
            pass

    server = http.server.ThreadingHTTPServer(("127.0.0.1", 0), Handler)
    threading.Thread(target=server.serve_forever, daemon=True).start()
    return f"http://127.0.0.1:{server.server_port}", requests


class Browser:
    """One running Tessera with its own home folder."""

    def __init__(self, home, config="", args=()):
        self.home = pathlib.Path(home)
        if desktop.WINDOWS:
            folder = self.home / "Roaming/tessera"
            self.data = self.home / "Local/tessera"
        else:
            folder = self.home / ".config/tessera"
            self.data = self.home / ".local/share/tessera"
        folder.mkdir(parents=True, exist_ok=True)
        engine = os.environ.get("TESSERA_ENGINE", "")
        self.config = folder / "config.toml"
        if config is not None:  # None keeps what the last run left.
            self.config.write_text(f"[general]\nengine = '{engine}'\n{config}\n")
        skip = ("XDG_CONFIG_HOME", "XDG_DATA_HOME")
        self.env = {k: v for k, v in os.environ.items() if k not in skip}
        if desktop.WINDOWS:
            self.env.update(APPDATA=str(self.home / "Roaming"),
                            LOCALAPPDATA=str(self.home / "Local"), TESSERA_NO_DIALOGS="1")
        else:
            self.env.update(HOME=str(self.home))
        self.env.update(MOZ_CRASHREPORTER_DISABLE="1", MOZ_REMOTE_ALLOW_SYSTEM_ACCESS="1")
        self.log = open(self.home / "log", "ab")
        self.port = self._free_port()
        self._set_port()
        self.pid = None
        self.process = subprocess.Popen(
            [BINARY, "--marionette", *args], env=self.env, stdout=self.log, stderr=self.log,
        )
        self.socket = self._connect()
        self.serial = 0
        self._read()  # greeting
        # On Windows the engine is not the process we started.
        session = self.send("WebDriver:NewSession", {})
        self.pid = session["capabilities"]["moz:processID"]
        self.send("Marionette:SetContext", {"value": "chrome"})
        try:
            self.wait("return !!window.tessera", timeout=20)
        except AssertionError:
            errors = self.js("return Services.console.getMessageArray().map(String)")
            self.kill()
            raise RuntimeError("\n".join(e for e in errors if "tessera" in e.lower()))

    @staticmethod
    def _free_port():
        with socket.socket() as s:
            s.bind(("127.0.0.1", 0))
            return s.getsockname()[1]

    def _set_port(self):
        profile = self.data / "profile"
        profile.mkdir(parents=True, exist_ok=True)
        (profile / "user.js").write_text(f'user_pref("marionette.port", {self.port});\n')

    def _connect(self):
        for _ in range(300):
            if self.process.poll():
                raise RuntimeError((self.home / "log").read_text(errors="replace"))
            try:
                return socket.create_connection(("127.0.0.1", self.port), timeout=30)
            except OSError:
                time.sleep(0.1)
        raise TimeoutError("the browser did not open its Marionette port")

    def _read(self):
        size = b""
        while not size.endswith(b":"):
            byte = self.socket.recv(1)
            if not byte:
                raise ConnectionError("browser closed the connection")
            size += byte
        left, data = int(size[:-1]), b""
        while len(data) < left:
            data += self.socket.recv(left - len(data))
        return json.loads(data)

    def send(self, command, params):
        self.serial += 1
        message = json.dumps([0, self.serial, command, params]).encode()
        self.socket.sendall(b"%d:%s" % (len(message), message))
        _, _, error, result = self._read()
        if error:
            raise RuntimeError(f"{error['error']}: {error['message']}")
        return result

    def js(self, script, *args):
        """Runs a script in the browser window and returns its result."""
        params = {"script": script, "args": args, "sandbox": None, "newSandbox": False}
        return self.send("WebDriver:ExecuteScript", params)["value"]

    def wait(self, script, *args, timeout=15):
        end = time.time() + timeout
        while True:
            value = self.js(script, *args)
            if value:
                return value
            if time.time() > end:
                raise AssertionError(f"timed out waiting for: {script}")
            time.sleep(0.05)

    def run(self, action):
        self.js("window.tessera.run(arguments[0])", action)

    def open(self, url):
        """Opens a page in a new focused tile and waits for it to load."""
        self.js(
            """gBrowser.selectedTab = gBrowser.addTrustedTab(arguments[0], {skipAnimation: true})""",
            url,
        )
        self.wait_loaded(url)

    def wait_loaded(self, url):
        self.wait(
            """const b = gBrowser.selectedBrowser;
               return b.currentURI.spec == arguments[0] && !gBrowser.selectedTab.hasAttribute("busy")
                 && b.contentTitle""",
            url,
        )

    def tiles(self):
        """Visible tiles as {name: (x, y, w, h)}, measured from the real panels."""
        return {
            t[0]: tuple(t[1:])
            for t in self.js(
                NAME + """const o = gBrowser.tabpanels.getBoundingClientRect();
                   return gBrowser.tabs.filter(t => t.linkedPanel).map(t => {
                     const p = document.getElementById(t.linkedPanel);
                     const r = p.getBoundingClientRect();
                     return [p, [name(t), r.x - o.x, r.y - o.y, r.width, r.height]];
                   }).filter(([p]) => p.classList.contains("tessera-tile")
                     && getComputedStyle(p).visibility == "visible").map(([, r]) => r)"""
            )
        }

    def focused(self):
        return self.js(NAME + "return name(gBrowser.selectedTab)")

    def workspace(self):
        return self.js(
            """return Number(document.querySelector(".tessera-space[current]").value
                 ?? document.querySelector(".tessera-space[current]").getAttribute("value"))"""
        )

    def key(self, *keys):
        """Presses real keys, such as "alt+h"."""
        desktop.focus(self.pid)
        for combination in keys:
            desktop.press(combination)

    def point(self, x, y):
        """Moves the mouse to a point given relative to the tiled area."""
        left, top = self.js(
            """const o = gBrowser.tabpanels.getBoundingClientRect();
               return [mozInnerScreenX + o.x, mozInnerScreenY + o.y]"""
        )
        scale = self.js("return devicePixelRatio")
        desktop.move((left + x) * scale, (top + y) * scale)
        time.sleep(0.1)

    def click_tile(self, name):
        x, y, w, h = self.tiles()[name]
        self.point(x + w / 2, y + h - 30)
        desktop.button(True)
        desktop.button(False)

    def drag(self, start, end):
        self.point(*start)
        desktop.button(True)
        self.point((start[0] + end[0]) / 2, (start[1] + end[1]) / 2)
        self.point(*end)
        desktop.button(False)

    def drag_window(self, x, y, across, down):
        """Drags the window by a point in it. No scripts run while dragging,
        because Windows then keeps the engine's main thread busy."""
        left, top, scale = self.js("return [mozInnerScreenX, mozInnerScreenY, devicePixelRatio]")
        for step in range(5):
            desktop.move((left + x + across * step / 4) * scale,
                         (top + y + down * step / 4) * scale)
            time.sleep(0.1)
            if step == 0:
                desktop.button(True)
                time.sleep(0.1)
        desktop.button(False)

    def content(self, expression):
        """Evaluates an expression in the focused tile's page."""
        wanted = self.js("return gBrowser.selectedBrowser.currentURI.spec")
        for candidate in self.send("WebDriver:GetWindowHandles", {}):
            self.send("WebDriver:SwitchToWindow", {"handle": candidate, "focus": False})
            self.send("Marionette:SetContext", {"value": "content"})
            try:
                url, value = self.js(f"return [location.href, {expression}]")
            finally:
                self.send("Marionette:SetContext", {"value": "chrome"})
            if url == wanted:
                return value
        raise LookupError(wanted)

    def quit(self):
        try:
            self.send("Marionette:Quit", {"flags": ["eForceQuit"]})
        except (ConnectionError, OSError):
            pass
        self.socket.close()
        self.process.wait(30)
        desktop.wait(self.pid, 30)
        self.log.close()

    def kill(self):
        if self.pid:
            desktop.kill(self.pid)
        if self.process.poll() is None:
            self.process.kill()
            self.process.wait()


def fresh_home(path):
    shutil.rmtree(path, ignore_errors=True)
    os.makedirs(path)
    return path
