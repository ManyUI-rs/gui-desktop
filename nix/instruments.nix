# SPDX-FileCopyrightText: 2026 Sébastien Celles
# SPDX-License-Identifier: MIT

# examples/instruments.rs and examples/names.rs built with crane, as
# DiskMap's NixOS repository packages its graphical interface: winit,
# softbuffer and the clipboard open the Wayland, X11 and keyboard
# libraries at run time (dlopen), so they are put on its library path;
# nothing is linked at build time. AccessKit speaks AT-SPI over D-Bus in
# pure Rust.
{
  craneLib,
  src,
  lib,
  makeWrapper,
  libxkbcommon,
  wayland,
  libx11,
  libxcursor,
  libxi,
  libxrandr,
  libxcb,
}:

let
  runtimeLibraries = [
    wayland
    libxkbcommon
    libx11
    libxcursor
    libxi
    libxrandr
    libxcb
  ];
  commonArgs = {
    inherit src;
    strictDeps = true;
    pname = "manyui-desktop-instruments";
    version = "0.1.0";
    cargoExtraArgs = "--locked -p manyui-desktop --example instruments --example names";
    # The tests run headless with cargo test; the VM test runs the window.
    doCheck = false;
  };
  cargoArtifacts = craneLib.buildDepsOnly commonArgs;
in
craneLib.buildPackage (
  commonArgs
  // {
    inherit cargoArtifacts;
    nativeBuildInputs = [ makeWrapper ];
    # Examples, not binaries: copied from the build.
    installPhaseCommand = ''
      for example in instruments names; do
        install -Dm755 target/release/examples/$example $out/bin/manyui-$example
        wrapProgram $out/bin/manyui-$example \
          --prefix LD_LIBRARY_PATH : ${lib.makeLibraryPath runtimeLibraries}
      done
    '';
    meta = {
      description = "Fixed ManyUI instrument and file name screens, for screen reader checks";
      license = lib.licenses.mit;
      mainProgram = "manyui-instruments";
      platforms = lib.platforms.linux;
    };
  }
)
