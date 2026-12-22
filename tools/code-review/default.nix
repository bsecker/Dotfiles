# AI generated file, delete comment if you can vouch for the code
{ pkgs ? import <nixpkgs> { } }:

pkgs.rustPlatform.buildRustPackage {
  pname = "code-review";
  version = "0.1.0";
  src = pkgs.lib.fileset.toSource {
    root = ./.;
    fileset = pkgs.lib.fileset.unions [
      ./Cargo.toml
      ./Cargo.lock
      ./src
    ];
  };
  cargoLock.lockFile = ./Cargo.lock;
  nativeCheckInputs = [ pkgs.git ];

  meta = {
    description = "Ratatui Git review tool with external Difftastic rendering";
    mainProgram = "code-review";
    platforms = pkgs.lib.platforms.unix;
  };
}
