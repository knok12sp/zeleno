mod a2s;
mod commands;
mod dzsa;
mod model;
mod paths;
mod steam;
mod validate;
mod workshop;

use std::time::Duration;

pub fn run() {
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(25))
        .connect_timeout(Duration::from_secs(10))
        .user_agent(concat!("Zeleno/", env!("CARGO_PKG_VERSION")))
        .build()
        .expect("failed to build HTTP client");

    tauri::Builder::default()
        .manage(commands::AppState { client })
        .invoke_handler(tauri::generate_handler![
            commands::get_settings,
            commands::save_settings,
            commands::detect_environment,
            commands::fetch_servers,
            commands::query_server,
            commands::join_server,
            commands::open_mod_page,
            commands::open_mod_pages,
            commands::subscribe_mods,
            commands::mod_statuses,
            commands::open_folder,
        ])
        .run(tauri::generate_context!())
        .expect("error while running Zeleno");
}
