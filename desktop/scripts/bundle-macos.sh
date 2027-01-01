#!/bin/bash
# Build dist/Echoic.app and dist/echoic-macos-arm64.dmg. macOS only gives the microphone to an app with a usage description.
set -euo pipefail
cd "$(dirname "$0")/.."

version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
# Must match LSMinimumSystemVersion below; the C++ libraries read it too.
export MACOSX_DEPLOYMENT_TARGET=13.0
cargo build --release --bin echoic

app=dist/Echoic.app
icons=dist/Echoic.iconset
rm -rf "$app" "$icons"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources" "$icons"
cp target/release/echoic "$app/Contents/MacOS/"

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
    <key>LSMinimumSystemVersion</key><string>13.0</string>
    <key>LSApplicationCategoryType</key><string>public.app-category.education</string>
    <key>NSHighResolutionCapable</key><true/>
    <key>NSMicrophoneUsageDescription</key><string>Echoic records you repeating a sentence and scores it. Recordings stay on this computer.</string>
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

image=dist/echoic-macos-$(uname -m).dmg
disk=dist/macos-disk
rm -rf "$disk" "$image"
mkdir -p "$disk"
cp -R "$app" "$disk/"
ln -s /Applications "$disk/Applications"
hdiutil create -quiet -volname Echoic -srcfolder "$disk" -fs HFS+ -format UDZO "$image"
rm -rf "$disk"
ls -lh "$image"
