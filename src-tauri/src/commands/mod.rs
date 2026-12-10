//! The IPC surface: every `#[tauri::command]`, grouped one file per domain.
//! Handlers stay thin — token via `state::get_fresh_token`, then a call into
//! the matching domain module. Command fn names are frozen (bindings.ts).

pub mod ai_bridge;
pub mod ai_tools;
pub mod api_templates;
pub mod app_settings;
pub mod auth;
pub mod autorun;
pub mod autorun_check_signin;
pub mod autorun_divergence;
pub mod autorun_publish;
pub mod autorun_record;
pub mod autorun_record_signin;
pub mod autorun_signin_proposal;
pub mod autorun_waiting;
pub mod autorun_replay;
pub mod autorun_setup;
pub mod assistant_activity;
pub mod autorun_slots;
pub mod board;
pub mod bugs;
pub mod cases;
pub mod crystal;
pub mod discovery;
pub mod env_copy;
pub mod environments;
pub mod guide;
pub mod skill_ask;
pub mod skill_previews;
pub mod skill_workspace;
pub mod skills;
pub mod misc;
pub mod modules;
pub mod pw_export;
pub mod pw_rules;
pub mod pw_repo;
pub mod prs;
pub mod queue;
pub mod run_order;
pub mod runs;
pub mod seeder;
pub mod test_files;
pub mod testplan;
pub mod upload_journal;
pub mod workspace;
pub mod writing_style;
