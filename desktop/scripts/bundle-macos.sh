#!/bin/bash
# Build dist/macos-<arch>/Echoic.app and dist/echoic-macos-<arch>.dmg. Usage: bundle-macos.sh [arm64|x64]
# macOS only gives the microphone to an app with a usage description.
set -euo pipefail
cd "$(dirname "$0")/.."

version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
arch=${1:-arm64}
app=dist/macos-$arch/Echoic.app
icons=dist/macos-$arch/Echoic.iconset
rm -rf "$app" "$icons"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources" "$icons"

# Also the LSMinimumSystemVersion below; the C++ libraries read it too.
case $arch in
    arm64)
        export MACOSX_DEPLOYMENT_TARGET=13.0
        cargo build --release --bin echoic --target aarch64-apple-darwin
        cp target/aarch64-apple-darwin/release/echoic "$app/Contents/MacOS/"
        ;;
    x64)
        # ONNX Runtime 1.23.2 is the last one built for Intel Macs, and it asks for 13.4.
        export MACOSX_DEPLOYMENT_TARGET=13.4
        source scripts/intel-mac.sh
        cargo build --release --bin echoic --target x86_64-apple-darwin
        cp target/x86_64-apple-darwin/release/echoic "$app/Contents/MacOS/"
        mkdir -p "$app/Contents/Frameworks"
        cp "$ORT_LIB_PATH/libonnxruntime.1.23.2.dylib" "$app/Contents/Frameworks/"
        codesign --force --sign - "$app/Contents/Frameworks/libonnxruntime.1.23.2.dylib"
        ;;
    *) echo "unknown: $arch" >&2; exit 1 ;;
esac

for size in 16 32 128 256 512; do
    rsvg-convert -w $size -h $size assets/icon/icon.svg -o "$icons/icon_${size}x${size}.png"
    rsvg-convert -w $((size * 2)) -h $((size * 2)) assets/icon/icon.svg -o "$icons/icon_${size}x${size}@2x.png"
done
iconutil -c icns "$icons" -o "$app/Contents/Resources/Echoic.icns"
rm -rf "$icons"

cat > "$app/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>CFBundleName</key><string>Echoic</string>
    <key>CFBundleDisplayName</key><string>Echoic</string>
    <key>CFBundleIdentifier</key><string>io.github.xialeistudio.echoic</string>
    <key>CFBundleExecutable</key><string>echoic</string>
    <key>CFBundleIconFile</key><string>Echoic</string>
    <key>CFBundlePackageType</key><string>APPL</string>
    <key>CFBundleShortVersionString</key><string>$version</string>
    <key>CFBundleVersion</key><string>$version</string>
    <key>LSMinimumSystemVersion</key><string>$MACOSX_DEPLOYMENT_TARGET</string>
    <key>LSApplicationCategoryType</key><string>public.app-category.education</string>
    <key>NSHighResolutionCapable</key><true/>
    <key>NSMicrophoneUsageDescription</key><string>Echoic records you repeating a sentence and scores it. Recordings stay on this computer.</string>
    <key>CFBundleLocalizations</key>
    <array><string>en</string><string>zh-Hans</string><string>zh-Hant</string><string>ja</string><string>ko</string></array>
    <key>NSHumanReadableCopyright</key><string>© 2026 xialeistudio, MIT License</string>
    <key>CFBundleDevelopmentRegion</key><string>en</string>
</dict>
</plist>
PLIST

# The question macOS asks before the first recording, in the languages of the app.
ask() {
    mkdir -p "$app/Contents/Resources/$1.lproj"
    echo "NSMicrophoneUsageDescription = \"$2\";" > "$app/Contents/Resources/$1.lproj/InfoPlist.strings"
}
ask en "Echoic records you repeating a sentence and scores it. Recordings stay on this computer."
ask zh-Hans "Echoic 使用麦克风录制跟读并评分，录音只保存在这台电脑上。"
ask zh-Hant "Echoic 使用麦克風錄製跟讀並評分，錄音只儲存在這台電腦上。"
ask ja "Echoic はマイクで音読を録音して採点します。録音はこのコンピューターにのみ保存されます。"
ask ko "Echoic은 마이크로 따라 읽기를 녹음하여 채점합니다. 녹음은 이 컴퓨터에만 저장됩니다."
plutil -lint -s "$app"/Contents/Resources/*.lproj/InfoPlist.strings "$app/Contents/Info.plist"

# Without a Developer ID and notarisation, whoever downloads it has to allow it in System Settings.
codesign --force --sign - "$app"
du -sh "$app"

image=dist/echoic-macos-$arch.dmg
disk=dist/macos-$arch/disk
rm -rf "$disk" "$image"
mkdir -p "$disk"
cp -R "$app" "$disk/"
ln -s /Applications "$disk/Applications"
hdiutil create -quiet -volname Echoic -srcfolder "$disk" -fs HFS+ -format UDZO "$image"
rm -rf "$disk"
ls -lh "$image"
