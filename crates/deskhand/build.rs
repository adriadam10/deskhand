//! Compiles the Slint UI in `ui/` into Rust code at build time, with Slint's `fluent` style and the translations in
//! `translations/` built in (Slint picks the one matching the desktop's locale at startup; English otherwise).
//! With the `mcp` feature, element ids and type names are kept too, so the MCP server can find elements.
fn main() {
    let mcp = std::env::var_os("CARGO_FEATURE_MCP").is_some();
    slint_build::compile_with_config(
        "ui/main-window.slint",
        slint_build::CompilerConfiguration::new()
            .with_style("fluent".into())
            .with_bundled_translations("translations")
            .with_debug_info(mcp),
    )
    .expect("Slint UI must compile");
}
