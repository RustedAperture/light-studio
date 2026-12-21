{ pkgs ? import <nixpkgs> {} }:
pkgs.mkShell {
  nativeBuildInputs = [ pkgs.stdenv.cc ];
  LD_LIBRARY_PATH = pkgs.lib.makeLibraryPath (with pkgs; [
    vulkan-loader wayland libxkbcommon libx11 libxcursor libxi libxrandr
  ]);
  WGPU_BACKEND = "vulkan";
}
