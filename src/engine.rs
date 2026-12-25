//! Finds an installed Firefox and builds a private runtime around it.
//!
//! The runtime is a folder of links to the real install plus Tessera's own
//! startup script, policies and window manager library. That customises the
//! engine without administrator rights and without touching the user's Firefox.

use crate::brand;
use crate::platform::{self, ENGINE_FILES, LIBRARY};
use std::io;
use std::path::{Path, PathBuf};
use std::{env, fs};

/// Folders Tessera provides itself.
const REPLACED: [&str; 2] = ["defaults", "distribution"];
const SCRIPT: &str = "tessera.cfg";

fn is_engine(dir: &Path) -> bool {
    ENGINE_FILES.iter().all(|f| dir.join(f).is_file())
}

/// Finds the engine: the configured folder if there is one, otherwise the
/// usual install locations, otherwise wherever `firefox` on PATH leads.
pub fn find(configured: &str) -> Result<PathBuf, String> {
    let program = ENGINE_FILES[0];
    if !configured.is_empty() {
        let dir = PathBuf::from(configured);
        return if is_engine(&dir) {
            std::path::absolute(&dir).map_err(|e| format!("{configured}: {e}"))
        } else {
            Err(format!("{configured} is not a Firefox folder (there is no {program} in it)"))
        };
    }
    let on_path = env::var_os("PATH").into_iter().flat_map(|path| {
        env::split_paths(&path)
            .filter_map(|dir| fs::canonicalize(dir.join(program)).ok())
            .filter_map(|bin| bin.parent().map(Path::to_path_buf))
            .collect::<Vec<_>>()
    });
    platform::engine_places().into_iter().chain(on_path).find(|dir| is_engine(dir)).ok_or_else(
        || {
            "Firefox was not found. Tessera uses its engine, so install Firefox first \
             (firefox.com or your package manager). If it is installed somewhere unusual, \
             set engine = '...' in the config file to its folder."
                .into()
        },
    )
}

/// What Tessera adds to the engine.
pub struct Files<'a> {
    pub script: &'a str,
    pub policies: &'a str,
    pub library: &'a [u8],
}

/// Brings the runtime under `data` in line with `engine` and returns the program
/// to start. Safe to call while Tessera is already running from it.
pub fn assemble(engine: &Path, data: &Path, files: &Files) -> io::Result<PathBuf> {
    fs::create_dir_all(data)?;
    let runtime = links::prepare(engine, data, files.library)?;
    fs::create_dir_all(runtime.join("defaults/pref"))?;
    fs::create_dir_all(runtime.join("distribution"))?;

    // Firefox refuses to start without its update channel.
    links::link(
        &engine.join("defaults/pref/channel-prefs.js"),
        &runtime.join("defaults/pref/channel-prefs.js"),
    )?;
    let loader = format!(
        "pref(\"general.config.filename\", \"{SCRIPT}\");\n\
         pref(\"general.config.obscure_value\", 0);\n\
         pref(\"general.config.sandbox_enabled\", false);\n"
    );
    write_if_changed(&runtime.join("defaults/pref/tessera.js"), loader.as_bytes())?;
    write_if_changed(&runtime.join(SCRIPT), files.script.as_bytes())?;
    write_if_changed(&runtime.join(LIBRARY), files.library)?;
    write_if_changed(&runtime.join("distribution/policies.json"), files.policies.as_bytes())?;
    fs::create_dir_all(runtime.join(brand::FOLDER).join("branding"))?;
    for (name, content) in brand::FILES {
        write_if_changed(&runtime.join(brand::FOLDER).join(name), content)?;
    }

    // The original stays next to it: DRM modules check that it is unmodified.
    let original = runtime.join(ENGINE_FILES[0]);
    let program = runtime.join(brand::PROGRAM);
    Ok(match brand::write_program(&original, &program) {
        Ok(()) => program,
        Err(e) => {
            eprintln!("tessera: could not write {}: {e}", program.display());
            original
        }
    })
}

/// Replaces a file in one step, so a running engine keeps its old copy.
fn write_if_changed(path: &Path, content: &[u8]) -> io::Result<()> {
    if fs::read(path).is_ok_and(|old| old == content) {
        return Ok(());
    }
    let temp = temp_name(path);
    fs::write(&temp, content)?;
    fs::rename(temp, path)
}

pub fn temp_name(path: &Path) -> PathBuf {
    path.with_extension(format!("tmp{}", std::process::id()))
}

#[cfg(unix)]
mod links {
    use super::*;
    use std::os::unix::fs::symlink;

    /// Executables locate the engine relative to their own real path, so these
    /// have to be copies. They are small.
    const COPIED: [&str; 3] = ["firefox", "firefox-bin", "plugin-container"];

    /// Mirrors the engine's folder with symlinks, touching only what changed.
    pub fn prepare(engine: &Path, data: &Path, _library: &[u8]) -> io::Result<PathBuf> {
        let runtime = data.join("engine");
        fs::create_dir_all(&runtime)?;
        let mut wanted = ["tessera-bin", SCRIPT, LIBRARY, brand::PROGRAM].map(String::from).to_vec();
        for entry in fs::read_dir(engine)? {
            let name = entry?.file_name();
            let Some(name) = name.to_str().filter(|n| !REPLACED.contains(n)) else { continue };
            let (from, to) = (engine.join(name), runtime.join(name));
            if COPIED.contains(&name) {
                write_if_changed(&to, &fs::read(&from)?)?;
                fs::set_permissions(&to, fs::metadata(&from)?.permissions())?;
            } else {
                link(&from, &to)?;
            }
            wanted.push(name.to_string());
        }
        for entry in fs::read_dir(&runtime)? {
            let entry = entry?;
            let stale = entry.file_name().to_str().map_or(true, |n| {
                !wanted.iter().any(|w| w == n) && !REPLACED.contains(&n)
            });
            // Leftovers from another engine version. Folders are never ours to delete.
            if stale && !entry.file_type()?.is_dir() {
                fs::remove_file(entry.path())?;
            }
        }
        Ok(runtime)
    }

    pub fn link(from: &Path, to: &Path) -> io::Result<()> {
        if fs::read_link(to).is_ok_and(|current| current == from) {
            return Ok(());
        }
        let temp = temp_name(to);
        let _ = fs::remove_file(&temp);
        symlink(from, &temp)?;
        fs::rename(temp, to)
    }
}

/// Windows needs administrator rights for symlinks, so files are hard-linked,
/// or copied where that is not possible (another drive, or no permission).
///
/// It also locks programs and libraries while they run. So every combination
/// of engine and Tessera version gets a folder of its own, in which those never
/// change, and an update works even while the old version is still open.
#[cfg(windows)]
mod links {
    use super::*;
    use std::hash::{Hash, Hasher};

    const PREFIX: &str = "engine-";

    pub fn prepare(engine: &Path, data: &Path, library: &[u8]) -> io::Result<PathBuf> {
        let mut hash = std::hash::DefaultHasher::new();
        for name in ENGINE_FILES {
            let info = fs::metadata(engine.join(name))?;
            (info.len(), info.modified()?).hash(&mut hash);
        }
        library.hash(&mut hash);
        brand::FILES.hash(&mut hash);
        let name = format!("{PREFIX}{:016x}", hash.finish());
        let runtime = data.join(&name);
        for entry in fs::read_dir(data)? {
            let old = entry?.file_name();
            let Some(old) = old.to_str().filter(|n| n.starts_with(PREFIX) && *n != name) else {
                continue;
            };
            // Renaming fails while something in it is running, which protects
            // it from being half deleted. The next start tries again.
            let doomed = data.join(format!("{PREFIX}old"));
            let _ = fs::remove_dir_all(&doomed);
            if old == format!("{PREFIX}old") || fs::rename(data.join(old), &doomed).is_ok() {
                let _ = fs::remove_dir_all(&doomed);
            }
        }
        mirror(engine, &runtime, &REPLACED)?;
        Ok(runtime)
    }

    fn mirror(from: &Path, to: &Path, skip: &[&str]) -> io::Result<()> {
        fs::create_dir_all(to)?;
        for entry in fs::read_dir(from)? {
            let entry = entry?;
            let name = entry.file_name();
            if skip.iter().any(|s| name.eq_ignore_ascii_case(s)) {
                continue;
            }
            if entry.file_type()?.is_dir() {
                mirror(&entry.path(), &to.join(name), &[])?;
            } else {
                link(&entry.path(), &to.join(name))?;
            }
        }
        Ok(())
    }

    pub fn link(from: &Path, to: &Path) -> io::Result<()> {
        let stamp = |p: &Path| fs::metadata(p).and_then(|m| Ok((m.len(), m.modified()?)));
        let source = stamp(from)?;
        if stamp(to).is_ok_and(|current| current == source) {
            return Ok(());
        }
        let temp = temp_name(to);
        let _ = fs::remove_file(&temp);
        if fs::hard_link(from, &temp).is_err() {
            // Keeps the modification time, which the check above relies on.
            fs::copy(from, &temp)?;
        }
        fs::rename(temp, to)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn runtime_follows_engine_changes_without_touching_it() {
        let base = env::temp_dir().join(format!("tessera-test-{}", std::process::id()));
        let (engine, data) = (base.join("firefox"), base.join("data"));
        fs::create_dir_all(engine.join("defaults/pref")).unwrap();
        fs::create_dir_all(engine.join("browser")).unwrap();
        let others = ["old.lib", "browser/omni.ja", "defaults/pref/channel-prefs.js"];
        for name in ENGINE_FILES.into_iter().chain(others) {
            fs::write(engine.join(name), name).unwrap();
        }
        assert!(find(engine.to_str().unwrap()).is_ok());
        assert!(find(base.to_str().unwrap()).is_err());

        let files = |script| Files { script, policies: "{}", library: b"library" };
        let read = |path: PathBuf| fs::read_to_string(path).unwrap();
        let program = assemble(&engine, &data, &files("one")).unwrap();
        let runtime = program.parent().unwrap();
        for name in ENGINE_FILES.into_iter().chain(others) {
            assert_eq!(read(runtime.join(name)), name);
        }

        // An engine update replaces files rather than writing into them.
        let program = engine.join(ENGINE_FILES[0]);
        fs::remove_file(engine.join("old.lib")).unwrap();
        fs::remove_file(&program).unwrap();
        fs::write(&program, "updated").unwrap();
        let program = assemble(&engine, &data, &files("two")).unwrap();
        let runtime = program.parent().unwrap();
        assert!(!runtime.join("old.lib").exists());
        assert_eq!(read(runtime.join(ENGINE_FILES[0])), "updated");
        if cfg!(unix) {
            assert_eq!(program, runtime.join("tessera"));
            assert_eq!(read(program.clone()), "updated");
        }
        assert_eq!(read(runtime.join(SCRIPT)), "two");
        assert_eq!(read(runtime.join(LIBRARY)), "library");
        assert!(!engine.join(SCRIPT).exists());

        let folders = |dir: &Path| {
            let named = |e: &fs::DirEntry| e.file_name().to_string_lossy().starts_with("engine");
            fs::read_dir(dir).unwrap().filter(|e| named(e.as_ref().unwrap())).count()
        };
        assert_eq!(folders(&data), 1, "the outdated runtime is removed");
        fs::remove_dir_all(base).unwrap();
    }
}
