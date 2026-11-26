mod commands;
pub mod session;

use commands::*;
use session::{StartupArgs, handle_emuera_asset_request};
use tauri::{Manager, http::Response};

pub fn run() {
    let args = StartupArgs::parse(std::env::args_os());
    tauri::Builder::default()
        .manage(SessionHost::new(args))
        .plugin(tauri_plugin_dialog::init())
        .register_asynchronous_uri_scheme_protocol("emuera", |ctx, request, responder| {
            let path = request.uri().path().to_owned();
            ctx.app_handle().state::<SessionHost>().call_async(
                move |session| {
                    let now_ms = session.process_mut().map(|process| process.now_ms()).unwrap_or_default();
                    Ok(handle_emuera_asset_request(session, &path, now_ms))
                },
                move |asset| {
                    let (status, content_type, cache_control, body) = match asset {
                        Ok(asset) => (asset.status, asset.content_type, asset.cache_control, asset.body),
                        Err(error) => (503, "text/plain", "no-store", error.into_bytes()),
                    };
                    if let Ok(resp) = Response::builder()
                        .status(status)
                        .header("Content-Type", content_type)
                        .header("Cache-Control", cache_control)
                        .body(body)
                    {
                        responder.respond(resp);
                    }
                },
            );
        })
        .invoke_handler(tauri::generate_handler![
            minimize_window,
            pick_game_dir,
            get_session_state,
            load_game,
            submit_text_input,
            submit_primitive_input,
            submit_timeout,
            continue_run,
            goto_title,
            reboot_game,
            reload_erb,
            get_config,
            get_macros,
            get_plain_log,
            save_config,
            set_macro,
            output_log,
            get_debug_state,
            run_debug_command,
            load_watch_list,
            save_watch_list,
            update_host_input,
        ])
        .run(tauri::generate_context!())
        .expect("failed to run Emuera");
}
