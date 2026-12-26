<div align="center">

<img src="assets/icon.svg" width="96" alt="">

# Tessera

**A tiling web browser for Windows and Linux.**<br>
Your tabs share the screen like windows in Hyprland or dwm, and you drive it from the keyboard.

[Install on Windows](#windows) · [Linux](#linux) · [NixOS](#nixos) · [Keys](#keys) · [Configure](#configure)

![Four websites tiled in the dwindle layout](docs/dwindle.jpg)

</div>

## Why Tessera

- **Tabs are tiles.** New pages split the screen instead of hiding behind each other.
  There are two layouts, dwindle (like Hyprland) and master (like dwm), and nine
  workspaces.
- **Real Firefox extensions.** Pages run on Firefox's own engine, so add-ons from
  addons.mozilla.org install as usual.
- **uBlock Origin included.** It is installed on first launch.
- **Light.** The launcher and window manager are written in Rust without any
  dependencies, and tiles you are not using are unloaded. See [Memory](#memory) for
  measurements, including where Tessera is not the lightest.
- **One thin bar.** Workspaces, address, extensions, and nothing else.
- **Yours to change.** Press `Alt+C` for themes, colours, fonts, wallpapers and shapes,
  and see each change as you make it. There is a kawaii theme, bunny included.
- **Separate from Firefox.** It has its own profile, so your Firefox tabs and logins
  are left alone.

| Master layout | Address bar |
| --- | --- |
| ![One large tile with three stacked beside it](docs/master.jpg) | ![Typing in the address bar](docs/address.jpg) |

| Kawaii theme | Customize panel |
| --- | --- |
| ![Pink rounded tiles, hearts for workspaces and a bunny on the empty tile](docs/kawaii.jpg) | ![The panel with themes, wallpaper, colours and sliders](docs/customize.jpg) |

## Install

### Windows

For 64-bit Windows on Intel or AMD.

1. Install [Firefox](https://www.firefox.com) if you do not have it. Tessera uses its
   engine.
2. Download **[tessera.exe](https://github.com/wcif/tessera/releases/latest/download/tessera.exe)**
   and put it in a folder where it can stay.
3. Open it. The file is not signed, so Windows may warn about an unknown publisher:
   choose *More info*, then *Run anyway*.

Tessera is now in the Start menu too. To pin it to the taskbar, right-click its button
there while it is open. To update, close Tessera and replace `tessera.exe`.

To build it yourself, install [Rust](https://rustup.rs) and run
`cargo install --git https://github.com/wcif/tessera tessera`.

### Linux

1. Install Firefox and a C compiler from your distribution, for example:

   ```sh
   sudo pacman -S firefox gcc        # Arch
   sudo dnf install firefox gcc      # Fedora
   sudo apt install firefox-esr gcc  # Debian
   ```

   Ubuntu's own Firefox is a snap, which Tessera has not been tested with. Mozilla's
   [.deb package](https://support.mozilla.org/kb/install-firefox-linux) is the safer choice.
2. Install [Rust](https://rustup.rs), then Tessera:

   ```sh
   cargo install --git https://github.com/wcif/tessera tessera
   ```

3. Run `tessera`. If the command is not found, add `~/.cargo/bin` to your `PATH`.

To have it in your app launcher as well:

```sh
data=~/.local/share raw=https://raw.githubusercontent.com/wcif/tessera/main
curl --create-dirs -o $data/applications/tessera.desktop $raw/tessera.desktop
curl --create-dirs -o $data/icons/hicolor/scalable/apps/tessera.svg $raw/assets/icon.svg
```

To update, run the `cargo install` command again.

### NixOS

Try it without installing:

```sh
nix run github:wcif/tessera
```

If flakes are not enabled on your system, add
`--extra-experimental-features "nix-command flakes"` after `nix`.

To install it, add Tessera to your system's `flake.nix`:

```nix
{
  inputs.nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";
  inputs.tessera.url = "github:wcif/tessera";
  inputs.tessera.inputs.nixpkgs.follows = "nixpkgs";

  outputs = { nixpkgs, tessera, ... }: {
    nixosConfigurations.my-computer = nixpkgs.lib.nixosSystem {
      system = "x86_64-linux";
      modules = [
        ./configuration.nix
        tessera.nixosModules.default
        { programs.tessera.enable = true; }
      ];
    };
  };
}
```

Firefox comes with it and updates with your system. The flake also has a package
(`packages.<system>.default`) for Home Manager or `nix profile`, and an overlay
(`overlays.default`).

### Uninstall

Delete the program (`tessera.exe` and its Start menu entry, or
`cargo uninstall tessera`), then its folders. This also deletes your Tessera tabs,
logins and settings.

| | Settings | Everything else |
| --- | --- | --- |
| Windows | `%APPDATA%\tessera` | `%LOCALAPPDATA%\tessera` |
| Linux | `~/.config/tessera` | `~/.local/share/tessera` |

## Keys

The modifier is Alt, because Windows and Hyprland keep Super for themselves.

| Key | Action |
| --- | --- |
| `Alt+Enter` / `Alt+Q` | New tile / close tile |
| `Alt+U` | Reopen the last closed tile |
| `Alt+D` or `Ctrl+L` | Address bar |
| `Alt+H/J/K/L` | Focus left, down, up, right |
| `Alt+Shift+H/J/K/L` | Swap with the tile in that direction |
| `Alt+Ctrl+H/J/K/L` | Resize (or drag the gap between tiles) |
| `Alt+N` / `Alt+P` | Next / previous tile |
| `Alt+1`…`9` | Go to workspace |
| `Alt+Shift+1`…`9` | Move the tile to a workspace |
| `Alt+T` | Switch between dwindle and master layout |
| `Alt+F` | Fill the workspace with the focused tile |
| `Alt+M` / `Alt+V` | Promote to master / flip the split direction |
| `Alt+B` | Hide or show the bar |
| `Alt+C` | Customize how Tessera looks |

All other Firefox shortcuts work as usual. On Windows, drag the empty parts of the
bar to move the window.

## Configure

Press `Alt+C` or click the brush in the bar. Changes show right away and are saved.

- **Themes:** Midnight, Kawaii, Kawaii Night, Paper, Nord and Gruvbox. Pick one, then
  change whatever you like about it.
- **Colours, corners, borders and spacing**, with an optional fade on the border.
- **Wallpaper:** any picture, or the kawaii pattern. It shows around tiles and on empty
  ones.
- **Font and workspace symbols:** any installed font, and any characters you like in
  place of the numbers 1 to 9.

*Undo changes* goes back to how things were when you opened the panel.

The panel saves to `config.toml`, which also has the settings it does not show: keys,
layouts and any `about:config` preference, each explained. The file is in
`%APPDATA%\tessera` on Windows and `~/.config/tessera` on Linux. Put your own CSS
in `style.css` next to it. Restart to apply changes made in these files. To share a
look, send someone the `[style]` and `[layout]` parts of your `config.toml`. Mistakes are reported and
skipped.

Tiles on workspaces you have not looked at for five minutes are unloaded, and
reload when you return (`unload_after`).

## How it works

Firefox extensions need Firefox's engine, Gecko; nothing written in Rust can run
them. So Tessera is a Rust program around a stock Gecko:

- **`src/`**, the launcher (Rust, no dependencies). It reads the config, builds a
  folder of links to the installed Firefox plus Tessera's own files, starts the
  engine from it and is gone, so it uses no memory while you browse. (On Windows
  the files are copied if they cannot be linked, which takes about 300 MB.)
- **`core/`**, the window manager (Rust, no dependencies): workspaces, layouts,
  focus and resizing, loaded into the browser as a native library.
- **`nix/`** and `flake.nix`, the package and module for NixOS.
- **`src/shell/`**, the glue (JavaScript and CSS, because that is what Gecko's
  interface is made of). It maps tabs to tiles and draws the bar.

Security features stay as Firefox ships them, and security updates arrive with
updates of your installed Firefox. The glue relies on Firefox internals, so a new
Firefox release can break it. If that happens you get an error message and the
normal Firefox interface.

## Memory

Six pages on six different sites, uBlock Origin active, second launch, settled
for a minute; Linux; proportional memory (PSS) summed over all processes, on a machine
without a GPU:

| Browser | Memory |
| --- | --- |
| Firefox 162 | 860 MB |
| Tessera, all six loaded and visible | 783 MB |
| Helium 0.23.4.1, one tab visible | 600 MB |
| Tessera, two visible, four unloaded | 516 MB |

With the same number of pages loaded, Tessera is lighter than Firefox but heavier
than Helium: that is the cost of the engine Firefox extensions need. It gets below
Helium by unloading the workspaces you are not using. This is one synthetic
benchmark, so expect different numbers on real sites.

## Limits

- Windows (64-bit Intel/AMD) and Linux (Wayland or X11). There is no macOS version.
- Tested with Firefox 162, and with Firefox 153 ESR on Linux. Other versions may work.
- It cannot be chosen as the default browser in Windows settings yet.
- Settings says the browser is "managed by your organization". That is the
  mechanism that installs uBlock Origin and turns off self-updating.
- The exact shape of a workspace is not saved, only which tiles were on it.

## Test

```sh
cargo test --workspace

# The real browser; needs xvfb and xdotool
cargo build --release
dbus-run-session -- xvfb-run -s "-screen 0 1400x900x24" python3 -m unittest discover tests
```

The same tests run on Windows in GitHub Actions, or with
`python -m unittest discover tests`. `TESSERA_ENGINE` points them at a specific Firefox
folder, `TESSERA_BIN` at another build of Tessera, and `TESSERA_UBLOCK=default` turns
on the ad-blocking test, which downloads uBlock Origin.

## License

Tessera is under the [MIT license](LICENSE). Firefox and uBlock Origin are separate
programs with their own licenses.

Tessera is not made or endorsed by Mozilla. Firefox is a trademark of the Mozilla
Foundation.
