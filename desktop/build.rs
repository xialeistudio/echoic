use std::{path::Path, process::Command};

fn main() {
    println!("cargo::rerun-if-changed=build.rs");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("macos") {
        // ONNX Runtime uses Objective-C's @available, whose helper lives in clang's own library.
        let output = Command::new("xcrun")
            .args(["clang", "--print-runtime-dir"])
            .output()
            .expect("Xcode's command line tools are needed");
        let dir = String::from_utf8_lossy(&output.stdout);
        println!("cargo::rustc-link-search=native={}", dir.trim());
        println!("cargo::rustc-link-lib=static=clang_rt.osx");
    }
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        // whisper.cpp reads the registry; its crate only says so when Windows is also the host.
        println!("cargo::rustc-link-lib=advapi32");
        describe_exe();
    }
}

/// The icon and the details that Explorer and the task manager show. GPUI loads icon 1 for windows.
fn describe_exe() {
    println!("cargo::rerun-if-changed=assets/icon/icon.ico");
    let var = |name: &str| std::env::var(name).unwrap();
    let icon = Path::new(&var("CARGO_MANIFEST_DIR")).join("assets/icon/icon.ico");
    let icon = icon.display().to_string().replace('\\', "/");
    let version = var("CARGO_PKG_VERSION");
    let numbers = ["MAJOR", "MINOR", "PATCH"].map(|n| var(&format!("CARGO_PKG_VERSION_{n}")));
    let numbers = numbers.join(",");
    let rc = Path::new(&var("OUT_DIR")).join("echoic.rc");
    let text = format!(
        r#"1 ICON "{icon}"
1 VERSIONINFO
FILEVERSION {numbers},0
PRODUCTVERSION {numbers},0
FILEOS 0x40004
FILETYPE 0x1
BEGIN
  BLOCK "StringFileInfo"
  BEGIN
    BLOCK "040904B0"
    BEGIN
      VALUE "FileDescription", "Echoic"
      VALUE "FileVersion", "{version}"
      VALUE "ProductName", "Echoic"
      VALUE "ProductVersion", "{version}"
      VALUE "LegalCopyright", "MIT License"
    END
  END
  BLOCK "VarFileInfo"
  BEGIN
    VALUE "Translation", 0x409, 1200
  END
END
"#
    );
    std::fs::write(&rc, text).unwrap();
    embed_resource::compile(&rc, embed_resource::NONE)
        .manifest_optional()
        .unwrap();
}
