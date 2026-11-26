use std::{path::PathBuf, sync::{atomic::{AtomicU64, Ordering}, mpsc}};
use emuera_core::Config;
use tauri::{AppHandle, State, Window};
use tauri_plugin_dialog::DialogExt;

use crate::session::*;

type Job = Box<dyn FnOnce(&mut Option<AppSession>) + Send>;

pub struct SessionHost {
    jobs: mpsc::Sender<Job>,
    startup_debug: bool,
    applied_window_seq: AtomicU64,
}

impl SessionHost {
    pub fn new(args: StartupArgs) -> Self {
        let startup_debug = args.debug_mode;
        let (jobs, queue) = mpsc::channel::<Job>();
        // Keep the runtime and its console on one thread. IPC and asset rendering share this queue.
        std::thread::spawn(move || {
            let mut slot = match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                AppSession::from_startup(args)
            })) {
                Ok(session) => Some(session),
                Err(_) => {
                    let mut fallback = AppSession::new();
                    fallback.set_error("セッション初期化中にパニックが発生しました。");
                    Some(fallback)
                }
            };
            for job in queue {
                let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| job(&mut slot)));
            }
        });
        Self { jobs, startup_debug, applied_window_seq: AtomicU64::new(0) }
    }

    pub fn call<T: Send + 'static>(
        &self,
        operation: impl FnOnce(&mut AppSession) -> SessionResult<T> + Send + 'static,
    ) -> SessionResult<T> {
        let (reply, response) = mpsc::sync_channel(1);
        self.call_async(operation, move |res| {
            let _ = reply.send(res);
        });
        response.recv().map_err(|_| "Session worker stopped".to_string())?
    }

    pub fn call_async<T: Send + 'static>(
        &self,
        operation: impl FnOnce(&mut AppSession) -> SessionResult<T> + Send + 'static,
        on_done: impl FnOnce(SessionResult<T>) + Send + 'static,
    ) {
        let cb = std::sync::Arc::new(std::sync::Mutex::new(Some(on_done)));
        let cb_worker = std::sync::Arc::clone(&cb);
        let res = self.jobs.send(Box::new(move |slot| {
            let session = slot.get_or_insert_with(AppSession::new);
            let panicked = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| operation(session)));
            let result = match panicked {
                Ok(r) => r,
                Err(_) => {
                    // Replace potentially torn state with a clean recoverable session.
                    let mut recovered = AppSession::new();
                    recovered.set_error("処理中に内部エラー(panic)が発生しました。再起動してください。");
                    *slot = Some(recovered);
                    Err("処理中に内部エラー(panic)が発生しました。".into())
                }
            };
            if let Ok(mut guard) = cb_worker.lock()
                && let Some(done) = guard.take()
            {
                done(result);
            }
        }));
        if res.is_err()
            && let Ok(mut guard) = cb.lock()
            && let Some(done) = guard.take()
        {
            done(Err("Session worker stopped".into()));
        }
    }
}

fn apply_window_geometry(window: &Window, geom: &WindowGeometry) {
    let _ = window.set_title(&geom.title);
    if (!geom.window_maximized || !geom.sizable_window) && window.is_maximized().unwrap_or(false) {
        let _ = window.unmaximize();
    }
    let min_w = f64::from(geom.inner_width).min(320.0);
    let min_h = f64::from(geom.inner_height).min(160.0);
    let _ = window.set_min_size(Some(tauri::Size::Logical(tauri::LogicalSize::new(min_w, min_h))));
    let _ = window.set_max_size(None::<tauri::Size>);
    let _ = window.set_size(tauri::Size::Logical(tauri::LogicalSize::new(
        f64::from(geom.inner_width),
        f64::from(geom.inner_height),
    )));
    if geom.set_window_pos {
        let _ = window.set_position(tauri::Position::Logical(tauri::LogicalPosition::new(
            f64::from(geom.window_pos_x),
            f64::from(geom.window_pos_y),
        )));
    }
    let _ = window.set_resizable(geom.sizable_window);
    let _ = window.set_maximizable(geom.sizable_window);
    if geom.sizable_window && geom.window_maximized {
        let _ = window.maximize();
    }
}

fn sync_batch_title(window: &Window, events: &[emuera_console::FrontendEvent]) {
    if let Some(title) = events.iter().rev().find_map(|ev| match ev {
        emuera_console::FrontendEvent::SetTitle(title) => Some(title),
        _ => None,
    }) {
        let _ = window.set_title(title);
    }
}

#[tauri::command(rename_all = "snake_case")]
pub async fn minimize_window(window: Window) -> SessionResult<()> {
    window.minimize().map_err(|e| e.to_string())
}

#[tauri::command(rename_all = "snake_case")]
pub async fn pick_game_dir(app: AppHandle) -> SessionResult<Option<PathBuf>> {
    let (send, receive) = std::sync::mpsc::sync_channel(1);
    app.dialog().file().pick_folder(move |folder| { let _ = send.send(folder); });
    let folder = tauri::async_runtime::spawn_blocking(move || receive.recv().ok().flatten())
        .await.map_err(|error| error.to_string())?;
    folder.map(|path| path.into_path().map_err(|error| error.to_string())).transpose()
}

#[tauri::command(rename_all = "snake_case")]
pub async fn get_session_state(window: Window, host: State<'_, SessionHost>) -> SessionResult<SessionSnapshot> {
    let (snap, seq, geom) = host.call(move |s| Ok((s.get_session_state(), s.load_seq(), s.window_geometry())))?;
    if let Some(geom) = geom
        && host.applied_window_seq.swap(seq, Ordering::SeqCst) != seq
    {
        apply_window_geometry(&window, &geom);
    }
    Ok(snap)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn load_game(window: Window, host: State<'_, SessionHost>, game_dir: PathBuf, save_dir: Option<PathBuf>, debug_mode: Option<bool>) -> SessionResult<SessionSnapshot> {
    let startup_debug = host.startup_debug;
    let (snap, seq, geom) = host.call(move |s| {
        let snap = s.load_game(game_dir, save_dir, debug_mode.unwrap_or(startup_debug));
        Ok((snap, s.load_seq(), s.window_geometry()))
    })?;
    if let Some(geom) = geom {
        host.applied_window_seq.store(seq, Ordering::SeqCst);
        apply_window_geometry(&window, &geom);
    }
    Ok(snap)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn submit_text_input(window: Window, host: State<'_, SessionHost>, text: String, mes_skip: Option<bool>, by_mouse: Option<bool>) -> SessionResult<StepBatch> {
    let batch = host.call(move |s| Ok(s.submit_text_input(text, mes_skip.unwrap_or_default(), by_mouse.unwrap_or_default())))?;
    sync_batch_title(&window, &batch.events);
    Ok(batch)
}

#[allow(clippy::too_many_arguments)]
#[tauri::command(rename_all = "snake_case")]
pub async fn submit_primitive_input(
    window: Window,
    host: State<'_, SessionHost>,
    kind: i64,
    key_or_button: i64,
    modifiers: Option<i64>,
    x: Option<i64>,
    y: Option<i64>,
) -> SessionResult<StepBatch> {
    let batch = host.call(move |s| Ok(s.submit_primitive_input(kind, key_or_button, modifiers, x, y)))?;
    sync_batch_title(&window, &batch.events);
    Ok(batch)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn submit_timeout(window: Window, host: State<'_, SessionHost>, request_id: u64) -> SessionResult<StepBatch> {
    let batch = host.call(move |s| Ok(s.submit_timeout(request_id)))?;
    sync_batch_title(&window, &batch.events);
    Ok(batch)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn continue_run(window: Window, host: State<'_, SessionHost>) -> SessionResult<StepBatch> {
    let batch = host.call(move |s| Ok(s.continue_run()))?;
    sync_batch_title(&window, &batch.events);
    Ok(batch)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn goto_title(window: Window, host: State<'_, SessionHost>) -> SessionResult<SessionSnapshot> {
    let snap = host.call(move |s| Ok(s.goto_title()))?;
    if snap.loaded {
        let _ = window.set_title(&snap.title);
    }
    Ok(snap)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn reboot_game(window: Window, host: State<'_, SessionHost>) -> SessionResult<SessionSnapshot> {
    let (snap, seq, geom) = host.call(move |s| {
        let snap = s.reboot_game();
        Ok((snap, s.load_seq(), s.window_geometry()))
    })?;
    if let Some(geom) = geom {
        host.applied_window_seq.store(seq, Ordering::SeqCst);
        apply_window_geometry(&window, &geom);
    }
    Ok(snap)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn reload_erb(window: Window, host: State<'_, SessionHost>) -> SessionResult<SessionSnapshot> {
    let (snap, seq, geom) = host.call(move |s| {
        let snap = s.reload_erb();
        Ok((snap, s.load_seq(), s.window_geometry()))
    })?;
    if let Some(geom) = geom {
        host.applied_window_seq.store(seq, Ordering::SeqCst);
        apply_window_geometry(&window, &geom);
    }
    Ok(snap)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn get_config(host: State<'_, SessionHost>) -> SessionResult<ConfigState> {
    host.call(move |s| Ok(s.get_config()))
}

#[tauri::command(rename_all = "snake_case")]
pub async fn get_macros(host: State<'_, SessionHost>) -> SessionResult<MacroState> {
    host.call(move |s| Ok(s.get_macros()))
}

#[tauri::command(rename_all = "snake_case")]
pub async fn get_plain_log(host: State<'_, SessionHost>) -> SessionResult<String> {
    host.call(move |s| Ok(s.get_plain_log()))
}

#[tauri::command(rename_all = "snake_case")]
pub async fn save_config(window: Window, host: State<'_, SessionHost>, config: Config, reboot: bool) -> SessionResult<SessionSnapshot> {
    let (prev_geom, snap, seq, new_geom) = host.call(move |s| {
        let prev_geom = s.window_geometry();
        let snap = s.save_config(config, reboot)?;
        Ok((prev_geom, snap, s.load_seq(), s.window_geometry()))
    })?;
    if let Some(geom) = new_geom {
        let _ = window.set_title(&geom.title);
        if reboot || prev_geom.as_ref().is_none_or(|p| !p.same_frame(&geom)) {
            host.applied_window_seq.store(seq, Ordering::SeqCst);
            apply_window_geometry(&window, &geom);
        }
    }
    Ok(snap)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn set_macro(host: State<'_, SessionHost>, group: usize, fkey: usize, text: String) -> SessionResult<MacroState> {
    host.call(move |s| s.set_macro(group, fkey, &text))
}

#[tauri::command(rename_all = "snake_case")]
pub async fn output_log(host: State<'_, SessionHost>, hide_info: Option<bool>) -> SessionResult<SavedLog> {
    host.call(move |s| s.output_log(hide_info.unwrap_or_default()))
}

#[tauri::command(rename_all = "snake_case")]
pub async fn get_debug_state(host: State<'_, SessionHost>, watch_exprs: Vec<String>) -> SessionResult<DebugState> {
    host.call(move |s| Ok(s.get_debug_state(watch_exprs)))
}

#[tauri::command(rename_all = "snake_case")]
pub async fn run_debug_command(host: State<'_, SessionHost>, command: String, output_debug_console: bool) -> SessionResult<DebugResponse> {
    host.call(move |s| Ok(s.run_debug_command(&command, output_debug_console)))
}

#[tauri::command(rename_all = "snake_case")]
pub async fn load_watch_list(host: State<'_, SessionHost>) -> SessionResult<Vec<String>> {
    host.call(move |s| s.load_watch_list())
}

#[tauri::command(rename_all = "snake_case")]
pub async fn save_watch_list(host: State<'_, SessionHost>, exprs: Vec<String>) -> SessionResult<()> {
    host.call(move |s| s.save_watch_list(&exprs))
}

#[allow(clippy::too_many_arguments)]
#[tauri::command(rename_all = "snake_case")]
pub async fn update_host_input(host: State<'_, SessionHost>, mouse_x: Option<i32>, mouse_y: Option<i32>, client_width: Option<i32>, client_height: Option<i32>, is_active: Option<bool>, vk: Option<i32>, key_down: Option<bool>, mes_skip: Option<bool>) -> SessionResult<HostState> {
    host.call(move |s| Ok(s.update_host_input(HostInput { mouse_x, mouse_y, client_width, client_height, is_active, vk, key_down, mes_skip })))
}
