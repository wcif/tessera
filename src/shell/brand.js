// Replaces Firefox's name and logo with Tessera's. LAUNCHER is defined above.
//
// The program itself is branded by brand.rs; this covers the interface, the
// taskbar and the Start menu.

const APP_ID = "Tessera";

{
  const folder = Services.dirsvc.get("GreD", Ci.nsIFile);
  folder.append("brand");
  const manifest = folder.clone();
  manifest.append("chrome.manifest");
  Components.manager.QueryInterface(Ci.nsIComponentRegistrar).autoRegister(manifest);

  // The most recently registered source is asked first.
  const locales = [...new Set([...Services.locale.packagedLocales, "en-US"])];
  const { L10nRegistry, L10nFileSource } = Cu.getGlobalForObject(Services);
  L10nRegistry.getInstance().registerSources([
    new L10nFileSource("tessera", "app", locales, "chrome://tessera/content/"),
  ]);
}

// Windows groups taskbar buttons by this id. It also finds the Start menu entry
// with the same id, and pins that when a running window is pinned.
function brandWindow(window) {
  if (Services.appinfo.OS == "WINNT") {
    Cc["@mozilla.org/windows-taskbar;1"]
      .getService(Ci.nsIWinTaskbar)
      .setGroupIdForWindow(window, APP_ID);
  }
}

// Created once, and again when tessera.exe has moved. So it stays away if the
// user deletes it.
async function createStartMenuEntry() {
  const PREF = "tessera.start_menu_entry";
  if (Services.appinfo.OS != "WINNT" || Services.prefs.getStringPref(PREF, "") == LAUNCHER) {
    return;
  }
  const launcher = Cc["@mozilla.org/file/local;1"].createInstance(Ci.nsIFile);
  launcher.initWithPath(LAUNCHER);
  await Cc["@mozilla.org/browser/shell-service;1"]
    .getService(Ci.nsIWindowsShellService)
    .createShortcut(
      launcher, [], "Tiling web browser", launcher, 0, APP_ID, "Programs", "Tessera.lnk"
    );
  Services.prefs.setStringPref(PREF, LAUNCHER);
}
