self:
{ config, lib, pkgs, ... }:

let
  cfg = config.programs.aeonix;

  allParts = [ "fetch" "stats" "helper" ];

  # `enable` means everything; otherwise only the parts switched on.
  selected =
    if cfg.enable then allParts
    else lib.filter (part: cfg.${part}.enable) allParts;
in
{
  options.programs.aeonix = {
    enable = lib.mkEnableOption "the full AEONIX suite (fetch, stats and helper)";

    fetch.enable = lib.mkEnableOption "only `aeonix fetch`, the system information display";

    stats.enable = lib.mkEnableOption "only `aeonix stats`, the resource monitor";

    helper.enable = lib.mkEnableOption ''
      only the NixOS management commands: `aeonix update`, `upgrade`, `build`,
      `boot`, `test`, `clean` and `blast`
    '';

    package = lib.mkOption {
      type = lib.types.package;
      default = self.packages.${pkgs.stdenv.hostPlatform.system}.default;
      defaultText = lib.literalExpression "aeonix.packages.\${pkgs.stdenv.hostPlatform.system}.default";
      description = ''
        The AEONIX package. It must support `override { features = [ ... ]; }`,
        which is how the enabled parts are selected.
      '';
    };
  };

  config = lib.mkIf (selected != [ ]) {
    # One executable containing exactly the selected parts, so combining
    # several of them never installs two conflicting `aeonix` binaries.
    environment.systemPackages = [
      (cfg.package.override { features = selected; })
    ];
  };
}
