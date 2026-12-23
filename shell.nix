{ pkgs ? import <nixpkgs> {} }:
pkgs.mkShell {
  nativeBuildInputs = with pkgs; [ cargo rustc rustfmt clippy pkg-config grim ];
  buildInputs = with pkgs; [ wayland fontconfig libxkbcommon ];
  LD_LIBRARY_PATH = pkgs.lib.makeLibraryPath (with pkgs; [
    vulkan-loader wayland libxkbcommon libx11 libxcursor libxi libxrandr
  ]);
  WGPU_BACKEND = "vulkan";
}
