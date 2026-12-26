// The glue between Gecko and the window manager in core/. All decisions about
// workspaces, layouts and focus are made there; this file maps tabs to tile
// ids, applies the rectangles that come back, and forwards input.
//
// CONFIG, STYLE and LIBRARY are defined above by the launcher.

defaultPref("browser.startup.page", CONFIG.general.restore_session ? 3 : 1);
applyPrefs();

const { ctypes } = ChromeUtils.importESModule("resource://gre/modules/ctypes.sys.mjs");

// The native library built from core/. Signatures mirror core/src/ffi.rs:
// the return type, then the arguments.
const core = (() => {
  const file = Services.dirsvc.get("GreD", Ci.nsIFile);
  file.append(LIBRARY);
  const library = ctypes.open(file.path);
  const types = {
    v: ctypes.void_t,
    w: ctypes.voidptr_t,
    b: ctypes.bool,
    i: ctypes.int32_t,
    u: ctypes.uint32_t,
    f: ctypes.float32_t,
    t: ctypes.int32_t.ptr,
  };
  const signatures = {
    new: "wffbubf", free: "vw", area: "vwff", gaps: "vwffb",
    add: "uwuu", remove: "vwu", successor: "uwu", focus: "vwu", focused: "uw",
    view: "uwu", send: "vwu", space_of: "uwu", neighbour: "uwu", cycle: "uwi",
    swap: "vwu", resize: "vwuf", promote: "vw",
    toggle_layout: "vw", toggle_split: "vw", toggle_fullscreen: "vw",
    grab: "bwff", drag: "vwff",
    current: "uw", len: "uwu", position: "uw",
    is_fullscreen: "bw", is_master: "bw", tiles: "tw",
  };
  return Object.fromEntries(
    Object.entries(signatures).map(([name, signature]) => [
      name,
      library.declare("wm_" + name, ctypes.default_abi, ...[...signature].map(t => types[t])),
    ])
  );
})();

const DIRECTIONS = ["left", "down", "up", "right"];
const WORKSPACE_KEY = "tessera-workspace";
// What Alt+Enter opens, and what Firefox's own Ctrl+T opens.
const BLANK_PAGES = ["about:blank", "about:newtab", "chrome://browser/content/blanktab.html"];

class Shell {
  constructor(window) {
    const { layout } = CONFIG;
    this.window = window;
    this.document = window.document;
    this.gBrowser = window.gBrowser;
    this.panels = window.gBrowser.tabpanels;
    this.wm = core.new(
      layout.gap_in, layout.gap_out, layout.smart_gaps, layout.max_tiles,
      layout.default == "master", layout.master_ratio
    );
    this.tabs = new Map(); // tile id -> tab
    this.ids = new WeakMap(); // tab -> tile id
    this.shown = new Map(); // visible tab -> its panel
    this.hiddenSince = new WeakMap(); // tab -> when it was last on screen
    this.nextId = 1;
    this.waking = false;
    this.customize = new Customize(window);

    this.buildBar();
    this.patchTabbrowser();
    this.listen();
    this.measure();
    for (const tab of this.gBrowser.tabs) {
      this.add(tab);
    }
    core.focus(this.wm, this.ids.get(this.gBrowser.selectedTab));
    this.apply();
  }

  // --- Tabs and tiles ---

  add(tab, space = 0) {
    let id = this.ids.get(tab);
    if (!id) {
      id = this.nextId++;
      this.ids.set(tab, id);
    }
    this.tabs.set(id, tab);
    core.add(this.wm, id, space);
  }

  select(id) {
    const tab = this.tabs.get(id);
    if (tab) {
      this.gBrowser.selectedTab = tab;
      this.gBrowser.selectedBrowser.focus();
    }
  }

  open() {
    this.gBrowser.selectedTab = this.gBrowser.addTrustedTab("about:blank", {
      skipAnimation: true,
    });
    this.focusUrl();
  }

  close(tab) {
    this.gBrowser.removeTab(tab, { animate: false });
  }

  // Shows a hidden bar for as long as the address is being edited.
  focusUrl() {
    const root = this.document.documentElement;
    const { gURLBar } = this.window;
    if (root.hasAttribute("tessera-nobar")) {
      root.removeAttribute("tessera-nobar");
      gURLBar.inputField.addEventListener(
        "blur", () => root.setAttribute("tessera-nobar", "true"), { once: true }
      );
    }
    gURLBar.focus();
    gURLBar.select();
  }

  // An untouched new tile, which is not worth keeping around.
  isBlank(tab) {
    const browser = tab.linkedPanel && tab.linkedBrowser;
    return (
      browser &&
      BLANK_PAGES.includes(browser.currentURI.spec) &&
      !tab.hasAttribute("busy") &&
      !tab.hasAttribute("pending") &&
      !browser.canGoBack &&
      // A page can open an empty window and write into it.
      !browser.browsingContext?.opener
    );
  }

  view(space) {
    if (space == core.current(this.wm)) {
      return;
    }
    const left = this.gBrowser.selectedTab;
    const wasPlaceholder =
      core.len(this.wm, core.current(this.wm)) == 1 && this.isBlank(left);
    const id = core.view(this.wm, space);
    // Gecko always needs a selected tab, so an empty workspace gets a new tile.
    if (id) {
      this.select(id);
    } else {
      this.open();
    }
    if (wasPlaceholder) {
      this.close(left);
    }
  }

  // --- Drawing ---

  measure() {
    const { width, height } = this.panels.getBoundingClientRect();
    core.area(this.wm, width, height);
  }

  readTiles() {
    const at = core.tiles(this.wm);
    const count = at.contents;
    const data = ctypes.cast(at, ctypes.int32_t.array(1 + count * 5).ptr).contents;
    return Array.from({ length: count }, (_, i) => {
      const [id, x, y, w, h] = [1, 2, 3, 4, 5].map(n => data[i * 5 + n]);
      return { tab: this.tabs.get(id), x, y, w, h };
    });
  }

  apply() {
    if (this.waking) {
      return;
    }
    const tiles = this.readTiles();
    this.wake(tiles.map(t => t.tab));

    const before = this.shown;
    this.shown = new Map();
    const focused = this.gBrowser.selectedTab;
    for (const { tab, x, y, w, h } of tiles) {
      const panel = this.document.getElementById(tab.linkedPanel);
      this.shown.set(tab, panel);
      panel.classList.add("tessera-tile");
      panel.classList.toggle("tessera-focused", tab == focused);
      panel.classList.toggle("tessera-blank", !!this.isBlank(tab));
      panel.style.setProperty("--tile-x", x + "px");
      panel.style.setProperty("--tile-y", y + "px");
      panel.style.setProperty("--tile-w", w + "px");
      panel.style.setProperty("--tile-h", h + "px");
    }
    this.panels.toggleAttribute("tessera-alone", tiles.length == 1 && CONFIG.layout.smart_gaps);

    const active = !this.document.hidden;
    for (const tab of this.shown.keys()) {
      if (active && !tab.linkedBrowser.docShellIsActive) {
        tab.linkedBrowser.docShellIsActive = true;
      }
    }
    for (const [tab, panel] of before) {
      if (this.shown.has(tab)) {
        continue;
      }
      panel.classList.remove("tessera-tile", "tessera-focused");
      this.hiddenSince.set(tab, Date.now());
      if (tab.linkedPanel && !this.gBrowser.shouldActivateDocShell(tab.linkedBrowser)) {
        tab.linkedBrowser.docShellIsActive = false;
      }
    }
    this.save();
    this.drawBar();
  }

  // After the Customize panel changed something.
  restyle() {
    const { gap_in, gap_out, smart_gaps } = CONFIG.layout;
    core.gaps(this.wm, gap_in, gap_out, smart_gaps);
    this.nameSpaces();
    this.apply();
    this.customize.refresh();
  }

  // Unloaded tabs only load when Gecko selects them, so tiles that become
  // visible unloaded are selected in turn before returning to the focused one.
  wake(tabs) {
    const asleep = tabs.filter(t => !t.linkedPanel || t.hasAttribute("pending"));
    const focused = this.gBrowser.selectedTab;
    if (!asleep.some(t => t != focused)) {
      return;
    }
    this.waking = true;
    for (const tab of asleep) {
      this.gBrowser.selectedTab = tab;
    }
    this.gBrowser.selectedTab = focused;
    this.waking = false;
  }

  // Unloads tiles that have been off screen for a while. Gecko itself refuses
  // to discard tabs it would be wrong to, such as ones with unsaved input.
  unloadIdle(maxAge) {
    for (const tab of this.tabs.values()) {
      if (
        !this.shown.has(tab) &&
        tab.linkedPanel &&
        !tab.selected &&
        !tab.soundPlaying &&
        !tab.pictureinpicture &&
        !tab.hasAttribute("sharing") &&
        !tab.hasAttribute("busy") &&
        Date.now() - (this.hiddenSince.get(tab) ?? tab.lastAccessed) >= maxAge
      ) {
        this.gBrowser.discardBrowser(tab);
      }
    }
  }

  // --- Session ---

  save() {
    if (this.restoring) {
      return;
    }
    const { SessionStore } = this.window;
    for (const [id, tab] of this.tabs) {
      const space = String(core.space_of(this.wm, id));
      if (SessionStore.getCustomTabValue(tab, WORKSPACE_KEY) != space) {
        SessionStore.setCustomTabValue(tab, WORKSPACE_KEY, space);
      }
    }
  }

  // Tabs appear before their saved workspace is known; sort them out after.
  restore() {
    this.restoring = false;
    const tabs = [...this.gBrowser.tabs].filter(t => this.ids.has(t));
    for (const tab of tabs) {
      core.remove(this.wm, this.ids.get(tab));
    }
    for (const tab of tabs) {
      this.add(tab, Number(this.window.SessionStore.getCustomTabValue(tab, WORKSPACE_KEY)) || 0);
    }
    core.focus(this.wm, this.ids.get(this.gBrowser.selectedTab));
    this.apply();
  }

  // --- Gecko hooks ---

  patchTabbrowser() {
    const { gBrowser } = this;
    // Gecko keeps every browser in this list painted and running, not only
    // the selected one. It exists for its own two-pane split view.
    Object.defineProperty(gBrowser, "splitViewBrowsers", {
      configurable: true,
      get: () => [...this.shown.keys()].filter(t => t.linkedPanel).map(t => t.linkedBrowser),
    });
    const original = gBrowser._findTabToBlurTo;
    gBrowser._findTabToBlurTo = (tab, excluded = []) => {
      const next = this.tabs.get(core.successor(this.wm, this.ids.get(tab) ?? 0));
      return tab.selected && next && !next.closing && !excluded.includes(next)
        ? next
        : original.call(gBrowser, tab, excluded);
    };
  }

  listen() {
    const { window, panels } = this;
    const { tabContainer } = this.gBrowser;
    const on = (target, type, handler, capture = false) =>
      target.addEventListener(type, handler, capture);

    on(tabContainer, "TabOpen", e => {
      this.add(e.target);
      this.apply();
    });
    on(tabContainer, "TabClose", e => {
      const id = this.ids.get(e.target);
      core.remove(this.wm, id);
      this.tabs.delete(id);
      // Its panel is about to go; the tab selected next triggers the redraw,
      // unless a tab in the background was closed.
      this.shown.delete(e.target);
      if (!e.target.selected) {
        this.apply();
      }
    });
    on(tabContainer, "TabSelect", e => {
      if (!this.waking && this.ids.has(e.target)) {
        core.focus(this.wm, this.ids.get(e.target));
        this.apply();
      }
    });
    on(tabContainer, "TabAttrModified", e =>
      this.shown.get(e.target)?.classList.toggle("tessera-blank", !!this.isBlank(e.target)));
    on(tabContainer, "TabBrowserDiscarded", e => this.shown.delete(e.target));
    on(window, "SSWindowStateBusy", () => (this.restoring = true));
    on(window, "SSWindowStateReady", () => this.restore());

    // Clicking a page focuses its browser, which makes it the current tile.
    const selectFrom = target => {
      const panel = target.closest?.(".tessera-tile");
      const tab = panel && this.gBrowser.tabs.find(t => t.linkedPanel == panel.id);
      if (tab && !tab.selected && !this.waking) {
        this.gBrowser.selectedTab = tab;
      }
    };
    on(panels, "focus", e => selectFrom(e.target), true);
    on(panels, "mousedown", e => {
      if (e.target == panels) {
        this.startDrag(e);
      } else {
        selectFrom(e.target);
      }
    }, true);
    if (CONFIG.layout.focus_follows_mouse) {
      on(panels, "mouseover", e => {
        if (!window.gURLBar.focused && !this.dragging) {
          selectFrom(e.target);
        }
      });
    }

    on(window, "keydown", e => this.onKey(e), true);
    // Held so Gecko does not act on the key's later events either.
    for (const type of ["keypress", "keyup"]) {
      on(window, type, e => this.bindFor(e) && this.swallow(e), true);
    }

    new window.ResizeObserver(() => {
      this.measure();
      this.apply();
    }).observe(panels);

    const { unload_after } = CONFIG.general;
    if (unload_after > 0) {
      window.setInterval(() => this.unloadIdle(unload_after * 60000), 60000);
    }
    on(window, "unload", () => {
      core.free(this.wm);
      this.wm = null;
    });
  }

  startDrag(event) {
    const { window, panels } = this;
    const origin = panels.getBoundingClientRect();
    const point = e => [e.clientX - origin.x, e.clientY - origin.y];
    if (event.button != 0 || !core.grab(this.wm, ...point(event))) {
      return;
    }
    event.preventDefault();
    this.dragging = true;
    // Without this, moves over a page would go to the page.
    panels.setAttribute("tessera-dragging", "true");
    const move = e => {
      core.drag(this.wm, ...point(e));
      this.apply();
    };
    window.addEventListener("mousemove", move, true);
    window.addEventListener("mouseup", () => {
      window.removeEventListener("mousemove", move, true);
      panels.removeAttribute("tessera-dragging");
      this.dragging = false;
    }, { capture: true, once: true });
  }

  // --- Keys ---

  bindFor(event) {
    let key = event.key.toLowerCase();
    // By position for digits, because shift turns them into symbols.
    if (/^Digit[0-9]$/.test(event.code)) {
      key = event.code.slice(5);
    }
    key = { enter: "return", " ": "space" }[key] ?? key;
    const action =
      CONFIG.binds[
        (event.ctrlKey ? "ctrl+" : "") +
          (event.altKey ? "alt+" : "") +
          (event.shiftKey ? "shift+" : "") +
          (event.metaKey ? "super+" : "") +
          key
      ];
    return action == "none" ? undefined : action;
  }

  swallow(event) {
    event.preventDefault();
    event.stopImmediatePropagation();
  }

  onKey(event) {
    const action = this.bindFor(event);
    if (action) {
      this.swallow(event);
      this.run(action);
    }
  }

  run(action) {
    const { wm, gBrowser } = this;
    const [verb, arg] = action.split("-");
    const direction = DIRECTIONS.indexOf(arg);
    switch (verb) {
      case "new": return this.open();
      case "close": return this.close(gBrowser.selectedTab);
      case "reopen": return this.document.getElementById("History:UndoCloseTab").doCommand();
      case "url": return this.focusUrl();
      case "customize": return this.customize.toggle();
      case "next": return this.select(core.cycle(wm, 1));
      case "previous": return this.select(core.cycle(wm, -1));
      case "focus": return this.select(core.neighbour(wm, direction));
      case "workspace": return this.view(Number(arg));
      case "bar":
        this.document.documentElement.toggleAttribute("tessera-nobar");
        return;
      case "send": core.send(wm, Number(arg)); break;
      case "swap": core.swap(wm, direction); break;
      case "resize": core.resize(wm, direction, CONFIG.layout.resize_step); break;
      case "fullscreen": core.toggle_fullscreen(wm); break;
      case "layout": core.toggle_layout(wm); break;
      case "split": core.toggle_split(wm); break;
      case "promote": core.promote(wm); break;
    }
    this.apply();
  }

  // --- Bar ---

  buildBar() {
    const { document } = this;
    const bar = document.createXULElement("hbox");
    bar.id = "tessera-bar";
    const button = (className, onClick) => {
      const label = document.createXULElement("label");
      label.className = className;
      label.addEventListener("click", onClick);
      bar.append(label);
      return label;
    };
    this.spaceLabels = Array.from({ length: 9 }, (_, i) =>
      button("tessera-space", () => this.view(i + 1)));
    this.nameSpaces();
    this.layoutLabel = button("tessera-layout", () => this.run("layout"));
    const customize = document.createXULElement("toolbarbutton");
    customize.id = "tessera-customize-button";
    customize.className = "toolbarbutton-1";
    customize.setAttribute("label", "Customize");
    customize.setAttribute("tooltiptext", "Customize");
    customize.addEventListener("command", () => this.run("customize"));
    bar.append(customize);
    document.getElementById("nav-bar-customization-target").before(bar);
    document.documentElement.toggleAttribute("tessera-nobar", !CONFIG.style.bar);
  }

  nameSpaces() {
    const symbols = CONFIG.style.workspaces.split(/\s+/).filter(Boolean);
    this.spaceLabels.forEach((label, i) => {
      label.setAttribute("value", symbols[i] ?? i + 1);
      label.setAttribute("tooltiptext", `Workspace ${i + 1}`);
    });
  }

  drawBar() {
    const { wm } = this;
    const current = core.current(wm);
    this.spaceLabels.forEach((label, i) => {
      label.toggleAttribute("current", i + 1 == current);
      label.toggleAttribute("occupied", core.len(wm, i + 1) > 0);
    });
    // dwm's symbols. Fullscreen hides the other tiles, so it counts them.
    let symbol = core.is_master(wm) ? "[]=" : "[\\]";
    if (core.is_fullscreen(wm)) {
      symbol = `[${core.position(wm)}/${core.len(wm, current)}]`;
    }
    this.layoutLabel.setAttribute("value", symbol);
  }
}

Services.obs.addObserver(window => {
  const sheet = ["data:text/css," + encodeURIComponent(STYLE), Ci.nsIDOMWindowUtils.USER_SHEET];
  const isBrowser = () => window.location.href == "chrome://browser/content/browser.xhtml";
  // Styled before the first paint, so the stock interface never shows.
  window.addEventListener("DOMContentLoaded", () => {
    if (isBrowser()) {
      brandWindow(window);
      applyStyle(window);
      window.windowUtils.loadSheetUsingURIString(...sheet);
    }
  }, { once: true });
  window.addEventListener("load", () => {
    // Pop-ups without a toolbar stay plain windows.
    if (isBrowser() && window.toolbar.visible) {
      try {
        window.tessera = new Shell(window);
      } catch (e) {
        // Most likely a Firefox update moved something. Bring back its own
        // interface, so there is still a browser to work with.
        window.windowUtils.removeSheetUsingURIString(...sheet);
        Cu.reportError(e);
        window.setTimeout(() => displayError("Tessera", `${e}\n${e.stack}`), 0);
      }
    }
  }, { once: true });
}, "domwindowopened");

Services.obs.addObserver(
  () => createStartMenuEntry().catch(Cu.reportError), "browser-delayed-startup-finished"
);
