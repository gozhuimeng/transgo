fn main() {
    println!("cargo:rerun-if-changed=transgo.rc");
    println!("cargo:rerun-if-changed=../transgo-gui/assets/transgo.ico");
    embed_resource::compile("transgo.rc", embed_resource::NONE)
        .manifest_optional()
        .expect("failed to embed Windows icon resource");
}
