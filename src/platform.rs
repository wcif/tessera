//! What differs between operating systems, apart from building the runtime
//! folder, which is in `engine.rs`.

pub use os::*;

use std::env;
use std::path::PathBuf;

/// An absolute folder from an environment variable.
fn folder(var: &str) -> Option<PathBuf> {
    env::var_os(var).map(PathBuf::from).filter(|p| p.is_absolute())
}

#[cfg(unix)]
mod os {
    use super::folder;
    use std::ffi::OsString;
    use std::os::unix::process::CommandExt;
    use std::path::{Path, PathBuf};
    use std::process::Command;

    /// File name of the window manager library.
    pub const LIBRARY: &str = "libtessera.so";
    /// Files that identify a Firefox install. The first one is the program.
    pub const ENGINE_FILES: [&str; 3] = ["firefox", "libxul.so", "omni.ja"];

    pub fn engine_places() -> Vec<PathBuf> {
        [
            "/usr/lib/firefox",
            "/usr/lib64/firefox",
            "/usr/lib/firefox-esr",
            "/usr/lib64/firefox-esr",
            "/opt/firefox",
            "/opt/firefox-bin",
            "/usr/local/lib/firefox",
            "/usr/lib/firefox-developer-edition",
            "/snap/firefox/current/usr/lib/firefox",
        ]
        .map(PathBuf::from)
        .into()
    }

    pub fn config_dir() -> Result<PathBuf, String> {
        base_dir("XDG_CONFIG_HOME", ".config")
    }

    pub fn data_dir() -> Result<PathBuf, String> {
        base_dir("XDG_DATA_HOME", ".local/share")
    }

    fn base_dir(var: &str, fallback: &str) -> Result<PathBuf, String> {
        folder(var)
            .or_else(|| folder("HOME").map(|home| home.join(fallback)))
            .map(|base| base.join("tessera"))
            .ok_or_else(|| "HOME is not set".into())
    }

    /// Replaces this process with the engine, so it only returns on failure.
    pub fn start(program: &Path, profile: &Path, args: &[OsString]) -> Result<(), String> {
        let error = Command::new(program)
            .args(["--name", "tessera", "--class", "tessera", "--profile"])
            .arg(profile)
            .args(args)
            // The name compositors match window rules against on Wayland.
            .env("MOZ_APP_REMOTINGNAME", "tessera")
            .env("MOZ_CRASHREPORTER_DISABLE", "1")
            .exec();
        Err(format!("could not start the engine: {error}"))
    }

    pub fn attach_console() {}

    pub fn report(message: &str) {
        eprintln!("tessera: {message}");
    }
}

#[cfg(windows)]
mod os {
    use super::folder;
    use std::ffi::{c_void, OsString};
    use std::path::{Path, PathBuf};
    use std::process::Command;

    pub const LIBRARY: &str = "tessera.dll";
    pub const ENGINE_FILES: [&str; 3] = ["firefox.exe", "xul.dll", "omni.ja"];

    #[link(name = "kernel32")]
    extern "system" {
        fn AttachConsole(process: u32) -> i32;
    }
    #[link(name = "user32")]
    extern "system" {
        fn MessageBoxW(owner: *mut c_void, text: *const u16, title: *const u16, kind: u32) -> i32;
    }

    pub fn engine_places() -> Vec<PathBuf> {
        ["ProgramW6432", "ProgramFiles", "LOCALAPPDATA", "ProgramFiles(x86)"]
            .iter()
            .filter_map(|var| folder(var))
            .flat_map(|base| {
                ["Mozilla Firefox", "Mozilla Firefox ESR", "Firefox Developer Edition"]
                    .map(|name| base.join(name))
            })
            .collect()
    }

    pub fn config_dir() -> Result<PathBuf, String> {
        Ok(folder("APPDATA").ok_or("APPDATA is not set")?.join("tessera"))
    }

    pub fn data_dir() -> Result<PathBuf, String> {
        Ok(folder("LOCALAPPDATA").ok_or("LOCALAPPDATA is not set")?.join("tessera"))
    }

    /// The folder of the user's own Start menu entries.
    pub fn start_menu() -> Option<PathBuf> {
        Some(folder("APPDATA")?.join(r"Microsoft\Windows\Start Menu\Programs"))
    }

    /// Starts the engine. The launcher ends right after, so nothing of it stays.
    pub fn start(program: &Path, profile: &Path, args: &[OsString]) -> Result<(), String> {
        Command::new(program)
            .arg("--profile")
            .arg(profile)
            .args(args)
            // Crashes of a modified engine are of no use to Mozilla, and the
            // reporter is another Firefox-branded process.
            .env("MOZ_CRASHREPORTER_DISABLE", "1")
            .spawn()
            .map(drop)
            .map_err(|e| format!("could not start the engine: {e}"))
    }

    /// Lets `tessera --help` print when run from a terminal. Tessera is built
    /// as a windowed program, because otherwise a console would flash up.
    pub fn attach_console() {
        const PARENT: u32 = u32::MAX;
        // SAFETY: takes no pointers; failing only means there is no console.
        unsafe { AttachConsole(PARENT) };
    }

    /// A message box, since there is usually no terminal to print to.
    pub fn report(message: &str) {
        eprintln!("tessera: {message}");
        // For automated tests, where nobody would close the box.
        if std::env::var_os("TESSERA_NO_DIALOGS").is_some() {
            return;
        }
        let wide = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<u16>>();
        const WARNING: u32 = 0x30;
        // SAFETY: both strings end in NUL and outlive the call.
        unsafe {
            MessageBoxW(
                std::ptr::null_mut(),
                wide(message).as_ptr(),
                wide("Tessera").as_ptr(),
                WARNING,
            )
        };
    }
}
