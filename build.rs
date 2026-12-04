fn main() {
    println!("cargo:rerun-if-changed=assets/paste.rc");
    println!("cargo:rerun-if-changed=assets/paste.ico");
    embed_resource::compile("assets/paste.rc", embed_resource::NONE)
        .manifest_optional()
        .unwrap();
}
