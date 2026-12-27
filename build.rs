fn main() {
    for file in ["app.rc", "app.manifest", "assets/icon.ico"] {
        println!("cargo:rerun-if-changed={file}");
    }
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        embed_resource::compile("app.rc", embed_resource::NONE)
            .manifest_required()
            .expect("could not embed the icon and the manifest");
    }
}
