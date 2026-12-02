//! deskhand: a fast, native desktop client for Zammad.

slint::include_modules!();

fn main() -> Result<(), slint::PlatformError> {
    MainWindow::new()?.run()
}
