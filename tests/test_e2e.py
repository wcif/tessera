"""End-to-end tests: `python3 -m unittest discover tests` on a display.

TESSERA_ENGINE  folder of a Firefox install, if it is not in a usual place
TESSERA_UBLOCK  "default" to install uBlock Origin from addons.mozilla.org like
                users do, or the URL of another copy of its .xpi
"""

import os
import subprocess
import tempfile
import time
import unittest

import browser
import desktop
from browser import Browser

UBLOCK = os.environ.get("TESSERA_UBLOCK")


class Eventually(unittest.TestCase):
    def eventually(self, check, expected, timeout=8):
        """Passes as soon as `check()` returns `expected`. It is not asked again
        after that: a loading tile's title changes back and forth for a moment."""
        end = time.time() + timeout
        while (value := check()) != expected:
            if time.time() > end:
                self.assertEqual(value, expected)
            time.sleep(0.05)


class Case(Eventually):
    config = 'ublock_url = ""'

    @classmethod
    def setUpClass(cls):
        cls.site, cls.requests = browser.serve_pages()
        cls.folder = tempfile.TemporaryDirectory(ignore_cleanup_errors=True)
        cls.browser = Browser(cls.folder.name, cls.config)

    @classmethod
    def tearDownClass(cls):
        cls.browser.kill()
        cls.folder.cleanup()

    def page(self, name):
        self.browser.open(f"{self.site}/{name}")


class Tiling(Case):
    def setUp(self):
        # Back to a single blank tile on workspace 1 in the default layout.
        self.browser.js(
            """const t = window.tessera;
               const old = [...gBrowser.tabs];
               gBrowser.selectedTab = gBrowser.addTrustedTab("about:blank");
               for (const tab of old) gBrowser.removeTab(tab, {animate: false});
               t.run("send-1");
               if (document.querySelector(".tessera-layout").getAttribute("value") == "[]=")
                 t.run("layout");"""
        )
        self.assertEqual(self.browser.workspace(), 1)

    def replace_blank(self, name):
        url = f"{self.site}/{name}"
        self.browser.js("gBrowser.selectedBrowser.fixupAndLoadURIString(arguments[0], "
                        "{triggeringPrincipal: document.nodePrincipal})", url)
        self.browser.wait_loaded(url)

    def test_every_visible_tile_is_running_and_hidden_ones_are_not(self):
        b = self.browser
        self.replace_blank("a")
        self.page("b")
        b.run("workspace-2")
        self.replace_blank("c")
        active = lambda: dict(b.js(
            browser.NAME +
            "return gBrowser.tabs.map(t => [name(t), t.linkedBrowser.docShellIsActive])"))
        self.eventually(active, {"a": False, "b": False, "c": True})
        b.run("workspace-1")
        self.eventually(active, {"a": True, "b": True, "c": False})
        self.assertEqual(set(b.tiles()), {"a", "b"})

    def test_real_keys_drive_the_window_manager(self):
        b = self.browser
        self.replace_blank("a")
        self.page("b")
        b.js("gBrowser.selectedBrowser.focus()")
        left = b.tiles()["a"]
        b.key("alt+h")
        self.eventually(b.focused, "a")
        b.key("alt+l")
        self.eventually(b.focused, "b")
        b.key("alt+shift+h")
        self.eventually(lambda: b.tiles()["b"], left)
        b.key("alt+f")
        self.eventually(lambda: list(b.tiles()), ["b"])
        b.key("alt+f")
        self.eventually(lambda: len(b.tiles()), 2)
        symbol = lambda: b.js(
            "return document.querySelector('.tessera-layout').getAttribute('value')")
        b.key("alt+t")
        self.eventually(symbol, "[]=")
        b.key("alt+t")
        self.eventually(symbol, "[\\]")
        b.key("alt+shift+3")
        self.eventually(b.workspace, 3)
        self.assertEqual(list(b.tiles()), ["b"])
        b.key("alt+1")
        self.eventually(b.workspace, 1)
        b.key("alt+Return")
        self.eventually(lambda: len(b.tiles()), 2)
        self.assertTrue(b.js("return gURLBar.focused"))
        b.key("alt+q")
        self.eventually(lambda: list(b.tiles()), ["a"])

    def test_pages_get_normal_keys_but_not_shortcuts(self):
        b = self.browser
        self.replace_blank("typing")
        b.js("gBrowser.selectedBrowser.focus()")
        b.key("x", "alt+v", "y")
        self.eventually(lambda: b.content("document.body.dataset.keys"), "xAlty")

    def test_clicking_a_tile_focuses_it(self):
        b = self.browser
        self.replace_blank("a")
        self.page("b")
        b.click_tile("a")
        self.eventually(b.focused, "a")
        self.assertIn("/a", b.js("return gURLBar.value"))

    def test_dragging_a_gap_resizes(self):
        b = self.browser
        self.replace_blank("a")
        self.page("b")
        x, y, w, h = b.tiles()["a"]
        b.drag((x + w + 3, y + h / 2), (x + w + 3 - 200, y + h / 2))
        self.eventually(lambda: abs(b.tiles()["a"][2] - (w - 200)) <= 2, True)
        self.assertEqual(b.js("return gBrowser.tabpanels.hasAttribute('tessera-dragging')"), False)

    def test_closing_returns_to_the_last_used_tile(self):
        b = self.browser
        self.replace_blank("a")
        self.page("b")
        self.page("c")
        b.run("focus-left")
        self.assertEqual(b.focused(), "a")
        b.run("previous")
        self.assertEqual(b.focused(), "c")
        b.run("close")
        self.eventually(b.focused, "a")
        b.run("reopen")
        self.eventually(b.focused, "c")

    def test_blank_workspaces_leave_nothing_behind(self):
        b = self.browser
        self.replace_blank("a")
        b.run("workspace-5")
        b.run("workspace-6")
        # Swap the tile for one from Firefox's own new tab command.
        b.js("const old = gBrowser.selectedTab; BrowserCommands.openTab(); gBrowser.removeTab(old)")
        b.wait("return !gBrowser.selectedTab.hasAttribute('busy')")
        b.run("workspace-1")
        self.eventually(lambda: b.js("return gBrowser.tabs.length"), 1)

    def test_background_tabs_tile_without_stealing_focus(self):
        b = self.browser
        self.replace_blank("a")
        b.js("gBrowser.addTrustedTab(arguments[0])", f"{self.site}/bg")
        self.eventually(lambda: set(b.tiles()), {"a", "bg"})
        self.assertEqual(b.focused(), "a")

    def test_unloaded_tiles_come_back(self):
        b = self.browser
        self.replace_blank("a")
        self.page("b")
        self.page("c")
        b.run("workspace-2")
        self.replace_blank("d")
        b.js("window.tessera.unloadIdle(0)")
        loaded = lambda: b.js(
            browser.NAME + "return gBrowser.tabs.filter(t => t.linkedPanel).map(name)")
        self.eventually(loaded, ["d"])
        b.run("workspace-1")
        self.eventually(lambda: set(b.tiles()), {"a", "b", "c"})
        self.eventually(b.focused, "c")
        self.eventually(
            lambda: b.js("return gBrowser.tabs.some(t => t.hasAttribute('pending'))"), False)

    def test_page_fullscreen_covers_the_window(self):
        b = self.browser
        self.replace_blank("a")
        self.page("b")
        b.js("document.documentElement.setAttribute('inDOMFullscreen', 'true')")
        try:
            tiles = b.tiles()
            self.assertEqual(list(tiles), ["b"])
            self.assertEqual(
                list(tiles["b"][2:]),
                b.js("const r = gBrowser.tabpanels.getBoundingClientRect();"
                     "return [r.width, r.height]"))
        finally:
            b.js("document.documentElement.removeAttribute('inDOMFullscreen')")

    def test_a_hidden_bar_shows_while_typing_an_address(self):
        b = self.browser
        self.replace_blank("a")
        height = lambda: b.js(
            "return document.getElementById('navigator-toolbox').getBoundingClientRect().height")
        self.assertEqual(height(), 32)
        b.run("bar")
        try:
            self.eventually(height, 0)
            b.run("url")
            self.eventually(height, 32)
            b.js("gBrowser.selectedBrowser.focus()")
            self.eventually(height, 0)
        finally:
            b.run("bar")
        self.eventually(height, 32)

    @unittest.skipUnless(
        desktop.WINDOWS or "DBUS_SESSION_BUS_ADDRESS" in os.environ, "needs a D-Bus session")
    def test_links_from_other_programs_open_in_the_running_window(self):
        b = self.browser
        self.replace_blank("a")
        subprocess.run([browser.BINARY, f"{self.site}/external"], env=b.env,
                       stdout=b.log, stderr=b.log, timeout=15)
        self.eventually(b.focused, "external")
        self.assertEqual(set(b.tiles()), {"a", "external"})

    def test_the_address_and_icons_sit_inside_the_bar(self):
        b = self.browser
        self.replace_blank("a")
        box = lambda selector: b.js(
            "const r = document.querySelector(arguments[0]).getBoundingClientRect();"
            "return [r.left, r.top, r.right, r.bottom].map(Math.round)", selector)
        _, _, width, bar = box("#nav-bar")
        icons = b.js("""
            return [...document.querySelectorAll(
                "#nav-bar .toolbarbutton-icon, #identity-icon")].flatMap(e => {
              const r = e.getBoundingClientRect(), style = getComputedStyle(e);
              return r.width ? [[e.closest("[id]").id, r.top + parseFloat(style.paddingTop),
                                 r.bottom - parseFloat(style.paddingBottom)]] : []; })""")
        self.assertIn("PanelUI-menu-button", [name for name, _, _ in icons])
        for name, top, bottom in icons:
            self.assertGreaterEqual(top, 6, name)
            self.assertLessEqual(abs(top - (bar - bottom)), 1, f"{name} is not centered")
        _, top, _, bottom = box("#urlbar .urlbar-background")
        self.assertEqual((top, bottom), (4, bar - 4))
        b.key("alt+d", "a")
        b.wait("return document.getElementById('urlbar').hasAttribute('open')")
        try:
            field, results = box("#urlbar .urlbar-input-container"), box(".urlbarView")
            self.assertGreaterEqual(box("#urlbar .urlbar-background")[1], 1)
            self.assertGreaterEqual(field[1], 1, "the top edge is cut off")
            self.assertLess(field[3], bar)
            self.assertLessEqual(field[2] - field[0], width / 2 + 1)
            # One continuous outline.
            self.assertEqual((results[0], results[1], results[2]), (field[0], field[3], field[2]))
        finally:
            b.js("gURLBar.view.close(); gURLBar.handleRevert(); gBrowser.selectedBrowser.focus()")

    @unittest.skipUnless(desktop.WINDOWS, "the bar only doubles as a title bar on Windows")
    def test_dragging_the_bar_moves_the_window(self):
        b = self.browser
        b.js("window.restore()")
        try:
            for width in (900, 600, 520):
                b.js("window.resizeTo(arguments[0], 500); window.moveTo(60, 60)", width)
                self.eventually(lambda: b.js("return [outerWidth, screenX, screenY]"),
                                [width, 60, 60])
                desktop.focus(b.pid)
                # The middle of the free space on either side of the address.
                gaps = b.js("""
                    const box = id => document.getElementById(id).getBoundingClientRect();
                    const address = box("urlbar");
                    const icon = [...document.querySelectorAll("#nav-bar toolbarbutton")]
                      .map(e => e.getBoundingClientRect())
                      .filter(r => r.width && r.left >= address.right)
                      .reduce((a, r) => Math.min(a, r.left), innerWidth);
                    return [[box("tessera-bar").right, address.left], [address.right, icon]];""")
                self.assertGreaterEqual(gaps[0][1] - gaps[0][0], 48, (width, gaps))
                for left, right in gaps:
                    if right - left < 10:
                        continue
                    x, y = b.js("return [screenX, screenY]")
                    b.drag_window((left + right) / 2, 16, 48, 32)
                    self.eventually(lambda: b.js("return [screenX, screenY]"), [x + 48, y + 32])
        finally:
            b.js("window.maximize()")
            b.wait("return windowState == STATE_MAXIMIZED")

    @unittest.skipUnless(desktop.WINDOWS, "the bar only doubles as a title bar on Windows")
    def test_the_bar_has_window_buttons(self):
        b = self.browser
        sizes = b.js("""return ["min", "max", "restore", "close"].map(n => {
            const r = document.querySelector("#nav-bar .titlebar-" + n).getBoundingClientRect();
            return r.width >= 20 && r.height >= 20 && r.right <= innerWidth && r.top < 5; })""")
        self.assertEqual((sizes[0], sizes[1] or sizes[2], sizes[3]), (True, True, True), sizes)

    def test_it_calls_itself_tessera(self):
        b = self.browser
        self.replace_blank("a")
        self.eventually(lambda: b.js("return document.title"), "a — Tessera")
        name, program = b.js("""
            const strings = Services.strings.createBundle(
              "chrome://branding/locale/brand.properties");
            return [strings.GetStringFromName("brandShortName"),
                    Services.dirsvc.get("XREExeF", Ci.nsIFile).leafName];""")
        self.assertEqual(name, "Tessera")
        # Most Linux builds of Firefox start a second program, "-bin".
        self.assertIn(program, ["tessera.exe"] if desktop.WINDOWS else ["tessera", "tessera-bin"])
        logo, width = b.send("WebDriver:ExecuteAsyncScript", {"script": """
            const done = arguments[arguments.length - 1], image = new Image();
            image.onload = image.onerror = () => done([image.src, image.naturalWidth]);
            image.src = "chrome://branding/content/icon64.png";""", "args": []})["value"]
        self.assertEqual(width, 256, logo)

    @unittest.skipUnless(desktop.WINDOWS, "Windows shows the program's own name and icon")
    def test_windows_sees_a_separate_program(self):
        b = self.browser
        self.eventually(
            lambda: b.js("return Services.prefs.getStringPref('tessera.start_menu_entry', '')"),
            str(browser.BINARY))
        found = desktop.powershell("""
            $processes = Get-CimInstance Win32_Process | Where-Object {
              $_.ExecutablePath -like (Split-Path (Get-Process -Id %d).Path) + '\\*' }
            $info = (Get-Process -Id %d).MainModule.FileVersionInfo
            $link = [Environment]::GetFolderPath('Programs') + '\\Tessera.lnk'
            $target = (New-Object -ComObject WScript.Shell).CreateShortcut($link).TargetPath
            $app = Get-StartApps | Where-Object Name -eq 'Tessera'
            Add-Type -AssemblyName System.Drawing
            $icon = [Drawing.Icon]::ExtractAssociatedIcon((Get-Process -Id %d).Path).ToBitmap()
            @(($processes.Name | Sort-Object -Unique) -join ','; $info.FileDescription
              $info.CompanyName; $info.ProductName; $target; $app.AppID
              $icon.GetPixel(8, 16).Name) -join '|'""" % ((b.pid,) * 3))
        self.assertEqual(found.split("|"), [
            "tessera.exe", "Tessera", "Tessera", "Tessera", str(browser.BINARY), "Tessera",
            "ff89b4fa"])
        # Firefox would add these about ten seconds after starting.
        time.sleep(15)
        names = desktop.powershell(
            "Get-ChildItem ([Environment]::GetFolderPath('Programs')) -Name -Filter *.lnk")
        self.assertNotIn("Firefox", names)

    def test_no_script_errors(self):
        errors = self.browser.js(
            "return Services.console.getMessageArray().map(String)"
            ".filter(m => m.includes('tessera.cfg'))")
        self.assertEqual(errors, [])


class Session(Eventually):
    def test_tiles_return_to_their_workspaces(self):
        site, _ = browser.serve_pages()
        with tempfile.TemporaryDirectory(ignore_cleanup_errors=True) as home:
            b = Browser(home, 'ublock_url = ""')
            try:
                for name in ("a", "b", "c"):
                    b.open(f"{site}/{name}")
                b.run("send-4")
                b.run("workspace-1")
                b.quit()
                b = Browser(home, 'ublock_url = ""')
                b.wait("return gBrowser.tabs.length == 4")
                b.wait("return !window.tessera.restoring")
                self.assertEqual(b.workspace(), 1)
                self.eventually(lambda: set(b.tiles()), {"blank", "a", "b"})
                b.run("workspace-4")
                self.eventually(lambda: list(b.tiles()), ["c"])
            finally:
                b.kill()


class Customizing(Eventually):
    CONFIG = """ublock_url = "" # mine
[style]
accent = 'red' # not "blue"
font = "A # B"
# accent = "green"
[layout]
gap_in = 4
[style]
accent = "#00ff00"
"""

    def setUp(self):
        self.site, _ = browser.serve_pages()
        folder = tempfile.TemporaryDirectory(ignore_cleanup_errors=True)
        self.addCleanup(folder.cleanup)
        self.home = folder.name

    def start(self, config):
        b = Browser(self.home, config)
        self.addCleanup(b.kill)
        return b

    def theme(self, b, name):
        b.js("""[...document.querySelectorAll("#tessera-customize .tessera-theme")]
                  .find(e => e.textContent == arguments[0]).click()""", name)

    def change(self, b, key, value):
        b.js("""const input = document.querySelector(`#tessera-customize [data-key=${arguments[0]}]`);
                input[input.type == "checkbox" ? "checked" : "value"] = arguments[1];
                input.dispatchEvent(new Event("input"));""", key, value)

    def look(self, b):
        return b.js("""
            const root = getComputedStyle(document.documentElement);
            const of = name => root.getPropertyValue("--tessera-" + name);
            return [of("accent"), of("rounding"), of("font"),
                    document.querySelector(".tessera-space[current]").getAttribute("value"),
                    matchMedia("(prefers-color-scheme: dark)").matches]""")

    def test_a_theme_applies_at_once_and_is_still_there_after_a_restart(self):
        b = self.start(self.CONFIG)
        b.open(f"{self.site}/a")
        b.open(f"{self.site}/b")
        gap = lambda: b.tiles()["b"][1] - sum(b.tiles()["a"][1::2])
        b.key("alt+c")
        b.wait("return document.getElementById('tessera-customize')")
        self.theme(b, "Kawaii")
        kawaii = ["#e54d93", "18px", "Quicksand, Nunito, Comic Sans MS, Comic Neue, sans-serif",
                  "\u2665", False]
        self.eventually(lambda: self.look(b), kawaii)
        self.eventually(gap, 10)
        self.change(b, "gap_in", 21)
        self.eventually(gap, 21)
        self.eventually(lambda: "gap_in = 21" in b.config.read_text("utf-8"), True)

        text = b.config.read_text("utf-8")
        for line in ('ublock_url = "" # mine', 'accent = "#e54d93" # not "blue"',
                     '# accent = "green"', 'accent = "#e54d93"', "smart_gaps = false"):
            self.assertIn(line, text.splitlines())
        self.assertEqual(text.count("font ="), 1, text)
        b.quit()

        b = self.start(None)
        self.assertEqual(self.look(b), kawaii)
        self.assertNotIn("config.toml", (b.home / "log").read_text(errors="replace"))

    def test_changes_can_be_undone_and_mistakes_stay_harmless(self):
        b = self.start('ublock_url = ""')
        before = self.look(b)
        b.run("customize")
        self.change(b, "accent", "#123456")
        self.change(b, "dark", False)
        self.change(b, "font", '"unfinished')
        self.eventually(lambda: self.look(b)[0::4], ["#123456", False])
        b.js("[...document.querySelectorAll('#tessera-customize footer button')][0].click()")
        self.eventually(lambda: self.look(b), before)
        b.key("Escape")
        self.eventually(lambda: b.js("return !!document.getElementById('tessera-customize')"), False)

    def test_saying_so_when_the_file_cannot_be_changed(self):
        b = self.start('ublock_url = ""')
        b.config.write_bytes(b'font = "\xff"')  # not text, so it is left alone
        b.run("customize")
        self.theme(b, "Nord")
        self.eventually(lambda: "not saved" in b.js(
            "return document.querySelector('#tessera-customize [role=status]').textContent"), True)
        self.assertEqual(self.look(b)[0], "#88c0d0")
        self.assertEqual(b.config.read_bytes(), b'font = "\xff"')

    def test_only_empty_tiles_show_the_wallpaper(self):
        b = self.start('ublock_url = ""\n[style]\nwallpaper = "kawaii"')
        seen = lambda: b.js("""const b = gBrowser.selectedBrowser;
            return [b.currentURI.spec, getComputedStyle(b).opacity]""")
        b.run("new")
        self.eventually(seen, ["about:blank", "0"])
        b.js("""gBrowser.selectedBrowser.fixupAndLoadURIString(arguments[0],
                  {triggeringPrincipal: document.nodePrincipal})""", f"{self.site}/a")
        self.eventually(seen, [f"{self.site}/a", "1"])
        # An empty address, but a page wrote into it.
        b.js("Services.prefs.setBoolPref('dom.disable_open_during_load', false)")
        b.content("open('').document.write('hello')")
        self.eventually(seen, ["about:blank", "1"])


@unittest.skipUnless(UBLOCK, "TESSERA_UBLOCK is not set")
class Ublock(Case):
    config = "" if UBLOCK == "default" else f'ublock_url = "{UBLOCK}"'

    def test_it_is_installed_and_blocks_ads(self):
        b = self.browser
        b.wait("""const p = WebExtensionPolicy.getByID("uBlock0@raymondhill.net");
                  return p && p.active && p.privateBrowsingAllowed""", timeout=25)
        b.wait("""return document.getElementById("ublock0_raymondhill_net-browser-action")""")
        deadline = time.time() + 25
        # Filters load a moment after the extension starts.
        while time.time() < deadline:
            self.requests.clear()
            self.page(f"with-ads-{time.time()}")
            time.sleep(0.5)
            self.assertIn("/plain.js", self.requests)
            if browser.AD_PATH not in self.requests:
                return
            b.run("close")
        self.fail("the ad script was still requested")


if __name__ == "__main__":
    unittest.main()
