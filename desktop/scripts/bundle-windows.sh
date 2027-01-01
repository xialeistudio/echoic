#!/bin/bash
# Build dist/echoic-windows-<arch>.zip on a Mac. Usage: bundle-windows.sh [arm64|x64]...
# Needs: cargo-xwin, LLVM and LLD 21, and the Rust targets <arch>-pc-windows-msvc.
# assets/shaders holds GPUI's shaders, which only Windows can compile: see scripts/shaders.ps1.
set -euo pipefail
cd "$(dirname "$0")/.."

export PATH="$(brew --prefix llvm@21)/bin:$(brew --prefix lld@21)/bin:$PATH"
export GPUI_SHADERS_DIR="${GPUI_SHADERS_DIR:-$PWD/assets/shaders}"
# One set of files for both, so that the second build does not fetch them again.
export XWIN_ARCH=x86_64,aarch64

# Without these whisper.cpp, when cross-compiled, does without what every PC since 2013 can do and
# is many times slower. They only concern x64.
export GGML_SSE42=ON GGML_AVX=ON GGML_AVX2=ON GGML_BMI2=ON GGML_FMA=ON GGML_F16C=ON

# whisper-rs-sys looks at the system it is built on, so on a Mac it asks for Apple's library.
mkdir -p target/stubs
rm -f target/stubs/ggml-blas.lib
llvm-ar rc target/stubs/ggml-blas.lib

for arch in "${@:-arm64}"; do
    case $arch in
        arm64) target=aarch64-pc-windows-msvc ;;
        x64) target=x86_64-pc-windows-msvc ;;
        *) echo "unknown: $arch" >&2; exit 1 ;;
    esac
    RUSTFLAGS="-L native=$PWD/target/stubs" \
        cargo xwin build --release --bin echoic --target $target
    out=dist/windows-$arch/Echoic
    rm -rf "dist/windows-$arch" "dist/echoic-windows-$arch.zip"
    mkdir -p "$out"
    cp target/$target/release/echoic.exe "$out/Echoic.exe"
    find target/$target/release -maxdepth 1 -name '*.dll' -exec cp -L {} "$out/" \;
    # Otherwise the Visual C++ runtime would have to be installed first.
    python3 -I scripts/vcruntime.py $arch target/vcruntime/$arch
    cp target/vcruntime/$arch/*.dll "$out/"
    cp ../LICENSE "$out/LICENSE.txt"
    (cd "dist/windows-$arch" && zip -qr "../echoic-windows-$arch.zip" Echoic)
    ls -lh "$out" "dist/echoic-windows-$arch.zip"
done
