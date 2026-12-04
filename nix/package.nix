{ lib
, stdenv
, rustPlatform
, installShellFiles
  # Which parts of AEONIX to compile in. Always one executable, `aeonix`.
, features ? [ "fetch" "stats" "helper" ]
}:

let
  allFeatures = [ "fetch" "stats" "helper" ];
  sorted = lib.sort (a: b: a < b);
  isFull = sorted features == sorted allFeatures;
in

assert lib.assertMsg (features != [ ]) "aeonix: at least one feature is required";
assert lib.assertMsg (lib.all (f: lib.elem f allFeatures) features)
  "aeonix: unknown feature in ${builtins.toJSON features}; valid features: ${lib.concatStringsSep ", " allFeatures}";

rustPlatform.buildRustPackage {
  pname = if isFull then "aeonix" else "aeonix-${lib.concatStringsSep "-" features}";
  version = (lib.importTOML ../Cargo.toml).package.version;

  src = lib.fileset.toSource {
    root = ../.;
    fileset = lib.fileset.unions [
      ../Cargo.toml
      ../Cargo.lock
      ../src
      ../templates
    ];
  };

  cargoLock.lockFile = ../Cargo.lock;

  buildNoDefaultFeatures = true;
  buildFeatures = features;

  nativeBuildInputs = [ installShellFiles ];

  postInstall = ''
    install -Dm644 templates/noctalia/aeonix-theme.toml \
      templates/noctalia/user-templates.example.toml \
      -t $out/share/aeonix/templates/noctalia
  '' + lib.optionalString (stdenv.buildPlatform.canExecute stdenv.hostPlatform) ''
    installShellCompletion --cmd aeonix \
      --bash <($out/bin/aeonix completions bash) \
      --fish <($out/bin/aeonix completions fish) \
      --zsh <($out/bin/aeonix completions zsh)
  '';

  meta = {
    description = "NixOS-exclusive CLI/TUI for system information, monitoring and management";
    homepage = "https://github.com/aeodom/aeonix-cli";
    mainProgram = "aeonix";
    platforms = lib.platforms.linux;
  };
}
