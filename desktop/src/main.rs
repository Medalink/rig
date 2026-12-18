#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
#![deny(unsafe_code)]

mod firmware;
mod layouts;
mod model;
mod photos;
mod scanner;
mod watcher;
#[allow(unsafe_code, reason = "Win32 APIs require pointer-based FFI")]
mod win32;

mod runtime_stats;
mod window_frame;

use std::sync::Mutex;

use fleet_updater::{FeedLayout, Track, UpdaterConfig};
use tauri::{AppHandle, Manager};
use tauri_plugin_updater::Update;

const UPDATE_BASE: &str = "RIG_UPDATE_BASE";
type Offer = Mutex<Option<Update>>;

#[tauri::command]
async fn check_update(app: AppHandle) -> Result<Option<(String, String)>, String> {
    let current = fleet_updater::version(&app);
    if !fleet_updater::enabled(&current, UPDATE_BASE) || !fleet_updater::is_active(app.config()) {
        return Err("Updates are off for this development build.".into());
    }
    if fleet_updater::pubkey(app.config()).is_none_or(|key| key.trim().is_empty()) {
        return Err("Configure the app’s public update key.".into());
    }
    let feed = app
        .config()
        .plugins
        .0
        .get("fleet-updater")
        .ok_or("Configure the app’s update feed.")?;
    let feed_base = feed["feedBase"].as_str().unwrap_or_default();
    if !feed_base.starts_with("https://") && fleet_updater::override_base(UPDATE_BASE).is_none() {
        return Err("Configure the app’s HTTPS update feed.".into());
    }
    let layout = match feed["layout"].as_str() {
        Some("directory") => FeedLayout::Directory,
        Some("github") => FeedLayout::GithubReleases {
            beta_channel: "beta-channel".into(),
        },
        _ => return Err("Choose the directory or github update layout.".into()),
    };
    let config = UpdaterConfig {
        base_env: UPDATE_BASE,
        feed_base: feed_base.to_owned(),
        layout,
        notes_drop_prefixes: &["Install:", "App commit:"],
    };
    let track = Track::resolve(None, &current);
    let found = fleet_updater::check(&app, &config, track, &current).await?;
    let offer = found
        .update
        .as_ref()
        .map(|update| (update.version.clone(), found.notes));
    *app.state::<Offer>().lock().map_err(|e| e.to_string())? = found.update;
    if found.version.is_none() {
        return Err("No update feed is available yet.".into());
    }
    if found.support.is_refused() && offer.is_none() {
        return Err("This build requires an update, but no newer version is available.".into());
    }
    Ok(offer)
}

#[tauri::command]
async fn install_update(app: AppHandle, version: String) -> Result<(), String> {
    let update = app
        .state::<Offer>()
        .lock()
        .map_err(|e| e.to_string())?
        .take_if(|update| update.version == version)
        .ok_or("Check for updates again before installing.")?;
    update
        .download_and_install(|_, _| {}, || {})
        .await
        .map_err(|e| e.to_string())?;
    window_frame::save_now(&app);
    app.restart();
}

fn main() -> tauri::Result<()> {
    let mut args = std::env::args_os().skip(1);
    if args.next().as_deref() == Some(std::ffi::OsStr::new("--dump-scan")) {
        let path = args
            .next()
            .ok_or_else(|| std::io::Error::other("Missing output path"))?;
        let mut snapshot = tauri::async_runtime::block_on(scanner::scan());
        if args.next().as_deref() == Some(std::ffi::OsStr::new("--lookup-photos")) {
            let client =
                photos::client().ok_or_else(|| std::io::Error::other("HTTPS unavailable"))?;
            for key in args.filter_map(|v| v.into_string().ok()) {
                let asset = snapshot
                    .photos
                    .get_mut(&key)
                    .ok_or_else(|| std::io::Error::other("Unknown photo key"))?;
                if asset.status == model::PhotoStatus::Missing
                    && let Some((bytes, url)) =
                        tauri::async_runtime::block_on(photos::lookup(&client, &key))
                {
                    *asset =
                        photos::store(&key, &bytes, Some(url)).map_err(std::io::Error::other)?;
                }
            }
        }
        let json = serde_json::to_vec_pretty(&snapshot).map_err(std::io::Error::other)?;
        std::fs::write(path, json)?;
        return Ok(());
    }
    let context = tauri::generate_context!();
    let mut builder = tauri::Builder::default();
    if fleet_updater::is_active(context.config()) {
        builder = builder.plugin(tauri_plugin_updater::Builder::new().build());
    }
    builder
        .register_uri_scheme_protocol("rig-photo", |_, request| {
            photos::serve(request.uri().path())
        })
        .manage(watcher::Live::new(tauri::async_runtime::block_on(
            scanner::scan(),
        )))
        .manage(Offer::default())
        .manage(runtime_stats::RuntimeMeter::for_current_process())
        .setup(|app| {
            window_frame::setup(app);
            watcher::start(app.handle().clone())?;
            Ok(())
        })
        .on_window_event(window_frame::on_window_event)
        .invoke_handler(tauri::generate_handler![
            check_update,
            install_update,
            runtime_stats::runtime_stats,
            watcher::get_snapshot,
            watcher::rescan_hardware,
            watcher::lookup_photos,
            watcher::refresh_part_photo,
            watcher::set_custom_photo,
            watcher::save_board_layout,
            watcher::reset_board_layout,
            watcher::clear_photo_cache
        ])
        .run(context)
}
