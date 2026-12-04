{
  description = "AEONIX - a NixOS-exclusive CLI/TUI for system information and management";

  inputs.nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";

  outputs = { self, nixpkgs }:
    let
      systems = [ "x86_64-linux" "aarch64-linux" ];
      forAllSystems = f:
        nixpkgs.lib.genAttrs systems (system: f nixpkgs.legacyPackages.${system});
    in
    {
      packages = forAllSystems (pkgs: rec {
        aeonix = pkgs.callPackage ./nix/package.nix { };
        default = aeonix;
        # The same single executable, built with only some commands.
        aeonix-fetch = aeonix.override { features = [ "fetch" ]; };
        aeonix-stats = aeonix.override { features = [ "stats" ]; };
        aeonix-helper = aeonix.override { features = [ "helper" ]; };
      });

      apps = forAllSystems (pkgs: {
        default = {
          type = "app";
          program = nixpkgs.lib.getExe self.packages.${pkgs.stdenv.hostPlatform.system}.default;
        };
      });

      devShells = forAllSystems (pkgs: {
        default = pkgs.mkShell {
          packages = with pkgs; [ cargo rustc rustfmt clippy rust-analyzer ];
          RUST_SRC_PATH = pkgs.rustPlatform.rustLibSrc;
        };
      });

      nixosModules.default = import ./nix/module.nix self;
    };
}
