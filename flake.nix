{
  description = "Tessera, a tiling web browser that runs Firefox extensions";

  inputs.nixpkgs.url = "https://channels.nixos.org/nixos-unstable/nixexprs.tar.xz";

  outputs =
    { self, nixpkgs }:
    let
      systems = [
        "x86_64-linux"
        "aarch64-linux"
      ];
      forAllSystems = f: nixpkgs.lib.genAttrs systems (system: f nixpkgs.legacyPackages.${system});
    in
    {
      packages = forAllSystems (pkgs: {
        default = pkgs.callPackage ./nix/package.nix { };
      });

      # Uses the Firefox of the system it is added to.
      overlays.default = final: _: {
        tessera = final.callPackage ./nix/package.nix { };
      };

      nixosModules.default =
        {
          config,
          lib,
          pkgs,
          ...
        }:
        {
          options.programs.tessera = {
            enable = lib.mkEnableOption "Tessera, a tiling web browser";
            package = lib.mkOption {
              type = lib.types.package;
              default = pkgs.callPackage ./nix/package.nix { };
              defaultText = lib.literalMD "Tessera, built around the system's Firefox";
              description = "The Tessera package to install.";
            };
          };
          config = lib.mkIf config.programs.tessera.enable {
            environment.systemPackages = [ config.programs.tessera.package ];
          };
        };

      formatter = forAllSystems (pkgs: pkgs.nixfmt-tree);
    };
}
