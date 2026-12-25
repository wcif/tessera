// Defaults only, so about:config and [prefs] can still override everything.
// Nothing here weakens security: site isolation, sandboxing and Safe Browsing
// stay as Firefox ships them.
for (const [name, value] of Object.entries({
  // Fewer and later processes. Every site still gets its own; these only stop
  // spares being kept warm and one site being spread over several.
  "dom.ipc.processPrelaunch.enabled": false,
  "dom.ipc.processCount": 4,
  "dom.ipc.processCount.webIsolated": 1,
  // Keep one page back in memory per tile instead of up to eight.
  "browser.sessionhistory.max_total_viewers": 1,
  "browser.tabs.unloadOnLowMemory": true,
  "browser.sessionstore.interval": 60000,
  // Built-in features Tessera has no place for.
  "browser.ml.enable": false,
  "browser.ml.chat.enabled": false,
  "browser.newtabpage.enabled": false,
  "browser.startup.homepage": "about:blank",
  "browser.newtab.preload": false,
  "browser.pagethumbnails.capturing_disabled": true,
  "browser.newtabpage.activity-stream.feeds.system.topstories": false,
  "browser.newtabpage.activity-stream.feeds.system.topsites": false,
  "browser.newtabpage.activity-stream.feeds.topsites": false,
  "browser.newtabpage.activity-stream.showSponsored": false,
  "browser.newtabpage.activity-stream.showSponsoredTopSites": false,
  "browser.urlbar.suggest.quicksuggest.sponsored": false,
  "browser.urlbar.suggest.quicksuggest.nonsponsored": false,
  "browser.tabs.firefox-view": false,
  "browser.tabs.splitView.enabled": false,
  "browser.tabs.groups.enabled": false,
  "browser.toolbars.bookmarks.visibility": "never",
  "browser.discovery.enabled": false,
  "browser.aboutwelcome.enabled": false,
  "browser.uitour.enabled": false,
  "browser.translations.automaticallyPopup": false,
  "app.shield.optoutstudies.enabled": false,
  "app.normandy.enabled": false,
  "datareporting.healthreport.uploadEnabled": false,
  "datareporting.policy.dataSubmissionEnabled": false,
  // Window behaviour.
  // Windows has no tiling window manager to do without a title bar for, so
  // there the bar carries the window buttons and doubles as one.
  "browser.tabs.inTitlebar": Services.appinfo.OS == "WINNT" ? 1 : 0,
  // These would show Firefox's tasks, and private windows as another program.
  // The last two also add Start menu entries named Firefox, as does one of the
  // promotional messages turned off below.
  "browser.taskbar.lists.enabled": false,
  "browser.privateWindowSeparation.enabled": false,
  "browser.shell.customIcon.enabled": false,
  // A placeholder for the stock interface, drawn on Windows before startup.
  "browser.startup.preXulSkeletonUI": false,
  "browser.tabs.warnOnClose": false,
  "browser.warnOnQuitShortcut": false,
  "sidebar.revamp": false,
  "sidebar.verticalTabs": false,
  "toolkit.cosmeticAnimations.enabled": false,
  // Alt belongs to the window manager.
  "ui.key.menuAccessKeyFocuses": false,
})) {
  defaultPref(name, value);
}

// Firefox's promotional messages. Some act on their own: they pin the browser
// to the taskbar, or open the system's settings to make it the default.
for (const id of ["message-groups", "onboarding", "cfr", "messaging-experiments"]) {
  defaultPref(
    "browser.newtabpage.activity-stream.asrouter.providers." + id,
    JSON.stringify({ id, enabled: false })
  );
}
