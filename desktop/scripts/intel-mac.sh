# Settings for building and testing for Intel Macs, on any Mac. Source it from the desktop folder:
#   source scripts/intel-mac.sh && cargo test --lib --target x86_64-apple-darwin
# The ort crate has no build of ONNX Runtime for them, so this one comes from Microsoft.
ort=onnxruntime-osx-x86_64-1.23.2
if [ ! -d "target/$ort" ]; then
    mkdir -p target
    curl -fL -o "target/$ort.tgz" "https://github.com/microsoft/onnxruntime/releases/download/v1.23.2/$ort.tgz" &&
        echo "d10359e16347b57d9959f7e80a225a5b4a66ed7d7e007274a15cae86836485a6  target/$ort.tgz" | shasum -a 256 -c - &&
        tar xzf "target/$ort.tgz" -C target || return 1
fi
export ORT_LIB_PATH="$PWD/target/$ort/lib" ORT_PREFER_DYNAMIC_LINK=1
# The app looks in its own bundle; cargo tells tests and examples where the library is.
export CARGO_TARGET_X86_64_APPLE_DARWIN_RUSTFLAGS="-C link-arg=-Wl,-rpath,@executable_path/../Frameworks"
# Otherwise whisper.cpp does without what every Mac that runs macOS 13 can do, and is many times slower.
export GGML_NATIVE=OFF GGML_SSE42=ON GGML_AVX=ON GGML_AVX2=ON GGML_BMI2=ON GGML_FMA=ON GGML_F16C=ON
