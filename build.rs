fn main() {
    println!("cargo:rerun-if-changed=resources");
    #[cfg(windows)]
    embed_resource::compile("resources/windows.rc", embed_resource::NONE)
        .manifest_required()
        .expect("Windows resources must compile");
}
