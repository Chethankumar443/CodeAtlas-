// Prevents additional console window on Windows in release builds
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    if std::env::args().any(|arg| arg == "--mcp") {
        gris_desktop_lib::run_mcp_server();
        return;
    }
    gris_desktop_lib::run()
}
