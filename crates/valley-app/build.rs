//! Gives the Windows program its icon and name.
fn main() {
    println!("cargo:rerun-if-changed=assets/icon.ico");
    #[cfg(windows)]
    winresource::WindowsResource::new()
        .set_icon("assets/icon.ico")
        .set("FileDescription", "Life Engine")
        .set("ProductName", "Life Engine")
        .compile()
        .expect("could not add the icon");
}
