//! Compiles the Slint UI in `ui/` into Rust code at build time, with Slint's `fluent` style and the translations in
//! `translations/` built in (Slint picks the one matching the desktop's locale at startup; English otherwise).
//! Debug builds and the `mcp` feature keep element ids and type names, so the interface tests and the MCP server can
//! find elements; release builds leave them out.
fn main() {
    let debug_info = std::env::var("PROFILE").as_deref() != Ok("release")
        || std::env::var_os("CARGO_FEATURE_MCP").is_some();
    slint_build::compile_with_config(
        "ui/main-window.slint",
        slint_build::CompilerConfiguration::new()
            .with_style("fluent".into())
            .with_bundled_translations("translations")
            .with_debug_info(debug_info),
    )
    .expect("Slint UI must compile");
}
