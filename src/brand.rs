//! Makes the engine appear as a program of its own: `tessera.exe` with
//! Tessera's name and icon in the taskbar and Task Manager.

use std::path::Path;
use std::{fs, io};

/// The branded copy of the engine's program.
pub const PROGRAM: &str = if cfg!(windows) { "tessera.exe" } else { "tessera" };

/// Folder in the runtime with the files that replace Firefox's name and logo.
pub const FOLDER: &str = "brand";

/// The contents of that folder.
pub const FILES: [(&str, &[u8]); 7] = [
    ("chrome.manifest", include_bytes!("brand/chrome.manifest")),
    ("branding/brand.ftl", include_bytes!("brand/branding/brand.ftl")),
    ("brand.properties", include_bytes!("brand/brand.properties")),
    ("about.css", include_bytes!("brand/about.css")),
    ("icon.svg", include_bytes!("../assets/icon.svg")),
    ("icon.png", include_bytes!("../assets/icon.png")),
    ("wordmark.svg", include_bytes!("../assets/wordmark.svg")),
];

/// Writes the engine's program under Tessera's name.
#[cfg(unix)]
pub fn write_program(from: &Path, to: &Path) -> io::Result<()> {
    // The program looks for a second one with "-bin" after its own name.
    let second = |path: &Path| path.with_file_name(format!("{}-bin", name(path)));
    for (from, to) in [(second(from), second(to)), (from.into(), to.into())] {
        if from.exists() && fs::read(&to).ok() != Some(fs::read(&from)?) {
            let temp = crate::engine::temp_name(&to);
            fs::copy(&from, &temp)?;
            fs::rename(temp, to)?;
        }
    }
    Ok(())
}

#[cfg(unix)]
fn name(path: &Path) -> std::borrow::Cow<'_, str> {
    path.file_name().unwrap_or_default().to_string_lossy()
}

/// Writes the engine's program under Tessera's name, with the icon and version
/// information of the running launcher in place of Firefox's.
#[cfg(windows)]
pub fn write_program(from: &Path, to: &Path) -> io::Result<()> {
    if to.exists() {
        return Ok(());
    }
    let program = without_signature(fs::read(from)?);
    let temp = crate::engine::temp_name(to);
    // Virus scanners like to open new programs just as they are being edited.
    let mut attempts = 0..5;
    loop {
        let result = fs::write(&temp, &program).and_then(|_| resources::replace(&temp));
        match result {
            Ok(()) => return fs::rename(temp, to),
            Err(error) if attempts.next().is_none() => {
                let _ = fs::remove_file(&temp);
                return Err(error);
            }
            Err(_) => std::thread::sleep(std::time::Duration::from_millis(100)),
        }
    }
}

/// Removes the Start menu entries named Firefox that Tessera 0.1.0 let the
/// engine create. `programs` is the user's own Start menu folder.
#[cfg(any(windows, test))]
pub fn remove_stray_entries(programs: &Path) {
    // Every entry of ours leads into the runtime folder; Firefox's own do not.
    let ours: Vec<u8> = r"\tessera\engine-".encode_utf16().flat_map(u16::to_le_bytes).collect();
    for name in ["Firefox.lnk", "Firefox Private Browsing.lnk"] {
        let entry = programs.join(name);
        let stray = |content: Vec<u8>| content.windows(ours.len()).any(|part| part == ours);
        if fs::read(&entry).is_ok_and(stray) {
            let _ = fs::remove_file(entry);
        }
    }
}

/// Removes Mozilla's signature, which no longer applies once the file changes.
#[cfg(windows)]
fn without_signature(mut program: Vec<u8>) -> Vec<u8> {
    let number = |at: usize| -> Option<usize> {
        Some(u32::from_le_bytes(program.get(at..at + 4)?.try_into().ok()?) as usize)
    };
    // The fifth data directory of a 64-bit program: its file offset and size.
    let Some(entry) = number(0x3C).map(|header| header + 24 + 112 + 4 * 8) else { return program };
    if let (Some(start), Some(size)) = (number(entry), number(entry + 4)) {
        if size > 0 && start + size == program.len() {
            program[entry..entry + 8].fill(0);
            program.truncate(start);
        }
    }
    program
}

#[cfg(windows)]
mod resources {
    use std::ffi::c_void;
    use std::io::{Error, Result};
    use std::os::windows::ffi::OsStrExt;
    use std::path::Path;
    use std::ptr::{null, null_mut};

    type Handle = *mut c_void;
    /// Resource types and names are either strings or, as all of those that
    /// matter here, small numbers in place of the pointer.
    type Id = *const u16;

    const ICON: Id = 3 as Id;
    const ICON_GROUP: Id = 14 as Id;
    const VERSION: Id = 16 as Id;
    const ENGLISH: u16 = 0x409;

    #[link(name = "kernel32")]
    extern "system" {
        fn LoadLibraryExW(path: *const u16, reserved: Handle, flags: u32) -> Handle;
        fn FreeLibrary(module: Handle) -> i32;
        fn EnumResourceNamesW(
            module: Handle,
            kind: Id,
            visit: extern "system" fn(Handle, Id, Id, *mut c_void) -> i32,
            found: *mut c_void,
        ) -> i32;
        fn EnumResourceLanguagesW(
            module: Handle,
            kind: Id,
            name: Id,
            visit: extern "system" fn(Handle, Id, Id, u16, *mut c_void) -> i32,
            found: *mut c_void,
        ) -> i32;
        fn FindResourceW(module: Handle, name: Id, kind: Id) -> Handle;
        fn SizeofResource(module: Handle, resource: Handle) -> u32;
        fn LoadResource(module: Handle, resource: Handle) -> Handle;
        fn LockResource(data: Handle) -> *const u8;
        fn BeginUpdateResourceW(path: *const u16, delete_existing: i32) -> Handle;
        fn UpdateResourceW(
            update: Handle,
            kind: Id,
            name: Id,
            language: u16,
            data: *const u8,
            size: u32,
        ) -> i32;
        fn EndUpdateResourceW(update: Handle, discard: i32) -> i32;
    }

    struct Found {
        kind: Id,
        name: Id,
        language: u16,
    }

    extern "system" fn visit_name(module: Handle, kind: Id, name: Id, found: *mut c_void) -> i32 {
        if name as usize <= 0xFFFF {
            // SAFETY: called back with the arguments it was given.
            unsafe { EnumResourceLanguagesW(module, kind, name, visit_language, found) };
        }
        1
    }

    extern "system" fn visit_language(
        _: Handle,
        kind: Id,
        name: Id,
        language: u16,
        found: *mut c_void,
    ) -> i32 {
        // SAFETY: `list` passes its vector, which nothing else uses meanwhile.
        unsafe { (*found.cast::<Vec<Found>>()).push(Found { kind, name, language }) };
        1
    }

    fn list(module: Handle, kinds: &[Id]) -> Vec<Found> {
        let mut found = Vec::new();
        for kind in kinds {
            // SAFETY: the visitors match the declared types and only run now.
            unsafe { EnumResourceNamesW(module, *kind, visit_name, (&raw mut found).cast()) };
        }
        found
    }

    /// The bytes of one of the launcher's own resources.
    fn own(kind: Id, name: Id) -> Result<&'static [u8]> {
        // SAFETY: a null module is this program, whose resources stay loaded.
        unsafe {
            let resource = FindResourceW(null_mut(), name, kind);
            if resource.is_null() {
                return Err(Error::last_os_error());
            }
            let data = LockResource(LoadResource(null_mut(), resource));
            Ok(std::slice::from_raw_parts(data, SizeofResource(null_mut(), resource) as usize))
        }
    }

    /// Replaces the icons and version information of the program at `path`.
    pub fn replace(path: &Path) -> Result<()> {
        let path: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
        let group = own(ICON_GROUP, 1 as Id)?;
        let version = own(VERSION, 1 as Id)?;
        let icons = list(null_mut(), &[ICON]);

        const AS_DATA: u32 = 0x2 | 0x20;
        // SAFETY: `path` ends in NUL, handles are checked and used until they
        // are closed, and all data outlives the update that copies it.
        unsafe {
            let module = LoadLibraryExW(path.as_ptr(), null_mut(), AS_DATA);
            if module.is_null() {
                return Err(Error::last_os_error());
            }
            let old = list(module, &[ICON, ICON_GROUP, VERSION]);
            FreeLibrary(module);

            let update = BeginUpdateResourceW(path.as_ptr(), 0);
            if update.is_null() {
                return Err(Error::last_os_error());
            }
            let set = |kind, name, language, data: &[u8]| {
                UpdateResourceW(update, kind, name, language, data.as_ptr(), data.len() as u32) != 0
            };
            let mut ok = true;
            for Found { kind, name, language } in &old {
                ok &= UpdateResourceW(update, *kind, *name, *language, null(), 0) != 0;
            }
            // Every icon the engine might ask for becomes Tessera's.
            for Found { name, .. } in old.iter().filter(|f| f.kind == ICON_GROUP) {
                ok &= set(ICON_GROUP, *name, ENGLISH, group);
            }
            for Found { name, .. } in &icons {
                ok &= set(ICON, *name, ENGLISH, own(ICON, *name)?);
            }
            ok &= set(VERSION, 1 as Id, ENGLISH, version);
            if EndUpdateResourceW(update, !ok as i32) == 0 || !ok {
                return Err(Error::last_os_error());
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_our_own_stray_entries_are_removed() {
        let dir = std::env::temp_dir().join(format!("tessera-menu-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let link = |target: &str| -> Vec<u8> {
            [vec![7; 5], target.encode_utf16().flat_map(u16::to_le_bytes).collect()].concat()
        };
        let (ours, theirs) = (dir.join("Firefox Private Browsing.lnk"), dir.join("Firefox.lnk"));
        fs::write(&ours, link(r"C:\Users\me\AppData\Local\tessera\engine-0123\a.exe")).unwrap();
        fs::write(&theirs, link(r"C:\Program Files\Mozilla Firefox\firefox.exe")).unwrap();
        remove_stray_entries(&dir);
        assert!(!ours.exists() && theirs.exists());
        fs::remove_dir_all(dir).unwrap();
    }
}
