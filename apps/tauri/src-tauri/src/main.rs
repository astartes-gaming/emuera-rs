#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

// Windows 既定ヒープは小さな確保・解放が多いインタプリタで遅い (解放処理だけで実行時間の約半分を占めていた)。
#[global_allocator]
static GLOBAL: mimalloc::MiMalloc = mimalloc::MiMalloc;

unsafe extern "C" {
    fn mi_collect(force: bool);
}

fn reclaim_mimalloc() {
    // SAFETY: `mi_collect` is unconditionally exported by the linked mimalloc global allocator.
    unsafe { mi_collect(true) };
}

fn main() {
    emuera_core::set_memory_reclaim_hook(reclaim_mimalloc);
    emuera_tauri::run();
}
