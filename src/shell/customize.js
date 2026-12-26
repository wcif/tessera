// The Customize panel. It changes CONFIG, redraws every window right away and
// writes the change into config.toml, so the file and the panel always agree.
//
// CONFIG, DEFAULTS and CONFIG_FILE are defined above by the launcher.

// The engine may read this file as Latin-1, so symbols are written as escapes.
const HEARTS = "\u2665 \u273f \u2605 \u2601 \u266a \u263e \u2740 \u2726 \u2661";

// Each theme starts from the defaults and lists what it does differently.
const THEMES = {
  Midnight: {},
  Kawaii: {
    dark: false, background: "#fff0f6", foreground: "#6d3b58", muted: "#9a5f7d",
    accent: "#e54d93", accent2: "#a78bfa", inactive_border: "#ffcfe2",
    border: 3, rounding: 18, gap_in: 10, gap_out: 12, smart_gaps: false,
    font: "Quicksand, Nunito, Comic Sans MS, Comic Neue, sans-serif",
    workspaces: HEARTS, wallpaper: "kawaii",
  },
  "Kawaii Night": {
    background: "#251a30", foreground: "#ffe3f1", muted: "#b795bd",
    accent: "#ff8cc6", accent2: "#a99bff", inactive_border: "#4b3860",
    border: 3, rounding: 18, gap_in: 10, gap_out: 12, smart_gaps: false,
    font: "Quicksand, Nunito, Comic Sans MS, Comic Neue, sans-serif",
    workspaces: HEARTS, wallpaper: "kawaii",
  },
  Paper: {
    dark: false, background: "#f6f5f1", foreground: "#2c2c2c", muted: "#6f6f6a",
    accent: "#2f6fde", inactive_border: "#d8d6cf", rounding: 8,
  },
  Nord: {
    background: "#2e3440", foreground: "#eceff4", muted: "#8b95a9",
    accent: "#88c0d0", accent2: "#b48ead", inactive_border: "#434c5e", rounding: 6,
  },
  Gruvbox: {
    background: "#282828", foreground: "#ebdbb2", muted: "#a89984",
    accent: "#fabd2f", accent2: "#fe8019", inactive_border: "#504945",
  },
};

// What the panel offers besides themes: [setting, name, kind, ...limits].
const CONTROLS = {
  Colors: [
    ["accent", "Highlight", "color"],
    ["accent2", "Highlight fades to", "color"],
    ["background", "Background", "color"],
    ["foreground", "Text", "color"],
    ["muted", "Quiet text", "color"],
    ["inactive_border", "Other borders", "color"],
    ["dark", "Ask websites for dark mode", "checkbox"],
  ],
  Shape: [
    ["rounding", "Round corners", "range", 0, 30],
    ["border", "Border", "range", 0, 8],
    ["gap_in", "Space between pages", "range", 0, 40],
    ["gap_out", "Space around pages", "range", 0, 40],
    ["smart_gaps", "No space around a single page", "checkbox"],
  ],
  Text: [
    ["font", "Font", "text"],
    ["font_size", "Size", "range", 9, 16],
    ["workspaces", "Workspace symbols", "text"],
  ],
};

const { IOUtils, PathUtils } = Cu.getGlobalForObject(Services);
const sectionOf = key => (key in CONFIG.layout ? "layout" : "style");
const themeValues = name =>
  Object.fromEntries(
    Object.keys(THEMES.Kawaii).map(k => [k, THEMES[name][k] ?? DEFAULTS[sectionOf(k)][k]])
  );

// --- Saving ---

// Sets values in the text of a config file and leaves the rest as it was,
// comments included.
function editConfig(text, values) {
  const end = text.includes("\r\n") ? "\r\n" : "\n";
  const lines = text.split(/\r?\n/);
  const header = line => line.match(/^\s*\[\s*(\w+)\s*\]/)?.[1];
  for (const [key, value] of Object.entries(values)) {
    const wanted = sectionOf(key);
    const setting = new RegExp(
      `^(\\s*"?${key}"?\\s*=\\s*)(?:"(?:[^"\\\\]|\\\\.)*"|'[^']*'|[^#]*?)(\\s*(?:#.*)?)$`
    );
    let section, found = false;
    lines.forEach((line, i) => {
      section = header(line) ?? section;
      if (section == wanted && setting.test(line)) {
        lines[i] = line.replace(setting, (_, before, after) =>
          before + JSON.stringify(value) + after);
        found = true;
      }
    });
    if (!found) {
      let at = lines.findIndex(line => header(line) == wanted);
      if (at < 0) {
        at = lines.push(`[${wanted}]`) - 1;
      }
      lines.splice(at + 1, 0, `${key} = ${JSON.stringify(value)}`);
    }
  }
  return lines.join(end);
}

let unsaved = {};
let saving = false;

// One write at a time; changes made meanwhile go into the next one.
async function saveConfig() {
  if (saving) {
    return;
  }
  saving = true;
  let problem = "";
  try {
    const file = Cc["@mozilla.org/file/local;1"].createInstance(Ci.nsIFile);
    file.initWithPath(CONFIG_FILE);
    if (file.exists()) {
      file.normalize(); // Follows links, so that they are not replaced by a file.
    }
    while (Object.keys(unsaved).length) {
      const values = unsaved;
      unsaved = {};
      const text = file.exists() ? await IOUtils.readUTF8(file.path) : "";
      await IOUtils.writeUTF8(file.path, editConfig(text, values), {
        tmpPath: file.path + ".tmp",
      });
    }
  } catch (e) {
    problem = `This look is not saved, because config.toml cannot be changed. (${e.message})`;
  } finally {
    saving = false;
  }
  for (const { tessera } of Services.wm.getEnumerator("navigator:browser")) {
    tessera?.customize.report(problem);
  }
}

function setConfig(values) {
  for (const [key, value] of Object.entries(values)) {
    CONFIG[sectionOf(key)][key] = value;
  }
  applyPrefs();
  for (const window of Services.wm.getEnumerator("navigator:browser")) {
    applyStyle(window);
    window.tessera?.restyle();
  }
  Object.assign(unsaved, values);
  saveConfig();
}

// --- Drawing ---

function applyPrefs() {
  const { dark, background } = CONFIG.style;
  defaultPref("layout.css.prefers-color-scheme.content-override", dark ? 0 : 1);
  defaultPref("ui.systemUsesDarkTheme", dark ? 1 : 0);
  for (const scheme of ["", ".dark"]) {
    defaultPref("browser.display.background_color" + scheme, background);
  }
}

const svg = (width, height, content) =>
  `url("data:image/svg+xml,${encodeURIComponent(
    `<svg xmlns="http://www.w3.org/2000/svg" width="${width}" height="${height}" ` +
      `viewBox="0 0 ${width} ${height}">${content}</svg>`)}")`;

// Hearts, stars and clouds, in the colours of the theme.
function kawaiiPattern({ accent, accent2, inactive_border }) {
  const heart = "M0 6C-9-1-5-8 0-3 5-8 9-1 0 6Z";
  const star = "M0-8 2-2 8 0 2 2 0 8-2 2-8 0-2-2Z";
  const cloud = "M-11 5a5 5 0 0 1 1-10 7 7 0 0 1 13-1 5.5 5.5 0 0 1 7 11Z";
  const at = (x, y, shape, fill, opacity) =>
    `<path transform="translate(${x} ${y})" d="${shape}" fill="${fill}" opacity="${opacity}"/>`;
  return svg(120, 120,
    at(20, 24, heart, accent, 0.45) + at(80, 84, heart, accent2, 0.45) +
    at(82, 22, star, accent2, 0.5) + at(22, 82, star, accent, 0.4) +
    at(50, 54, cloud, inactive_border, 0.9) + at(104, 112, cloud, inactive_border, 0.9));
}

// The bunny that lives on empty tiles.
function kawaiiBunny({ accent, accent2, background, foreground }) {
  return svg(200, 200, `
    <g fill="${background}" stroke="${foreground}" stroke-width="5" stroke-linecap="round"
       stroke-linejoin="round">
      <rect x="55" y="14" width="30" height="84" rx="15" transform="rotate(-8 70 90)"/>
      <rect x="115" y="14" width="30" height="84" rx="15" transform="rotate(8 130 90)"/>
      <rect x="30" y="72" width="140" height="112" rx="50"/>
      <path fill="none" d="M62 122q9-11 18 0M120 122q9-11 18 0M90 134q5 7 10 0 5 7 10 0"/>
    </g>
    <g fill="${accent}">
      <rect x="64" y="30" width="12" height="42" rx="6" opacity=".45" transform="rotate(-8 70 90)"/>
      <rect x="124" y="30" width="12" height="42" rx="6" opacity=".45" transform="rotate(8 130 90)"/>
      <ellipse cx="56" cy="140" rx="11" ry="7" opacity=".45"/>
      <ellipse cx="144" cy="140" rx="11" ry="7" opacity=".45"/>
      <path d="M130 78c-22-16-24 20 0 6 24 14 22-22 0-6Z"/>
    </g>
    <circle cx="130" cy="81" r="6" fill="${accent2}"/>`);
}

// Set on the element rather than written into the sheet, so that a value that
// makes no sense only affects itself.
function applyStyle(window) {
  const { style } = CONFIG;
  const root = window.document.documentElement;
  const colors = { ...style, accent2: style.accent2 || style.accent };
  const kawaii = style.wallpaper == "kawaii";
  let wallpaper = "none";
  if (kawaii) {
    wallpaper = kawaiiPattern(colors);
  } else if (style.wallpaper) {
    try {
      wallpaper = `url("${PathUtils.toFileURI(style.wallpaper)}")`;
    } catch (e) {
      Cu.reportError(e); // Not a full path.
    }
  }
  for (const [name, value] of Object.entries({
    background: style.background,
    foreground: style.foreground,
    muted: style.muted,
    accent: style.accent,
    accent2: colors.accent2,
    "inactive-border": style.inactive_border,
    border: style.border + "px",
    rounding: style.rounding + "px",
    font: style.font,
    "font-size": style.font_size + "px",
    wallpaper,
    "wallpaper-size": kawaii ? "120px" : "cover",
    "wallpaper-repeat": kawaii ? "repeat" : "no-repeat",
    mascot: kawaii ? kawaiiBunny(colors) : "none",
  })) {
    root.style.setProperty("--tessera-" + name, value);
  }
  root.toggleAttribute("tessera-round", style.rounding > 0);
}

// --- The panel ---

class Customize {
  constructor(window) {
    this.window = window;
    this.document = window.document;
    this.problem = "";
  }

  make(name, properties = {}, ...children) {
    const element = this.document.createElementNS("http://www.w3.org/1999/xhtml", name);
    Object.assign(element, properties);
    element.append(...children);
    return element;
  }

  toggle() {
    if (this.panel) {
      this.close();
    } else {
      this.open();
    }
  }

  close() {
    this.panel.remove();
    this.panel = null;
    this.window.gBrowser.selectedBrowser.focus();
  }

  open() {
    this.before = themeValues("Midnight");
    for (const key in this.before) {
      this.before[key] = CONFIG[sectionOf(key)][key];
    }
    const button = (textContent, onclick, className = "") =>
      this.make("button", { textContent, onclick, className });

    this.themes = Object.keys(THEMES).map(name => {
      const theme = themeValues(name);
      const card = button(name, () => setConfig(theme), "tessera-theme");
      card.style.background = theme.background;
      card.style.color = theme.foreground;
      card.style.borderColor = theme.accent;
      card.style.borderRadius = theme.rounding / 2 + "px";
      return [card, theme];
    });

    this.inputs = [];
    const groups = Object.entries(CONTROLS).map(([title, controls]) =>
      this.make("fieldset", {}, this.make("legend", { textContent: title }),
        ...controls.map(([key, label, type, min, max]) => {
          const input = this.make("input", { type, min, max });
          input.dataset.key = key;
          input.addEventListener("input", () =>
            setConfig({
              [key]: { checkbox: input.checked, range: input.valueAsNumber }[type] ?? input.value,
            }));
          this.inputs.push([key, input]);
          return this.make("label", {}, label, input);
        }))
    );

    this.message = this.make("p");
    this.message.setAttribute("role", "status");
    this.panel = this.make("section", { id: "tessera-customize" },
      this.make("header", {}, this.make("h1", { textContent: "Customize" }),
        button("Close", () => this.close())),
      this.message,
      this.make("fieldset", {}, this.make("legend", { textContent: "Theme" }),
        this.make("div", { className: "tessera-row" }, ...this.themes.map(([card]) => card))),
      this.make("fieldset", {}, this.make("legend", { textContent: "Wallpaper" }),
        this.make("div", { className: "tessera-row" },
          button("None", () => setConfig({ wallpaper: "" })),
          button("Kawaii", () => setConfig({ wallpaper: "kawaii" })),
          button("Picture\u2026", () => this.pickWallpaper()))),
      ...groups,
      this.make("footer", {},
        button("Undo changes", () => setConfig(this.before)),
        button("Show config file", () => this.revealConfig())),
      this.make("p", { textContent: "Keys and layouts are in the config file." })
    );
    this.panel.setAttribute("role", "dialog");
    this.panel.setAttribute("aria-label", "Customize");
    this.panel.addEventListener("keydown", e => {
      if (e.key == "Escape") {
        this.close();
      }
    });
    this.document.body.append(this.panel);
    this.refresh();
    this.themes[0][0].focus();
  }

  // Shows the current values, whichever window or button they came from.
  refresh() {
    if (!this.panel) {
      return;
    }
    const current = key => CONFIG[sectionOf(key)][key];
    for (const [key, input] of this.inputs) {
      const value = key == "accent2" ? current(key) || current("accent") : current(key);
      if (input.type == "checkbox") {
        input.checked = value;
      } else if (input.value != value) {
        input.value = value;
      }
    }
    for (const [card, theme] of this.themes) {
      card.setAttribute("aria-pressed", Object.keys(theme).every(k => theme[k] == current(k)));
    }
    this.message.textContent = this.problem;
  }

  report(problem) {
    this.problem = problem;
    this.refresh();
  }

  pickWallpaper() {
    const picker = Cc["@mozilla.org/filepicker;1"].createInstance(Ci.nsIFilePicker);
    picker.init(this.window.browsingContext, "Choose a wallpaper", Ci.nsIFilePicker.modeOpen);
    picker.appendFilters(Ci.nsIFilePicker.filterImages);
    picker.open(result => {
      if (result == Ci.nsIFilePicker.returnOK) {
        setConfig({ wallpaper: picker.file.path });
      }
    });
  }

  revealConfig() {
    const file = Cc["@mozilla.org/file/local;1"].createInstance(Ci.nsIFile);
    file.initWithPath(CONFIG_FILE);
    try {
      file.reveal();
    } catch (e) {
      this.report(`It is at ${CONFIG_FILE}`);
    }
  }
}

