//! Crate root: module tree, the specta builder (typed IPC + events), and
//! the Tauri app wiring. All command handlers live under `commands/`,
//! grouped by domain; domain logic lives in the modules they call into.

// `mcp::tools_list` is one `json!` literal holding every tool definition;
// each tool added deepens the macro's recursion, and the default 128 ran out
// with the flow tools.
#![recursion_limit = "256"]

// The page scripts' shared rules (`seen_js!`, `content_box_js!`): first, so
// every module after it can build a script around them.
#[macro_use]
mod js_rules;

pub mod ado;
pub mod ado_git;
pub mod ado_share;
pub mod ado_testplan;
pub mod activity_log;
pub mod assistant_activity;
pub mod upload_journal;
pub mod applog;
pub mod autorun;
pub mod branchcheck;
pub mod browser;
pub mod bugreport;
pub mod ai_bridge;
pub mod ai_tools;
pub mod dev_identity;
pub mod allow_record;
pub mod api_templates;
pub mod app_settings;
pub mod experimental;
pub mod assigned_watch;
pub mod db;
pub mod db_defaults;
pub mod environments;
pub mod seeder;
pub mod audio;
pub mod auth;
pub mod backup;
pub mod cache;
pub mod case_format;
mod case_events;
pub mod case_markdown;
pub mod commands;
pub mod crystal;
pub mod events;
pub mod extras;
pub mod modules;
pub mod simple_mode;
pub mod simple_view;
pub mod claude_cli;
pub mod skill_finder;
pub mod skill_folders;
pub mod skills;
pub mod slash_commands;
pub mod filewatch;
pub mod fs_safe;
pub mod guide;
pub mod help;
pub mod html_escape;
pub mod import_parser;
pub mod intake;
pub mod markdown;
pub mod mcp;
pub mod mcp_relay;
pub mod mcp_session;
pub mod model;
pub mod note_server;
pub mod optimize;
pub mod pipelines;
pub mod pw_export;
pub mod pw_repo;
pub mod report;
pub mod run_order;
pub mod saved_session;
pub mod spec_pane;
pub mod speccov;
pub mod state;
pub mod step_attachments;
pub mod steps_xml;
pub mod test_map;
pub mod test_files;
pub mod transform;
pub mod tray;
pub mod updater;
pub mod webtheme;
pub mod workspace;
pub mod work_board;
pub mod writing_style;

use std::sync::Mutex;
use tauri_specta::{collect_commands, collect_events, Builder};

pub use state::SubmitCancel;

pub fn specta_builder() -> Builder<tauri::Wry> {
    use commands::{
        ai_bridge, ai_tools, api_templates, app_settings, auth, autorun, autorun_publish, autorun_record,
        autorun_check_signin, autorun_divergence, autorun_record_signin, autorun_signin_proposal, autorun_waiting, autorun_replay, autorun_setup, autorun_slots, assistant_activity, board, bugs, cases, crystal, discovery, env_copy, environments, guide, misc, modules, prs, pw_export, pw_new_handover, pw_new_repo, pw_repo, pw_rules, queue, run_order, runs, seeder, skill_answers, skill_ask, skill_finder, skill_folders, skill_history, skill_previews, skill_workspace, skills,
        test_files, testplan, upload_journal, workspace, writing_style,
    };
    Builder::<tauri::Wry>::new()
        .events(collect_events![
            events::SubmitProgress,
            events::UploadEnded,
            events::SuiteScanProgress,
            audio::AudioSpectrum,
            events::CaseNoteSaved,
            events::PlanCreated,
            events::SuiteNotCreated,
            events::RunOrderNotSaved,
            events::WatchedFileChanged,
            events::WatchesStopped,
            events::DraftCommentSaved,
            events::DraftGeneralCommentSaved,
            events::WorkAssigned,
            events::IntakeOutputPath,
            events::UpdateProgress,
            events::SlowdownRequested,
            events::ReplayProgress,
            events::AutorunReplayProgress,
            events::AutorunSessionChanged,
            events::AutorunDiscoveryChanged,
            events::AutorunAgentsChanged,
            events::AssistantActivityChanged,
            events::AutorunResetNeeded,
            events::AutorunNetworkWait,
            events::RecordingEvent,
            events::ApiTemplatesChanged,
            events::CrystalReportChanged,
            events::AutorunScriptsChanged,
            events::SkillWorkspaceChanged,
            events::SkillAskChanged,
            events::SkillPublishProgress,
            events::SkillPageChanged,
            events::AutorunDataChanged,
            events::AutorunEnvironmentChanged,
            events::AutorunCleanupProgress,
            events::GuideProgress,
            events::PwOutput,
            events::PwDone
        ])
        .commands(collect_commands![
            misc::ping,
            misc::prepare_bug_report,
            auth::auth_status,
            auth::resume_session,
            auth::sign_in,
            auth::sign_out,
            discovery::list_projects,
            discovery::list_orgs,
            discovery::search_pbis,
            discovery::search_pbis_all,
            discovery::search_wiki_pages,
            discovery::projects_with_autorun_files,
            cases::pbi_test_cases,
            queue::parse_import_file,
            upload_journal::upload_journal_read,
            upload_journal::upload_journal_clear,
            upload_journal::upload_journal_list,
            queue::file_stamp,
            queue::watch_file,
            queue::unwatch_file,
            queue::unwatch_all_files,
            queue::submit_queue,
            queue::reconcile_upload,
            queue::claim_created_step_files,
            testplan::ensure_pbi_suite,
            runs::list_test_points,
            runs::result_failure_detail,
            runs::start_test_run,
            runs::record_result,
            runs::reset_test_points,
            runs::finish_test_run,
            board::fetch_board,
            board::fetch_board_all,
            board::board_assignees,
            board::move_board_item,
            board::work_item_history,
            misc::audio_capture_start,
            misc::audio_capture_stop,
            misc::check_update,
            misc::set_ado_rate_level,
            misc::app_logs,
            misc::log_ui,
            misc::app_log_dir,
            misc::open_app_log_dir,
            crystal::crystal_current,
            crystal::crystal_preview_pdf,
            crystal::crystal_open_in_designer,
            crystal::crystal_open_file,
            crystal::crystal_parameters,
            crystal::crystal_draw,
            crystal::crystal_find,
            crystal::crystal_replace,
            misc::open_activity_log_dir,
            misc::apply_update,
            misc::watch_assigned_work,
            misc::watch_assigned_work_all,
            misc::export_app_backup,
            misc::import_app_backup,
            misc::preview_app_backup,
            misc::dev_probe_boards_suite,
            cases::list_test_case_fields,
            cases::check_field_rules,
            cases::pbi_test_cases_full,
            cases::suite_test_cases_full,
            cases::update_test_case,
            cases::describe_step_files,
            queue::export_queue_json,
            testplan::list_plans_with_suites,
            runs::get_result_detail,
            bugs::bug_fields,
            bugs::file_bug,
            bugs::attach_case_video,
            board::list_teams,
            board::list_team_members,
            board::work_item_detail,
            board::update_work_item,
            board::activity_values,
            board::work_item_type_states,
            board::work_item_comments,
            board::add_comment,
            board::update_comment,
            board::connected_user,
            board::recent_mentions,
            board::recent_mentions_all,
            board::avatar_b64,
            board::comment_images,
            board::create_work_item,
            discovery::classification_paths,
            discovery::classification_paths_all,
            queue::share_queue,
            queue::fetch_shared_queue,
            queue::materialize_shared_draft,
            ai_tools::db_databases,
            ai_tools::db_write_verdicts,
            ai_tools::db_check_write,
            ai_tools::db_add_custom,
            ai_tools::db_rename_custom,
            ai_tools::db_remove_custom,
            ai_tools::save_db_credentials,
            ai_tools::test_db_connection,
            ai_tools::reset_db_credentials,
            ai_tools::forget_db_credentials,
            ai_tools::db_forget_login,
            ai_tools::import_legacy_db_connection,
            environments::env_list,
            environments::env_save,
            environments::env_remove,
            environments::env_set_active,
            commands::unsaved_work::set_unsaved_work,
            env_copy::env_copy_choices,
            env_copy::env_copy_autorun,
            env_copy::auto_run_copy_case_plan,
            env_copy::auto_run_copy_case,
            env_copy::auto_run_copy_case_from_plan,
            env_copy::auto_run_copy_case_from,
            env_copy::auto_run_import_folder_plan,
            env_copy::auto_run_import_folder,
            environments::env_set_default_password,
            environments::env_clear_default_password,
            environments::env_set_seeder_key,
            environments::env_clear_seeder_key,
            seeder::seeder_test_connection,
            seeder::seeder_trace,
            seeder::seeder_find_leftovers,
            seeder::seeder_delete_cycle,
            environments::env_set_reset_expired_passwords,
            environments::env_proposals,
            environments::env_dismiss_proposals,
            environments::env_add_proposals,
            environments::env_fill_proposal_passwords,
            environments::env_fill_account_passwords,
            environments::env_list_db_logins,
            environments::env_add_db_logins,
            environments::env_fill_db_change,
            autorun::auto_run_open_browser,
            autorun::auto_run_close_browser,
            autorun::auto_run_discovery_active,
            autorun::auto_run_migration_note,
            autorun::auto_run_load_map,
            autorun::auto_run_load_mapping_summary,
            autorun::auto_run_forget_map_area,
            autorun::auto_run_reset_map,
            autorun::auto_run_load_components,
            autorun::auto_run_remove_component,
            autorun::auto_run_reset_components,
            autorun::auto_run_end_discovery,
            autorun::auto_run_release_browser,
            autorun_slots::auto_run_agents,
            autorun_slots::auto_run_sign_in_trial,
            assistant_activity::auto_run_assistant_timeline,
            autorun_slots::auto_run_stop_agent,
            autorun_slots::auto_run_end_agent_discovery,
            autorun_slots::auto_run_release_agent,
            autorun::auto_run_replay_to_step,
            autorun::auto_run_stop_replay,
            autorun::auto_run_step,
            autorun::auto_run_check_preconditions,
            autorun_setup::auto_run_setup_view,
            autorun::auto_run_load_script,
            autorun::auto_run_load_scripts,
            autorun::auto_run_save_script,
            autorun::auto_run_case_changes,
            autorun::auto_run_case_old_words,
            autorun::auto_run_case_still_fits,
            autorun::auto_run_changed_cases,
            autorun::auto_run_clear_suspected_defect,
            autorun::auto_run_flaky_cases,
            autorun::auto_run_flaky_marks,
            autorun::auto_run_set_flaky,
            autorun::auto_run_record_bug,
            autorun_divergence::auto_run_load_divergences,
            autorun_divergence::auto_run_rule_divergence,
            autorun_divergence::auto_run_undo_divergence_ruling,
            autorun_divergence::auto_run_needs_ruling,
            autorun::auto_run_plan,
            autorun::auto_run_save_order,
            autorun::auto_run_clear_order,
            autorun::auto_run_import_scripts,
            autorun::auto_run_save_run,
            autorun::auto_run_list_runs,
            autorun::auto_run_load_run,
            autorun::auto_run_open_report,
            autorun::auto_run_open_download,
            autorun::auto_run_download_sizes,
            autorun::auto_run_new_id,
            autorun::auto_run_shot,
            autorun::auto_run_video_info,
            autorun::auto_run_video,
            autorun::auto_run_save_video,
            autorun::auto_run_recordings,
            autorun::auto_run_remove_recording,
            autorun::auto_run_list_accounts,
            autorun::auto_run_save_accounts,
            autorun::auto_run_load_recipe,
            autorun::auto_run_save_recipe,
            autorun::auto_run_load_quirks,
            autorun::auto_run_count_evidence,
            autorun::auto_run_add_quirk,
            autorun::auto_run_edit_quirk,
            autorun::auto_run_retire_quirk,
            autorun::auto_run_restore_quirk,
            autorun::auto_run_delete_quirk,
            autorun::auto_run_load_nav,
            autorun::auto_run_set_direct_urls,
            autorun::auto_run_set_save_words,
            autorun::auto_run_set_protected,
            autorun::auto_run_remove_module_path,
            autorun::auto_run_put_old_area_path_back,
            autorun::auto_run_sign_in,
            autorun::auto_run_forget_session,
            autorun::auto_run_clear_scripts,
            autorun::auto_run_clear_runs,
            autorun_replay::auto_run_replay,
            autorun_replay::auto_run_replay_cancel,
            autorun_replay::auto_run_answer_reset,
            autorun_replay::auto_run_waiting_reset,
            autorun_replay::auto_run_stop_network_wait,
            autorun_replay::auto_run_waiting_network,
            autorun_record::auto_run_record_start,
            autorun_record::auto_run_record_stop,
            autorun_record::auto_run_record_cancel,
            autorun_record::auto_run_recording_is_open,
            autorun_record::auto_run_try_module_path,
            autorun_check_signin::auto_run_check_sign_in,
            autorun_check_signin::auto_run_sign_in_checks,
            autorun::auto_run_accounts_version,
            autorun_check_signin::auto_run_cancel_check_sign_in,
            autorun_check_signin::auto_run_expiring_accounts,
            autorun_record_signin::auto_run_record_sign_in_start,
            autorun_record_signin::auto_run_record_sign_in_pick,
            autorun_record_signin::auto_run_record_sign_in_stop,
            autorun_record_signin::auto_run_record_sign_in_save,
            autorun_signin_proposal::auto_run_sign_in_proposal,
            autorun_signin_proposal::auto_run_approve_sign_in_proposal,
            autorun_signin_proposal::auto_run_reject_sign_in_proposal,
            autorun_waiting::auto_run_waiting_items,
            autorun_publish::auto_run_publish,
            discovery::list_project_tags,
            runs::result_screenshots,
            runs::result_attachments,
            runs::save_result_attachment,
            bugs::save_attachment_b64,
            queue::view_queue_html,
            queue::view_draft_html,
            queue::read_general_comment,
            queue::save_general_comment,
            queue::save_specs,
            queue::save_draft_comment,
            queue::save_draft_cases,
            queue::restore_draft_cases,
            queue::refresh_draft_html,
            queue::refresh_queue_html,
            cases::test_cases_by_ids,
            cases::test_case_field_values,
            cases::can_delete_test_cases,
            cases::delete_test_cases,
            cases::relink_test_cases,
            testplan::find_pbi_suite,
            testplan::list_suite_entries,
            testplan::reorder_suite_cases,
            testplan::create_static_suite,
            testplan::can_create_test_suites,
            testplan::add_cases_to_suite,
            runs::run_history,
            runs::view_execution_report,
            bugs::read_file_b64,
            bugs::open_snip,
            prs::list_repos,
            prs::pr_overview,
            prs::list_repos_all,
            prs::pr_overview_all,
            prs::my_completed_prs,
            prs::my_completed_prs_all,
            prs::board_pr_links_all,
            prs::repo_pull_requests,
            prs::board_pr_links,
            prs::pr_work_items,
            prs::pr_description,
            prs::pr_build_states,
            prs::pr_threads,
            prs::set_pr_thread_status,
            prs::pr_pipeline,
            prs::build_log,
            prs::pr_deployments,
            discovery::list_iterations,
            ai_bridge::bridge_status,
            ai_bridge::set_bridge_context,
            ai_bridge::clear_bridge_pbi,
            ai_tools::detect_ai_tools,
            ai_tools::register_ai_tool,
            ai_tools::set_db_auto_approve,
            ai_tools::unregister_ai_tool,
            ai_tools::retire_global_registrations,
            ai_tools::remove_legacy_db_server,
            workspace::copy_into_cases,
            run_order::get_run_order,
            run_order::save_run_order,
            misc::get_extras_unlocked,
            misc::set_extras_unlocked,
            misc::open_help,
            modules::modules_get,
            modules::modules_set,
            guide::guide_status,
            guide::guide_download,
            skills::skills_list_installed,
            skills::skills_list_available,
            skills::skills_install,
            skills::skills_update,
            skills::skills_remove,
            skills::skills_add_local,
            skill_ask::skill_ask_pending,
            skill_ask::skill_ask_answer,
            skill_workspace::skill_workspaces,
            skill_history::skill_history,
            skill_history::skill_workspace_clear,
            skill_history::skill_workspace_clear_check,
            skill_workspace::skill_workspace_status,
            skill_workspace::skill_workspace_file,
            skill_workspace::skill_upload,
            skill_workspace::skill_upload_target,
            skill_workspace::skill_design_cases,
            skill_workspace::skill_workspace_picture,
            skill_workspace::skill_journeys_layout,
            skill_workspace::skill_mindmap_view,
            skill_answers::skill_questions_read,
            skill_answers::skill_answers_preview,
            skill_answers::skill_answers_save,
            skill_previews::list_skill_previews,
            skill_previews::read_skill_preview,
            skill_previews::remove_skill_preview,
            skill_finder::skill_finder_list,
            skill_finder::skill_finder_install,
            skill_finder::skill_finder_install_profile,
            skill_finder::skill_finder_uninstall,
            app_settings::get_app_settings,
            skill_folders::skill_folders_add,
            skill_folders::skill_folders_remove,
            skill_folders::skill_folders_set_enabled,
            app_settings::set_close_to_tray,
            app_settings::set_assistant_env_switch,
            app_settings::set_experimental,
            app_settings::set_playwright_clone,
            pw_new_repo::choose_playwright_folder,
            pw_new_repo::set_playwright_shown,
            pw_new_repo::set_playwright_new_env,
            pw_new_repo::pw_new_environments,
            pw_new_repo::pw_new_overview,
            pw_new_repo::pw_new_coverage,
            pw_new_repo::pw_cleanup_command,
            pw_new_handover::pw_new_sync_states,
            pw_new_handover::pw_new_prepare,
            pw_new_handover::pw_new_open_handover,
            pw_rules::pw_rules_status,
            pw_export::pw_export_preview,
            pw_export::pw_export_save_map,
            pw_export::pw_export_write,
            pw_export::pw_export_env,
            pw_export::pw_set_export_env,
            pw_repo::pw_repo_structure,
            pw_repo::pw_repo_specs_status,
            pw_repo::pw_repo_create_folder,
            pw_repo::pw_repo_rename_folder_check,
            pw_repo::pw_repo_rename_folder,
            pw_repo::pw_repo_stop,
            pw_repo::pw_stop_ask,
            pw_repo::pw_repo_running,
            pw_repo::pw_list,
            pw_repo::pw_run,
            pw_repo::pw_preview,
            pw_repo::pw_reports,
            pw_repo::pw_open_report,
            pw_repo::pw_users_list,
            pw_repo::pw_users_refs,
            pw_repo::pw_users_password,
            pw_repo::pw_users_change,
            pw_repo::pw_sync_states,
            pw_repo::pw_handoff,
            pw_repo::pw_sync_update,
            pw_repo::pw_sync_add_new,
            app_settings::set_start_minimized,
            app_settings::get_autostart,
            app_settings::set_autostart,
            app_settings::set_beta_updates,
            app_settings::set_stay_signed_in,
            app_settings::set_autorun_highlight,
            app_settings::set_autorun_failed_video,
            app_settings::set_autorun_mode,
            app_settings::set_app_simple_mode,
            app_settings::set_switch_markers_migrated,
            app_settings::get_page_size,
            app_settings::set_page_size,
            app_settings::reset_page_size,
            app_settings::get_autorun_browsers,
            app_settings::set_autorun_browsers,
            writing_style::writing_style_get,
            writing_style::writing_style_save,
            writing_style::writing_style_read_file,
            api_templates::api_templates_overview,
            api_templates::api_templates_remove,
            api_templates::api_templates_remove_flow,
            api_templates::api_templates_open_flow,
            api_templates::api_templates_export,
            api_templates::api_templates_import,
            api_templates::api_fixtures_list,
            api_templates::api_fixture_run,
            api_templates::api_fixture_remove,
            api_templates::auto_run_cleanup_preview,
            api_templates::auto_run_cleanup_run,
            api_templates::auto_run_cleanup_stop,
            test_files::test_files_list,
            test_files::test_files_add,
            test_files::test_files_remove,
            test_files::test_files_open_folder
        ])
}

/// Bring the running app's window forward.
///
/// Order matters: a minimized or hidden window cannot take focus, so it is
/// restored and shown before `set_focus` has anything to focus. Each step
/// is best-effort - a window the user closed out from under us is not
/// worth failing over.
#[cfg(desktop)]
fn focus_main_window<R: tauri::Runtime>(app: &tauri::AppHandle<R>) {
    tray::show_main(app);
}

/// Step out of the install's `current\` directory before anything can
/// inherit it.
///
/// Velopack starts the app with cwd = `current\`. Every child started
/// without an explicit cwd - the browser behind "View in Browser" (the
/// opener plugin calls ShellExecute with no directory), Auto Test's Edge,
/// the `claude mcp add` shell, WebView2's own helpers - inherits that cwd,
/// and a process's cwd pins the directory against rename. Renaming
/// `current\` is the first thing Update.exe does when applying an update,
/// and it can only kill processes whose exe lives under the install root -
/// a browser's does not. On 2026-08-21 a 1.20.2 -> 1.20.5 update failed
/// three times over with "os error 32" because Edge, first opened from the
/// app that morning, was still sitting in `current\` hours later.
///
/// The temp dir is the one place guaranteed to exist, be writable, and
/// never be renamed by an installer. Best-effort: an app that cannot chdir
/// still runs - it just updates the way it did before.
pub fn leave_install_dir() {
    let _ = std::env::set_current_dir(std::env::temp_dir());
}

/// When `run()` began, for the startup timings in the log. A slow launch
/// is reported as "the window took ages", and these lines are what tell
/// WebView2's start-up apart from the page's own loading.
static LAUNCHED: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();

fn ms_since_launch() -> u128 {
    LAUNCHED.get().map_or(0, |t| t.elapsed().as_millis())
}

/// The start-up's parts and how long each took, for the "started" line.
struct SetupSteps {
    last: std::time::Instant,
    done: Vec<(&'static str, u128)>,
}

impl SetupSteps {
    fn new() -> Self {
        Self { last: std::time::Instant::now(), done: Vec::new() }
    }

    /// The part that just ended, timed from the previous mark.
    fn mark(&mut self, name: &'static str) {
        let now = std::time::Instant::now();
        self.done.push((name, now.duration_since(self.last).as_millis()));
        self.last = now;
    }

    /// "cache and settings 12 ms, Auto Test data 240 ms, ..."
    fn summary(&self) -> String {
        self.done.iter().map(|(n, ms)| format!("{n} {ms} ms")).collect::<Vec<_>>().join(", ")
    }
}

/// Auto Test's browsers go with the app (`close_autorun_browsers`). Bounded,
/// so a browser that will not die cannot hold the app's exit. A template
/// run still going keeps no browser from here on (`held::shut`): it would
/// outlive the app, with nothing left to close it.
fn close_autorun_on_exit() {
    api_templates::held::shut();
    tauri::async_runtime::block_on(async {
        let closing = commands::autorun::close_autorun_browsers();
        if tokio::time::timeout(std::time::Duration::from_secs(3), closing).await.is_err() {
            applog::warn("Auto Test's browsers were still closing when the app exited");
        }
    });
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    LAUNCHED.get_or_init(std::time::Instant::now);
    leave_install_dir();
    let builder = specta_builder();
    // A development build gets its own identifier - so its own data folders,
    // WebView2 profile and single-instance lock - and a marked window title,
    // before anything is built from the config (`dev_identity`).
    let mut context = tauri::generate_context!();
    dev_identity::apply(context.config_mut(), ai_tools::dev_build());
    #[allow(unused_mut)]
    let mut tauri_builder = tauri::Builder::default();

    // A second launch of the exe hands its arguments to the process that is
    // already running and then exits, so double-clicking the shortcut again
    // brings the app forward instead of starting a rival copy - which would
    // otherwise carry its own draft queue, its own file watches and its own
    // AI bridge port, and whichever copy the user typed into last would win.
    //
    // Registered before every other plugin: the second process is turned
    // away inside this plugin's setup, and anything registered ahead of it
    // would run in a process that is about to die.
    //
    // `--mcp` never reaches here (main() returns first), so an AI session
    // spawning the stdio proxy is not mistaken for a second window.
    #[cfg(desktop)]
    {
        tauri_builder = tauri_builder.plugin(tauri_plugin_single_instance::init(
            |app, _argv, _cwd| {
                applog::info("second launch refused - focusing the running window");
                focus_main_window(app);
            },
        ));
    }

    tauri_builder
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_clipboard_manager::init())
        .plugin(tauri_plugin_notification::init())
        // Start with Windows (Settings, off by default): a Run key entry
        // that launches the exe with --hidden, so it starts in the tray.
        // The exe path is Velopack's `current\` folder, which stays the
        // same across updates. The value is named from `tray` so the
        // uninstall hook (main.rs) removes exactly this entry.
        .plugin(
            tauri_plugin_autostart::Builder::new()
                .args(tray::AUTOSTART_ARGS.iter().copied())
                .app_name(tray::autostart_app_name())
                .build(),
        )
        .manage(Mutex::new(auth::AuthState::default()))
        .manage(updater::UpdateState::default())
        .manage(commands::unsaved_work::UnsavedWork::default())
        .manage(SubmitCancel::default())
        .manage(commands::ai_bridge::BridgeHandle::default())
        .manage(filewatch::FileWatchState::default())
        // Stay signed in's kept session - the same per-user vault.
        .manage(saved_session::SessionVault::new(std::sync::Arc::new(db::CredentialManager)))
        .invoke_handler(builder.invoke_handler())
        .on_window_event(tray::on_window_event)
        // Once, for the main window's first load: the gap between the
        // set-up line and this one is WebView2 starting and fetching the
        // page; the frontend logs when its first screen is drawn.
        .on_page_load(|webview, payload| {
            static LOGGED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
            if webview.label() == "main"
                && payload.event() == tauri::webview::PageLoadEvent::Finished
                && !LOGGED.swap(true, std::sync::atomic::Ordering::Relaxed)
            {
                applog::info(format!("startup: page loaded {} ms after launch", ms_since_launch()));
            }
        })
        .setup(move |app| {
            // How long each part of the start-up took, written in the
            // "started" line: measured first, before anything is moved off
            // the path to the window (backlog A1.7).
            let mut steps = SetupSteps::new();
            // Registers the typed-event registry in Tauri state; without
            // this every specta Event::emit panics with "EventRegistry not
            // found in Tauri state".
            builder.mount_events(app);

            // The ADO pacer lives in a static module with no per-call
            // AppHandle - `note_server_delay` is reached from deep inside
            // the transport layer, not a command. Same problem as
            // `autorun::store::set_root` below, same fix: stash the handle
            // once, here, where `app` is in scope.
            ado::throttle::set_app_handle(app.handle().clone());
            // A discovery starts and ends in the AI bridge, which has no
            // AppHandle either: Auto Test hears it through this one.
            commands::autorun::set_discovery_events(app.handle().clone());
            // The Assistants card hears who is connected and what each is
            // doing, once a second at most, when it changed.
            commands::autorun_slots::spawn_agents_watch(app.handle().clone());
            commands::assistant_activity::spawn_assistant_activity_watch(app.handle().clone());
            // Every script written or removed, whoever did it, is said to
            // the window: the Auto Test screen reads those scripts again.
            {
                let app = app.handle().clone();
                autorun::store::on_scripts_changed(move |root, ids| {
                    use tauri_specta::Event as _;
                    // Only the active environment's scripts are on screen.
                    if !autorun::roots::is_on_screen(root) {
                        return;
                    }
                    let _ = events::AutorunScriptsChanged { case_ids: ids.to_vec() }.emit(&app);
                });
            }
            // The skill folders, for the AI bridge, which holds no AppHandle.
            match (skills::try_root(app.handle()), app.path().app_local_data_dir()) {
                (Some(library), Ok(data)) => {
                    skills::runtime::set_pages_root(skills::page_store::pages_dir(&data));
                    skills::runtime::set_history_root(data.join("skill-history"));
                    skills::runtime::set_roots(library, data.join("skill-work"));
                }
                _ => applog::warn("skills: the library and workspace folders could not be resolved; the skill tools stay unavailable"),
            }
            // A skill's workspace changed, whoever did it: say so to the window.
            {
                let app = app.handle().clone();
                skills::events::on_workspace_changed(move |feature| {
                    use tauri_specta::Event as _;
                    let _ = events::SkillWorkspaceChanged { feature: feature.to_string() }.emit(&app);
                });
            }
            // A publish to the wiki moved on: say so to the window.
            {
                let app = app.handle().clone();
                skills::events::on_publish_progress(move |p| {
                    use tauri_specta::Event as _;
                    let _ = events::SkillPublishProgress {
                        feature: p.feature.clone(),
                        done: p.done,
                        total: p.total,
                        step: p.step,
                        finished: p.finished,
                    }
                    .emit(&app);
                });
            }
            // A preview page was defined, replaced or removed, whoever did it: say so to the window.
            {
                let app = app.handle().clone();
                skills::events::on_page_changed(move |id| {
                    use tauri_specta::Event as _;
                    let _ = events::SkillPageChanged { id: id.to_string() }.emit(&app);
                });
            }
            // The waiting question appeared or went: say so to the window.
            {
                let app = app.handle().clone();
                skills::events::on_ask_changed(move || {
                    use tauri_specta::Event as _;
                    let _ = events::SkillAskChanged { pending: skills::ask::pending().is_some() }.emit(&app);
                });
            }
            // The same for the data an assistant adds beside the scripts
            // (areas, components, the map, quirks, test files, accounts).
            {
                let app = app.handle().clone();
                autorun::data_changed::on_data_changed(move |at, kinds| {
                    use tauri_specta::Event as _;
                    // Only the active environment's data is on screen (the
                    // shared kinds are told from the shared root as well).
                    if !autorun::roots::is_on_screen(at) {
                        return;
                    }
                    let _ = events::AutorunDataChanged { kinds: kinds.to_vec() }.emit(&app);
                });
            }

            use tauri::Manager;
            // Each database's saved login, and the list naming the person's
            // own databases beside the app's other data. Managed here, not
            // on the builder, because only a running app knows that folder.
            // Shared, not owned, because the AI bridge's context carries
            // the same store to its database tools. Without a data folder
            // the list reads as it starts and cannot change.
            let db_store: std::sync::Arc<dyn db::SecretStore> = match app.path().app_data_dir() {
                Ok(dir) => std::sync::Arc::new(db::WithList {
                    store: db::CredentialManager,
                    list: dir.join("databases.json"),
                }),
                Err(_) => std::sync::Arc::new(db::CredentialManager),
            };
            app.manage(db::DbSecrets(db_store));
            steps.mark("events and database logins");

            // npm's debug log of a Playwright tab run (its argv can hold a
            // password) goes to this folder of the app's own, emptied after
            // every run, never to the user's shared npm cache.
            if let Ok(dir) = app.path().app_local_data_dir() {
                let logs = dir.join("pw-npm-logs");
                crate::pw_repo::process::empty_dir(&logs);
                crate::pw_repo::process::set_npm_logs_dir(logs);
                // The new Playwright repo keeps only its last report: the
                // app keeps them here, with the run lists.
                crate::pw_repo::new_repo::reports::set_dir(dir.join("pw-reports"));
                crate::upload_journal::init(dir.join(crate::upload_journal::DIR_NAME));
            }

            // App log: file per day next to the OS's other app logs, plus
            // an in-memory tail Settings can show for bug reports.
            if let Ok(dir) = app.path().app_log_dir() {
                applog::init(dir.clone());
                // Detailed DB (and later API) records: same base folder,
                // its own subfolder so `applog`'s own pruning never looks
                // inside it - see activity_log.rs.
                activity_log::init(dir.join("activity"));
            }
            steps.mark("npm logs folder and app log");
            // Profile folders a browser of an older version left in the
            // temp folder (`browser::tree`): only exact `tcm-autorun-<digits>`
            // names, only ones no browser of this app holds and nothing has
            // open. Off the start-up path: it touches the disk only.
            std::thread::spawn(|| {
                let removed = browser::tree::sweep_leftover_profiles(&std::env::temp_dir());
                if !removed.is_empty() {
                    applog::info(format!("auto-run: removed {} leftover browser profiles", removed.len()));
                }
            });
            // The app's one Rust-side cache (project tags, resolved suites,
            // the assigned-items baseline), on disk and shared by the UI and
            // the AI bridge - see cache/mod.rs.
            if let Ok(dir) = app.path().app_data_dir() {
                // A first launch is read from the folder BEFORE anything
                // below writes into it (`simple_mode::is_new_install`).
                let new_install = simple_mode::is_new_install(&dir);
                cache::init(dir.clone());
                // This machine's optional extras switch (see extras.rs):
                // read once here, so the AI bridge can answer from memory.
                extras::init(dir.clone());
                modules::init(dir.clone());
                // When this launch began: a seeder tag older than that was left by an earlier one.
                commands::seeder::note_start();
                // Close-to-tray and beta updates: read before any page (see app_settings.rs).
                crate::app_settings::init(dir.clone());
                // An install that already runs Auto Test keeps every control
                // it has today: settle its mode once.
                crate::autorun::recommended::settle_on_start(&dir);
                // The app-wide Basic mode: on for a new install (every
                // module switched on), off for one that already had data.
                crate::simple_mode::settle_on_start(new_install);
                // The AI Bridge tab's writing style, read by the guide on each
                // call (see writing_style.rs).
                crate::writing_style::init(dir.clone());
                steps.mark("cache and settings");
                // Auto Test scripts and local runs. The commands reach this
                // through their AppHandle; the AI bridge has no handle and
                // reads it from here, so a script an assistant saves lands
                // where the Auto Test screen actually looks.
                let shared = dir.join("autorun");
                // Each environment's own folder is built once, before the
                // layout is chosen. When it cannot be built the flat folder
                // stays in charge for this session and the copy is tried
                // again at the next start. A development build shares the
                // installed app's data, so it copies only when asked.
                let started = autorun::roots::start_up(
                    &shared,
                    autorun::roots::migration_allowed(
                        cfg!(debug_assertions),
                        std::env::var("TCM_MIGRATE_ENVS").ok().as_deref(),
                    ),
                );
                if started.skipped {
                    applog::info("Auto Test: the per-environment copy is skipped in a development build");
                }
                if let Some(r) = &started.report {
                    applog::info(autorun::roots::migration_log_line(r));
                    if r.items > 0 {
                        autorun::roots::write_migration_note(&shared, &autorun::roots::migration_notice(r));
                    }
                }
                if let Some(why) = &started.failed {
                    // `why` is empty when the reason would have named a path.
                    applog::warn(autorun::roots::failure_warning(why, started.failed_starts));
                }
                if started.settled_copies > 0 {
                    applog::info(format!("Auto Test: {} unfinished copy(ies) settled", started.settled_copies));
                }
                let per_env = started.per_env;
                if per_env {
                    autorun::store::set_shared_root(shared.clone());
                } else {
                    autorun::store::set_root(shared.clone());
                }
                // The environment the update copied the Playwright export
                // records to is the export environment: the active one, named
                // once. Makes no file of its own.
                if let Err(e) = crate::environments::adopt_export_env(&shared) {
                    applog::warn(format!("Environments: the Playwright export environment was not set: {e}"));
                }
                // Scripts deleted more than 30 days ago go for good, in
                // every environment's folder.
                if per_env {
                    let now = autorun::sessions::now_ms();
                    let moved = autorun::roots::retire_unlisted(&shared, now);
                    if moved > 0 {
                        applog::info(format!(
                            "Auto Test: {moved} removed environment folder(s) moved to the removed area"
                        ));
                    }
                    let swept = autorun::roots::sweep_export_staging(&shared);
                    if swept > 0 {
                        applog::info(format!("Auto Test: {swept} unfinished Playwright export record copy(ies) discarded"));
                    }
                    let gone = autorun::roots::purge_removed(&shared, now);
                    if gone > 0 {
                        applog::info(format!(
                            "Auto Test: {gone} removed environment folder(s) older than 30 days purged"
                        ));
                    }
                }
                let stores = if per_env {
                    autorun::roots::env_roots(&shared)
                } else {
                    vec![shared.clone()]
                };
                let now = autorun::sessions::now_ms();
                let purged: usize = stores.iter().map(|r| autorun::store::purge_deleted_scripts(r, now)).sum();
                if purged > 0 {
                    applog::info(format!("Auto Test: {purged} deleted script(s) older than 30 days purged"));
                }
                // Downloads whose run is gone, swept here, before any run can
                // be started and saving into a folder its file does not
                // name yet.
                for r in &stores {
                    autorun::store::sweep_orphan_downloads(r);
                }
                steps.mark("Auto Test data");
            }
            applog::info(format!(
                "Test Case Manager {} started (set up {} ms after launch; {})",
                app.package_info().version,
                ms_since_launch(),
                steps.summary()
            ));
            // A panic would otherwise vanish in a windowed release build.
            let previous = std::panic::take_hook();
            std::panic::set_hook(Box::new(move |info| {
                applog::error(format!("panic: {info}"));
                previous(info);
            }));
            // The tray icon, then the main window: created hidden by the
            // config, shown here at once unless this launch is a start at
            // sign-in (`--hidden`) - see tests/suite/startup_window.rs. A
            // hidden start with no tray icon shows the window anyway, or the
            // app would be running with no way to reach it.
            if let Err(e) = tray::build(app) {
                applog::warn(format!("the tray icon could not be created - closing the window will quit: {e}"));
            }
            // A start at sign-in opens the window unless Start minimized is on.
            let hidden = tray::launch_hidden(
                tray::start_hidden(std::env::args()),
                crate::app_settings::current().start_minimized,
            );
            if !hidden || !tray::tray_ok() {
                tray::show_main(app.handle());
            } else {
                applog::info("started hidden in the tray");
            }
            Ok(())
        })
        .build(context)
        .expect("error while building tauri application")
        .run(|_app, event| {
            if let tauri::RunEvent::Exit = event {
                // A run paused at a reset point ends as if Stop was pressed,
                // so its file is saved as stopped before the app goes.
                commands::autorun_replay::stop_paused_run_on_exit();
                close_autorun_on_exit();
                // The cache writes behind its callers; save what is pending.
                cache::flush();
            }
        });
}
