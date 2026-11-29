#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

// Windows 既定ヒープは小さな確保・解放が多いインタプリタで遅い (解放処理だけで実行時間の約半分を占めていた)。
#[global_allocator]
static GLOBAL: mimalloc::MiMalloc = mimalloc::MiMalloc;

fn main() { emuera_tauri::run(); }
