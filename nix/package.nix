# Builds Tessera around the Firefox that nixpkgs provides.
{
  lib,
  rustPlatform,
  firefox,
}:

rustPlatform.buildRustPackage {
  pname = "tessera";
  version = (lib.importTOML ../Cargo.toml).package.version;

  src = lib.fileset.toSource {
    root = ../.;
    fileset = lib.fileset.unions [
      ../assets
      ../build.rs
      ../Cargo.lock
      ../Cargo.toml
      ../core
      ../src
      ../tessera.desktop
    ];
  };
  cargoLock.lockFile = ../Cargo.lock;
  cargoTestFlags = [ "--workspace" ];

  # nixpkgs starts Firefox through a script that sets up its sound, video and
  # graphics libraries. Tessera needs the same, so it uses that script too.
  postInstall = ''
    mkdir -p $out/libexec
    mv $out/bin/tessera $out/libexec/tessera
    sed 's|^exec -a "$0" "[^"]*"|export TESSERA_ENGINE="''${TESSERA_ENGINE-${firefox}/lib/firefox}"\nexec -a "$0" "'$out'/libexec/tessera"|' \
      ${firefox}/bin/firefox > $out/bin/tessera
    chmod +x $out/bin/tessera
    grep -q "^exec .*$out/libexec/tessera" $out/bin/tessera

    install -Dm644 tessera.desktop -t $out/share/applications
    install -Dm644 assets/icon.svg $out/share/icons/hicolor/scalable/apps/tessera.svg
  '';

  meta = {
    description = "Tiling web browser that runs Firefox extensions";
    homepage = "https://github.com/wcif/tessera";
    license = lib.licenses.mit;
    mainProgram = "tessera";
    platforms = lib.platforms.linux;
  };
}
