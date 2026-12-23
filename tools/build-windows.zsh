#!/usr/bin/env zsh
set -euo pipefail
cd "${0:A:h:h}"

target=x86_64-pc-windows-gnu
rust=1.100.1
compiler=$(rustup which --toolchain "$rust" rustc)
export PATH="${compiler:h}:$PATH"
if [[ ! -d "$(rustc --print target-libdir --target "$target")" ]]; then
    rustup target add --toolchain "$rust" "$target"
fi

# Keep the MinGW 15 toolchain independent of the host Linux compiler.
cross='github:NixOS/nixpkgs/148bab9c1c3c53136ecb44a6ea356a0ed5b39b06#pkgsCross.mingw-msvcrt-x86_64'
outputs=$(nix build --no-link --print-out-paths "$cross".{stdenv.cc,stdenv.cc.bintools,windows.mcfgthreads,windows.pthreads}'^out')
read -r gcc binutils mcfgthread pthreads <<< "${outputs//$'\n'/ }"
export PATH="$gcc/bin:$binutils/bin:$PATH"
export CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER=x86_64-w64-mingw32-gcc
export CARGO_TARGET_X86_64_PC_WINDOWS_GNU_RUSTFLAGS="-L native=$pthreads/lib -L native=$mcfgthread/lib"
export CXX_x86_64_pc_windows_gnu=x86_64-w64-mingw32-g++
export AR_x86_64_pc_windows_gnu=x86_64-w64-mingw32-ar

function compile_gpui_shaders() (
    local cache=$1 source=$2 work
    mkdir -p "$cache"
    work=$(mktemp -d "$cache/tmp.XXXXXXXX")
    trap 'rm -rf -- "$work"' EXIT
    x86_64-w64-mingw32-gcc tools/gpui-shaders.c -o "$work/compile.exe" \
        -static -L"$mcfgthread/lib" -ld3dcompiler_47
    cp "$source" "$work/shaders.hlsl"
    cd "$work"
    curl -fsSL --max-time 90 -o d3dcompiler_47.dll \
        https://raw.githubusercontent.com/mozilla/fxc2/9aba9b11079303d5577e0e3eb455f4d00f3b5946/dll/d3dcompiler_47.dll
    echo '4432bbd1a390874f3f0a503d45cc48d346abc3a8c0213c289f4b615bf0ee84f3  d3dcompiler_47.dll' | sha256sum -c -
    mkdir cso
    export WINEPREFIX="$work/wine" WINEDEBUG=-all WINEDLLOVERRIDES='d3dcompiler_47=n;mscoree,mshtml='
    timeout 120s wine ./compile.exe
    timeout 30s wineserver -w
    mv -T cso "$GPUI_SHADERS_DIR"
)

if [[ -z ${GPUI_SHADERS_DIR:-} ]]; then
    # Resolve the actual locked dependency, including vendored Cargo sources.
    metadata=$(cargo metadata --locked --format-version 1 --filter-platform "$target" |
        jq -er '.target_directory, (.packages[] | select(.name == "gpui_renderer_d3d11") | .manifest_path)')
    cache="${metadata%%$'\n'*}/$target/gpui-shaders"
    manifest="${metadata#*$'\n'}"
    shader="${manifest:h}/src/shaders.hlsl"
    key=$(cat "$shader" tools/gpui-shaders.c | sha256sum)
    export GPUI_SHADERS_DIR="$cache/${key%% *}"
    if [[ ! -d "$GPUI_SHADERS_DIR" ]]; then
        compile_gpui_shaders "$cache" "$shader"
    fi
fi

export GPUI_SHADERS_DIR="${GPUI_SHADERS_DIR:A}"
objects=("$GPUI_SHADERS_DIR"/*.cso(N))
if (( ${#objects} < 16 )); then
    print -u2 "Expected 16 compiled GPUI shaders in $GPUI_SHADERS_DIR"
    exit 1
fi
for object in "${objects[@]}"; do
    if [[ $(head -c4 "$object") != DXBC ]]; then
        print -u2 "Invalid Direct3D shader $object"
        exit 1
    fi
done

cargo build --locked --release --target "$target" --bin light-studio "$@"
