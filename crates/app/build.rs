fn main() -> Result<(), embed_resource::CompilationResult> {
    if std::env::var_os("CARGO_CFG_WINDOWS").is_none() {
        return Ok(());
    }

    println!("cargo:rerun-if-changed=assets/riftlight.rc");
    println!("cargo:rerun-if-changed=assets/riftlight.ico");
    embed_resource::compile("assets/riftlight.rc", embed_resource::NONE).manifest_required()
}
