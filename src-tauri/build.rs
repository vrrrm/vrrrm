fn main() {
    // tauri_build はアイコンの変更を見ないので、差し替えても前のアイコンのまま組み上がってしまう
    println!("cargo:rerun-if-changed=icons/icon.ico");
    tauri_build::build();
}
