fn main() {
    println!("cargo:rerun-if-changed=ifindfont.manifest");
    println!("cargo:rerun-if-changed=ifindfont.rc");
    println!("cargo:rerun-if-changed=icons/icon.ico");
    embed_resource::compile("ifindfont.rc", embed_resource::NONE).manifest_required().unwrap();
}
