//! The icon and the version Windows shows for `stentor.exe`.

use std::path::PathBuf;

fn main() {
    let version = std::env::var("CARGO_PKG_VERSION").expect("cargo sets the version");
    let parts: Vec<&str> = version.split(['.', '-']).take(3).collect();
    let numbers = format!("{},{},{},0", parts[0], parts[1], parts[2]);
    let icon = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").expect("cargo sets the folder"))
        .join("assets/icons/icon.ico");
    let rc = format!(
        r#"1 ICON "{icon}"
1 VERSIONINFO
FILEVERSION {numbers}
PRODUCTVERSION {numbers}
FILEOS 0x40004
FILETYPE 0x1
BEGIN
  BLOCK "StringFileInfo"
  BEGIN
    BLOCK "040904b0"
    BEGIN
      VALUE "CompanyName", "reteren"
      VALUE "FileDescription", "Stentor"
      VALUE "FileVersion", "{version}"
      VALUE "InternalName", "stentor"
      VALUE "OriginalFilename", "stentor.exe"
      VALUE "ProductName", "Stentor"
      VALUE "ProductVersion", "{version}"
    END
  END
  BLOCK "VarFileInfo"
  BEGIN
    VALUE "Translation", 0x409, 1200
  END
END
"#,
        icon = icon.display().to_string().replace('\\', "\\\\"),
    );
    let out = PathBuf::from(std::env::var("OUT_DIR").expect("cargo sets OUT_DIR")).join("stentor.rc");
    std::fs::write(&out, rc).expect("OUT_DIR is writable");
    println!("cargo:rerun-if-changed=assets/icons/icon.ico");
    embed_resource::compile(&out, embed_resource::NONE).manifest_optional().expect("the resource compiles");
}
