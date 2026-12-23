mod accounts;
mod app_update;
mod backups;
mod bedrock;
mod bedrock_game;
mod cache;
mod crash;
mod curseforge;
mod data_root;
mod discord;
mod news;
mod drop;
mod elyby;
mod microsoft;
mod my_settings;
mod offline_skins;
mod forge;
mod imports;
mod instances;
mod java;
mod launch;
mod log4j;
mod playit;
mod manual;
mod minecraft;
mod modrinth;
mod packs;
mod perf;
mod settings;
mod server_mods;
mod share;
mod skins;
mod snapshot;
mod updates;
mod worlds;


/// Root folder for launcher data (assets/, libraries/, versions/, runtimes/, settings.json).
/// By default %APPDATA%\com.merkava.launcher on Windows; see data_root.rs.
#[tauri::command]
fn get_data_dir(app: tauri::AppHandle) -> String {
    data_root::dir(&app).to_string_lossy().into_owned()
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .manage(app_update::PendingUpdate::default())
        .setup(|app| {
            app_update::clean_up_old_exe();
            // The data folder is worked out first, so the window's own storage (skins, themes)
            // can live in it too when it's portable or custom
            data_root::init(app.handle());
            let config = app.config().app.windows.first().cloned().ok_or("No window in tauri.conf.json")?;
            let mut window = tauri::WebviewWindowBuilder::from_config(app.handle(), &config)?;
            if let Some(dir) = data_root::webview_dir(app.handle()) {
                window = window.data_directory(dir);
            }
            window.build()?;
            discord::init(app.handle());
            Ok(())
        })
        .manage(java::JavaState::new())
        .manage(instances::InstanceStore::default())
        .manage(launch::LaunchState::default())
        .invoke_handler(tauri::generate_handler![
            get_data_dir,
            data_root::data_location,
            data_root::data_move,
            data_root::data_take_web_storage,
            data_root::app_restart,
            news::news_java,
            news::news_article,
            news::news_article_link,
            app_update::app_update_kind,
            app_update::app_update_check,
            app_update::app_update_install,
            accounts::accounts_list,
            accounts::account_add_offline,
            elyby::account_add_elyby_browser,
            microsoft::account_add_microsoft_start,
            microsoft::account_add_microsoft_poll,
            microsoft::account_add_microsoft_browser,
            manual::manual_files_check,
            manual::manual_files_dismiss,
            microsoft::account_microsoft_browser_reopen,
            microsoft::account_microsoft_browser_cancel,
            microsoft::microsoft_wardrobe,
            microsoft::microsoft_upload_skin,
            microsoft::microsoft_set_cape,
            accounts::account_remove,
            accounts::account_set_active,
            settings::settings_get,
            settings::settings_set_instances_dir,
            settings::settings_set_java_defaults,
            settings::settings_set_game,
            share::instance_export,
            share::instance_export_zip,
            share::mods_check,
            my_settings::my_settings_info,
            my_settings::my_settings_save,
            my_settings::my_settings_set,
            my_settings::my_settings_apply,
            my_settings::my_settings_clear,
            instances::instance_duplicate,
            instances::instance_make_server,
            server_mods::server_mod_sides,
            server_mods::server_mods_reviewed,
            instances::instance_move,
            cache::cache_load,
            cache::cache_save,
            cache::cache_size,
            cache::cache_clear,
            snapshot::mods_undo_info,
            snapshot::mods_undo,
            crash::crash_diagnose,
            instances::instance_import,
            imports::import_scan,
            imports::import_scan_folder,
            imports::modpack_file_info,
            imports::modpack_install_file,
            drop::instance_add_files,
            drop::classify_drop,
            perf::perf_mods_plan,
            settings::validate_folder,
            java::java_list,
            java::java_required,
            java::java_install,
            java::java_remove,
            java::java_ensure,
            instances::instances_list,
            instances::instance_create,
            instances::instance_update,
            instances::instance_delete,
            instances::instance_get,
            instances::server_properties,
            instances::server_properties_save,
            bedrock::bedrock_versions,
            bedrock::bedrock_packs,
            bedrock::bedrock_pack_import,
            bedrock::bedrock_pack_enable,
            bedrock::bedrock_pack_remove,
            bedrock_game::bedrock_game_versions,
            bedrock_game::bedrock_game_status,
            backups::backup_create,
            backups::backup_restore,
            backups::backup_delete,
            backups::backup_usage,
            launch::instance_launch,
            launch::instance_stop,
            launch::server_command,
            launch::instance_log,
            launch::instances_running,
            launch::minecraft_versions,
            launch::loader_versions,
            modrinth::modrinth_search,
            modrinth::modrinth_versions,
            modrinth::modrinth_project,
            modrinth::mods_meta,
            packs::packs_meta,
            modrinth::mod_install,
            modrinth::mod_set_enabled,
            modrinth::mod_remove,
            modrinth::mods_refresh,
            modrinth::modpack_install,
            curseforge::curseforge_search,
            curseforge::curseforge_versions,
            curseforge::curseforge_project,
            skins::skin_from_player,
            skins::skin_export_png,
            skins::minecraft_name_taken,
            offline_skins::offline_skin_get,
            offline_skins::offline_skin_set,
            curseforge::curseforge_mod_install,
            curseforge::curseforge_modpack_install,
            packs::packs_list,
            packs::pack_install,
            packs::pack_remove,
            modrinth::modrinth_categories,
            curseforge::curseforge_categories,
            updates::mods_check_updates,
            updates::mods_update,
            updates::mod_set_version,
            instances::instance_set_icon,
            instances::image_data_url,
            updates::packs_check_updates,
            updates::packs_update,
            updates::modpack_update,
            worlds::worlds_list,
            worlds::world_delete,
            worlds::world_import,
            worlds::world_install,
            playit::playit_link,
            playit::playit_link_reopen,
            playit::playit_link_cancel,
            playit::playit_unlink,
            playit::playit_state,
            playit::playit_apply,
        ])
        .build(tauri::generate_context!())
        .expect("error while running tauri application")
        .run(|_, event| {
            if let tauri::RunEvent::Exit = event {
                playit::shutdown();
            }
        });
}
