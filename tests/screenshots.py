"""Takes the pictures in docs/: `python3 tests/screenshots.py FOLDER`

Needs internet access, for uBlock Origin and the pages shown.
"""

import pathlib
import sys
import tempfile
import time

import browser
import desktop

PAGES = [
    "https://en.wikipedia.org/wiki/Tiling_window_manager",
    "https://www.rust-lang.org/",
    "https://developer.mozilla.org/en-US/docs/Web",
    "https://github.com/gorhill/uBlock",
]

folder = pathlib.Path(sys.argv[1]).resolve()
folder.mkdir(parents=True, exist_ok=True)
with tempfile.TemporaryDirectory(ignore_cleanup_errors=True) as home:
    b = browser.Browser(home, args=PAGES)
    try:
        time.sleep(20)  # long enough for the pages and uBlock Origin to arrive
        desktop.focus(b.pid)
        desktop.screenshot(folder / "dwindle.png")
        b.key("alt+t")
        time.sleep(2)
        desktop.screenshot(folder / "master.png")
        theme = """[...document.querySelectorAll("#tessera-customize .tessera-theme")]
                     .find(e => e.textContent == arguments[0]).click()"""
        b.key("alt+c")
        time.sleep(1)
        b.js(theme, "Kawaii")
        time.sleep(2)
        desktop.screenshot(folder / "customize.png")
        b.key("Escape")
        b.run("close")
        b.run("new")
        time.sleep(2)
        desktop.screenshot(folder / "kawaii.png")
        b.run("close")
        b.run("customize")
        b.js(theme, "Midnight")
        b.run("customize")
        b.js("window.restore(); window.resizeTo(screen.width * 0.7, screen.height * 0.75);"
             "window.moveTo(screen.width * 0.15, screen.height * 0.08)")
        time.sleep(2)
        b.key("alt+d", *"tiling")
        time.sleep(2)
        desktop.screenshot(folder / "address.png")
    finally:
        b.kill()
