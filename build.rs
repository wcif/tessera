//! Compiles `core/` to a native library so `main.rs` can embed it, and gives
//! the Windows program its icon and version information.

use std::path::Path;
use std::process::Command;
use std::{env, fs};

fn main() {
    build_core();
    if env::var("CARGO_CFG_WINDOWS").is_ok() {
        embed_resources();
    }
}

/// The core is a single dependency-free crate, so calling rustc directly is
/// enough and avoids running cargo inside cargo.
fn build_core() {
    println!("cargo:rerun-if-changed=core/src");
    // The same name everywhere, because on Windows rustc insists on this ending.
    let out = Path::new(&env::var("OUT_DIR").unwrap()).join("core.dll");
    let target = env::var("TARGET").unwrap();
    let mut rustc = Command::new(env::var("RUSTC").unwrap());
    rustc
        .args(["--crate-name=tessera_core", "--crate-type=cdylib", "--edition=2021"])
        .args(["-Copt-level=z", "-Clto=fat", "-Ccodegen-units=1"])
        .args(["-Cpanic=abort", "-Cstrip=symbols", "--target"])
        .arg(&target);
    if let Ok(linker) = env::var("RUSTC_LINKER") {
        rustc.arg(format!("-Clinker={linker}"));
    }
    if target.ends_with("msvc") {
        // So it does not need the Visual C++ runtime to be installed.
        rustc.arg("-Ctarget-feature=+crt-static");
    }
    let status =
        rustc.arg("core/src/lib.rs").arg("-o").arg(&out).status().expect("could not run rustc");
    assert!(status.success(), "building the core library failed");
}

/// Writes a compiled resource file by hand, because the tool for it is not on
/// PATH in a normal Visual Studio install. Microsoft's linker takes it as is.
fn embed_resources() {
    println!("cargo:rerun-if-changed=assets/icon.ico");
    let out = env::var("OUT_DIR").unwrap();
    let file = Path::new(&out).join("tessera.res");
    fs::write(&file, resources(&fs::read("assets/icon.ico").unwrap())).unwrap();
    if env::var("CARGO_CFG_TARGET_ENV").unwrap() == "msvc" {
        println!("cargo:rustc-link-arg-bins={}", file.display());
        return;
    }
    let object = Path::new(&out).join("resources.o");
    let prefixed = format!("{}-w64-mingw32-windres", env::var("CARGO_CFG_TARGET_ARCH").unwrap());
    let converted = [prefixed.as_str(), "windres"].iter().any(|tool| {
        let mut windres = Command::new(tool);
        windres.args(["-J", "res", "-O", "coff"]).arg(&file).arg(&object);
        windres.status().is_ok_and(|s| s.success())
    });
    if converted {
        println!("cargo:rustc-link-arg-bins={}", object.display());
    } else {
        println!("cargo:warning=windres was not found, so tessera.exe gets no icon");
    }
}

fn resources(ico: &[u8]) -> Vec<u8> {
    const ICON: u16 = 3;
    const ICON_GROUP: u16 = 14;
    const VERSION: u16 = 16;
    let mut out = Vec::new();
    // The format starts with an empty entry.
    resource(&mut out, 0, 0, &[]);
    let count = u16::from_le_bytes([ico[4], ico[5]]);
    // The group is the .ico file's own index with ids in place of offsets.
    let mut group = ico[..6].to_vec();
    for id in 1..=count {
        let entry = &ico[6 + 16 * (id as usize - 1)..][..16];
        let number = |at: usize| u32::from_le_bytes(entry[at..at + 4].try_into().unwrap()) as usize;
        resource(&mut out, ICON, id, &ico[number(12)..][..number(8)]);
        group.extend(&entry[..12]);
        group.extend(id.to_le_bytes());
    }
    resource(&mut out, ICON_GROUP, 1, &group);
    resource(&mut out, VERSION, 1, &version_info());
    out
}

fn resource(out: &mut Vec<u8>, kind: u16, id: u16, data: &[u8]) {
    const ENGLISH: u16 = 0x409;
    out.extend((data.len() as u32).to_le_bytes());
    out.extend(32u32.to_le_bytes()); // header size
    for value in [0xFFFF, kind, 0xFFFF, id, 0, 0, 0, if kind == 0 { 0 } else { ENGLISH }] {
        out.extend(value.to_le_bytes());
    }
    out.extend([0; 8]);
    out.extend(data);
    pad(out);
}

fn pad(out: &mut Vec<u8>) {
    out.resize(out.len().next_multiple_of(4), 0);
}

fn version_info() -> Vec<u8> {
    let version = env::var("CARGO_PKG_VERSION").unwrap();
    let part = |name: &str| -> u32 {
        env::var(format!("CARGO_PKG_VERSION_{name}")).unwrap().parse().unwrap()
    };
    let (high, low) = (part("MAJOR") << 16 | part("MINOR"), part("PATCH") << 16);
    let fixed = [0xFEEF04BD, 0x10000, high, low, high, low, 0x3F, 0, 0x40004, 1, 0, 0, 0];
    let fixed: Vec<u8> = fixed.iter().flat_map(|v: &u32| v.to_le_bytes()).collect();
    let strings: Vec<_> = [
        ("CompanyName", "Tessera"),
        ("FileDescription", "Tessera"),
        ("FileVersion", &version),
        ("InternalName", "tessera"),
        ("OriginalFilename", "tessera.exe"),
        ("ProductName", "Tessera"),
        ("ProductVersion", &version),
    ]
    .iter()
    .map(|(key, value)| {
        let text: Vec<u8> =
            value.encode_utf16().chain([0]).flat_map(u16::to_le_bytes).collect();
        block(key, text.len() / 2, true, &text, &[])
    })
    .collect();
    // 0409 is English, 04b0 is Unicode.
    let table = block("040904b0", 0, true, &[], &strings);
    let translation = block("Translation", 4, false, &[9, 4, 0xB0, 4], &[]);
    let parts = [
        block("StringFileInfo", 0, true, &[], &[table]),
        block("VarFileInfo", 0, true, &[], &[translation]),
    ];
    block("VS_VERSION_INFO", fixed.len(), false, &fixed, &parts)
}

/// One node of the version information tree.
fn block(key: &str, length: usize, text: bool, value: &[u8], children: &[Vec<u8>]) -> Vec<u8> {
    let mut out = vec![0, 0];
    out.extend((length as u16).to_le_bytes());
    out.extend((text as u16).to_le_bytes());
    out.extend(key.encode_utf16().chain([0]).flat_map(u16::to_le_bytes));
    pad(&mut out);
    out.extend(value);
    for child in children {
        pad(&mut out);
        out.extend(child);
    }
    let size = out.len() as u16;
    out[..2].copy_from_slice(&size.to_le_bytes());
    out
}
