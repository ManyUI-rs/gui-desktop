# SPDX-FileCopyrightText: 2026 Sébastien Celles
# SPDX-License-Identifier: MIT

# The instruments example (examples/instruments.rs) packaged, and the NixOS
# VM test of what Orca says for it (MUI-056):
#
#   nix build -f nix tests.orca
#
# nixpkgs (nixos-26.05) and crane are pinned in pins.json, at the revisions
# DiskMap's NixOS repository uses. The Cargo git dependencies
# (manyui-raster, manyui-rs) are fetched by revision at evaluation
# (crane, builtins.fetchGit).
{
  system ? builtins.currentSystem,
}:

let
  pins = builtins.fromJSON (builtins.readFile ./pins.json);
  fetch =
    pin:
    builtins.fetchTarball {
      inherit (pin) url;
      sha256 = pin.narHash;
    };
  pkgs = import (fetch pins.nixpkgs) {
    inherit system;
    config = { };
    overlays = [ ];
  };
  craneLib = import (fetch pins.crane) { inherit pkgs; };
  instruments = pkgs.callPackage ./instruments.nix {
    inherit craneLib;
    src = craneLib.cleanCargoSource ../.;
  };
in
{
  inherit instruments pkgs;
  tests.orca = pkgs.testers.nixosTest (
    import ./tests/orca-instruments.nix {
      inherit pkgs instruments;
    }
  );
}
