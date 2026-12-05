fn main() {
  println!("cargo:rerun-if-changed=icons/nexus-light/icon.ico");
  tauri_build::build()
}
