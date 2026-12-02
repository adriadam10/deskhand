//! Compiles the Slint UI in `ui/` into Rust code at build time, with Slint's `fluent` style.
fn main() {
    slint_build::compile_with_config(
        "ui/main-window.slint",
        slint_build::CompilerConfiguration::new().with_style("fluent".into()),
    )
    .expect("Slint UI must compile");
}
