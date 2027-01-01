//! Entry point of the Mentalibra app (desktop and Android).

use mentalibra_update::app_build_provider::AppBuildProvider;
use serde::Serialize;

use crate::update_system::BuiltApp;

mod ai_spike;
#[cfg(target_os = "android")]
mod android_bridge;
mod android_context;
mod autostart_system;
mod background;
#[cfg(target_os = "android")]
mod background_backups;
#[cfg(target_os = "android")]
mod background_reminders;
#[cfg(target_os = "android")]
mod background_sync;
#[cfg(target_os = "android")]
mod background_updates;
#[cfg(target_os = "android")]
mod background_wake;
mod backup;
mod backup_folder_system;
mod birthdays;
mod calendar;
mod device_system;
mod feeds;
mod household;
mod interactors;
mod lists;
mod pairing;
mod print_dialog;
mod private;
mod recovery;
mod reminder_system;
mod responsibilities;
mod routines;
mod runs;
mod scan_spike;
mod settings;
mod setup;
mod sizes;
mod sync;
mod sync_spike;
mod tasks;
mod today;
#[cfg(windows)]
mod tray;
mod update_system;
mod updates;
mod vault;
mod wake;
mod wake_system;
mod week_plan;

/// Basic information for the UI.
#[derive(Debug, Serialize)]
struct AppInfo {
    version: String,
    core_version: &'static str,
}

#[tauri::command]
fn app_info() -> AppInfo {
    AppInfo {
        version: BuiltApp.read_build().version,
        core_version: mentalibra_core::VERSION,
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    // Before anything reads a household, so that nothing is interrupted.
    #[cfg(windows)]
    update_system::finish_at_start();
    #[cfg_attr(not(windows), expect(unused_mut))]
    let mut context = tauri::generate_context!();
    // Windows started it at sign-in: nobody asked for a window.
    #[cfg(windows)]
    if tray::is_hidden_start() {
        for window in &mut context.config_mut().app.windows {
            window.visible = false;
        }
    }
    let builder = tauri::Builder::default();
    // The first plugin: a second start ends here, before it opens a household.
    // Two apps would overwrite each other's files.
    #[cfg(windows)]
    let builder = builder
        .plugin(tauri_plugin_single_instance::init(|app, _, _| {
            tray::open_window(app);
        }))
        .plugin(
            tauri_plugin_autostart::Builder::new()
                .arg(tray::HIDDEN)
                .build(),
        )
        .on_window_event(tray::on_window_event);
    builder
        // Local notifications: AlarmManager on Android (no Google services),
        // toast notifications on Windows. Spike #3.
        .plugin(tauri_plugin_notification::init())
        // Links from notes, in the browser. The page asks first, so a tap
        // alone opens nothing.
        .plugin(
            tauri_plugin_opener::Builder::new()
                .open_js_links_on_click(false)
                .build(),
        )
        .manage(ai_spike::AiState::default())
        .manage(scan_spike::ScanState::default())
        .manage(sync_spike::SpikeState::default())
        .manage(interactors::SharedInteractors::default())
        .setup(|app| {
            // Android starts this itself, see `UpdateWorker.kt`.
            #[cfg(desktop)]
            update_system::look_in_background(app.handle());
            #[cfg(windows)]
            {
                tray::set_up(app)?;
                device_system::listen_for_wake_up();
            }
            #[cfg(mobile)]
            let _ = app;
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            app_info,
            ai_spike::ai_spike_info,
            ai_spike::ai_spike_download,
            ai_spike::ai_spike_llm,
            ai_spike::ai_spike_stt,
            background::request_job,
            background::show_background_work,
            feeds::preview_feed,
            feeds::remove_feed,
            feeds::save_feed,
            feeds::show_feeds,
            backup::back_up_now,
            backup::choose_backup_folder,
            backup::close_backup,
            backup::dismiss_backup_notice,
            backup::create_personal_sheet,
            backup::verify_personal_sheet,
            backup::open_backup,
            backup::open_private_part,
            backup::recover_private_entries,
            backup::restore_household,
            backup::show_backup_status,
            household::add_cared_for_person,
            household::edit_cared_for_person,
            household::merge_members,
            household::show_household,
            pairing::agree_to_offer,
            pairing::confirm_join,
            pairing::cancel_joining,
            pairing::accept_join_approval,
            pairing::finish_joining,
            pairing::invite_own_device,
            pairing::invite_former_member,
            pairing::invite_person,
            pairing::join_with_code,
            pairing::reject_join,
            pairing::show_devices,
            pairing::remove_devices,
            pairing::show_disputed_removals,
            pairing::decide_removals,
            private::lock_private_area,
            private::open_private_area,
            recovery::advise_new_sheet,
            recovery::cancel_restoring,
            recovery::create_recovery_sheet,
            recovery::dismiss_recovery_notices,
            recovery::restore_family_area,
            recovery::show_recovery_notices,
            recovery::verify_test_line,
            scan_spike::scan_spike_benchmark,
            scan_spike::scan_spike_detect,
            settings::allow_notifications,
            settings::save_autostart,
            settings::show_background_settings,
            #[cfg(windows)]
            tray::tell_about_tray,
            settings::save_reminder_settings,
            settings::schedule_test_reminder,
            settings::show_reminder_settings,
            setup::create_household,
            setup::start_app,
            setup::unlock_app,
            sync::list_sync_notices,
            sync_spike::sync_spike_status,
            sync_spike::sync_spike_set_entry,
            sync_spike::sync_spike_sync,
            lists::show_lists,
            lists::show_list,
            lists::show_shopping,
            lists::create_list,
            lists::rename_list,
            lists::delete_list,
            lists::restore_list,
            lists::add_list_item,
            lists::edit_list_item,
            lists::check_off_list_item,
            lists::uncheck_list_item,
            lists::remove_list_item,
            lists::turn_item_into_task,
            lists::reset_list,
            lists::undo_list_reset,
            lists::copy_list,
            responsibilities::show_responsibilities,
            responsibilities::show_responsibility,
            responsibilities::create_responsibility,
            responsibilities::edit_responsibility,
            responsibilities::delete_responsibility,
            responsibilities::restore_responsibility,
            responsibilities::agree_on_relief,
            responsibilities::hand_over_responsibility,
            responsibilities::answer_offer,
            responsibilities::withdraw_offer,
            routines::show_routines,
            routines::preview_routine,
            routines::create_routine,
            routines::edit_routine,
            routines::delete_routine,
            routines::restore_routine,
            routines::decline_suggestion,
            birthdays::show_birthday_candidates,
            birthdays::add_birthdays,
            sizes::show_sizes,
            sizes::save_size,
            sizes::remove_size,
            week_plan::show_week_plan,
            week_plan::choose_symbol,
            week_plan::print_week_plan,
            runs::show_run,
            runs::start_step,
            runs::undo_step,
            runs::extend_step,
            runs::finish_run,
            runs::skip_run,
            calendar::create_event,
            calendar::delete_event,
            calendar::delete_event_day,
            calendar::delete_event_rest,
            calendar::edit_event,
            calendar::edit_event_day,
            calendar::edit_event_rest,
            calendar::restore_event,
            calendar::restore_event_day,
            calendar::restore_event_rest,
            calendar::show_calendar,
            calendar::show_deleted_events,
            tasks::complete_task,
            tasks::answer_task,
            tasks::choose_answer,
            tasks::create_task,
            tasks::delete_task,
            tasks::reopen_task,
            tasks::answer_task_offer,
            tasks::assign_task,
            tasks::edit_task,
            tasks::restore_task,
            tasks::show_tasks,
            tasks::postpone_task,
            tasks::suggest_season_date,
            tasks::withdraw_task_offer,
            today::show_today,
            updates::check_for_updates,
            updates::install_update,
            updates::save_update_preferences,
            updates::show_update_status,
            vault::lock_vault,
            vault::open_vault,
            vault::set_up_vault,
            vault::vault_status,
            wake::show_wake_settings,
            wake::choose_wake_method,
            wake::open_wake_app_store
        ])
        .run(context)
        .expect("failed to start the Mentalibra app");
}
