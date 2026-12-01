use std::sync::Arc;

use anyhow::Context;
use tokenswitch_client::cli::{Cli, Command};
use tokenswitch_client::logging::{LogCapture, RING_BUFFER_CAPACITY};
use tokenswitch_client::state::ServerStateInner;

fn main() -> anyhow::Result<()> {
    let cli = Cli::parse_args();
    let mut runtime = tokio::runtime::Builder::new_multi_thread();
    runtime.enable_all();
    // The unoptimized shared forwarder alone uses over 2 MiB per poll. Give
    // debug workers enough headroom without changing release stack sizes or
    // overriding an explicitly larger RUST_MIN_STACK used by local fixtures.
    #[cfg(debug_assertions)]
    runtime.thread_stack_size(
        std::env::var("RUST_MIN_STACK")
            .ok()
            .and_then(|value| value.parse::<usize>().ok())
            .unwrap_or_default()
            .max(8 * 1024 * 1024),
    );
    runtime
        .build()
        .context("initialize async runtime")?
        .block_on(run(cli))
}

async fn run(cli: Cli) -> anyhow::Result<()> {
    let log_capture = Arc::new(LogCapture::new(RING_BUFFER_CAPACITY));
    init_tracing(&cli.log_level, log_capture.clone());

    match cli.effective_command() {
        Command::Serve => serve(cli, log_capture).await,
        Command::Config { command } => tokenswitch_client::admin::run_config_command(&cli, command),
        Command::Doctor {
            check_port,
            startup_contracts_only,
        } => tokenswitch_client::admin::run_doctor(&cli, check_port, startup_contracts_only),
        Command::Version { json } => print_version(json),
        Command::Password { command } => {
            tokenswitch_client::admin::run_password_command(&cli, command)
        }
        Command::Init(args) => tokenswitch_client::setup::run_cli_init(&cli, args).await,
        Command::Resume { no_start } => tokenswitch_client::self_update::shutdown::run_resume(
            &cli.resolved_config_dir()?,
            cli.config_dir.is_some(),
            no_start,
        ),
        Command::SelfUpdateHelper { spec } => {
            tokenswitch_client::self_update::restart::run_update_helper(&spec)
        }
    }
}

async fn serve(cli: Cli, log_capture: Arc<LogCapture>) -> anyhow::Result<()> {
    use tokenswitch_client::self_update::shutdown;
    // A shutdown from the Router keeps the Client down across restarts by
    // any supervisor until `tokenswitch-client resume` clears the latch.
    let config_dir = cli.resolved_config_dir()?;
    match shutdown::read_latch(&config_dir) {
        shutdown::LatchState::Absent => {}
        latch => return shutdown::park(&config_dir, latch).await,
    }
    let _startup = tokenswitch_client::infra::startup::StartupGuard::begin(&config_dir);
    tokenswitch_client::metrics::init()?;
    tokenswitch_client::provider_identity::spawn_antigravity_version_updater();
    tokenswitch_client::state::enable_fresh_install_sqlite_authority();
    let state =
        ServerStateInner::load(cli.clone(), log_capture).context("initialize server state")?;
    if let Some(id) = &state.market_workspace.boot_lease {
        let _ = tokenswitch_client::market_lease::PROCESS_LEASE.set(id.clone());
        let sealing = state.clone();
        tokio::spawn(async move {
            let mut tick = tokio::time::interval(std::time::Duration::from_secs(1));
            loop {
                tick.tick().await;
                if let Err(error) = sealing
                    .market_workspace
                    .seal_expired(chrono::Utc::now().timestamp())
                {
                    tracing::error!(%error,"persist workspace expiry");
                }
                let now = chrono::Utc::now().timestamp();
                if sealing
                    .market_workspace
                    .access()
                    .1
                    .is_some_and(|g| g.expires_at.saturating_add(300) <= now)
                {
                    match sealing.reap_expired_workspace(now).await {
                        Ok(true) => {
                            sealing.begin_shutdown();
                            break;
                        }
                        Err(e) => tracing::warn!(error=%e,"defer expired workspace cleanup"),
                        _ => {}
                    }
                }
            }
        });
    }
    state.sync_log_config_from_ui_settings().await;
    let config = state.config_snapshot().await;
    let installation_id = config
        .registered_router_identity()
        .map(|identity| identity.installation_id.as_str())
        .unwrap_or("unregistered");
    tracing::info!(
        process_id = std::process::id(),
        process_instance_id = %state.process_instance_id,
        installation_id,
        "server process log started"
    );
    let claude_identity = tokenswitch_client::domain::claude_cli::claude_cli_identity();
    tracing::info!(
        wire_profile_id = tokenswitch_client::domain::claude_cli::CLAUDE_WIRE_PROFILE.id,
        profile_cli_version = tokenswitch_client::domain::claude_cli::CLAUDE_WIRE_PROFILE.claude_code_version,
        effective_cli_version = %claude_identity.version,
        identity_source = claude_identity.source,
        stale_override_rejected = claude_identity.stale_override_rejected,
        "resolved Claude OAuth wire identity"
    );
    if claude_identity.override_conflict {
        tracing::warn!(
            identity_source = claude_identity.source,
            "both TOKENSWITCH_CLI_UA and TOKENSWITCH_CLI_UA_VERSION are set; resolved source is shown above"
        );
    }
    if claude_identity.stale_override_rejected {
        tracing::warn!(
            profile_cli_version = tokenswitch_client::domain::claude_cli::CLAUDE_WIRE_PROFILE.claude_code_version,
            effective_cli_version = %claude_identity.version,
            "ignored a Claude CLI identity override older than the audited wire profile"
        );
    }
    tokenswitch_client::state::spawn_public_ip_discovery(state.clone());
    tokenswitch_client::state::spawn_installation_heartbeat(state.clone());
    if state.market_workspace.boot_lease.is_none() {
        tokenswitch_client::state::spawn_audit_log_uploader(state.clone());
    }
    tokenswitch_client::state::spawn_router_share_log_sync_worker(state.clone());
    tokenswitch_client::state::spawn_periodic_backups(state.clone());
    tokenswitch_client::state::spawn_periodic_share_sync_retry(state.clone());
    tokenswitch_client::state::spawn_value_quota_sweeper(state.clone());
    tokenswitch_client::state::spawn_auto_upgrade_scheduler(state.clone());
    tokenswitch_client::state::spawn_periodic_installation_status_report(state.clone());
    tokenswitch_client::state::spawn_installation_upgrade_task_reporter(state.clone());
    tokenswitch_client::state::spawn_account_quota_refresh(state.clone());
    tokenswitch_client::state::spawn_account_checkin(state.clone());
    tokenswitch_client::state::spawn_cursor_account_refresh(state.clone());
    tokenswitch_client::state::spawn_codex_cli_version_sync(state.clone());
    let status_state = state.clone();
    tokio::spawn(async move {
        if let Err(error) =
            tokenswitch_client::state::report_installation_upgrade_status(&status_state).await
        {
            tracing::warn!(error = %error, "initial installation upgrade status report failed");
        }
    });
    tokenswitch_client::state::spawn_share_edit_event_listener(state.clone());
    tokenswitch_client::api::serve(state.clone()).await?;
    if state.market_workspace.switch_required() {
        use std::os::unix::process::CommandExt;
        let error = std::process::Command::new(workspace_switch_executable()?)
            .args(std::env::args_os().skip(1))
            .exec();
        return Err(error.into());
    }
    Ok(())
}

/// An upgrade that replaced the binary in place without restarting leaves
/// `/proc/self/exe` pointing at "<path> (deleted)". The replacement at the
/// original path is the installed version, so the switch executes that file.
fn workspace_switch_executable() -> anyhow::Result<std::path::PathBuf> {
    let current = std::env::current_exe()?;
    Ok(replaced_executable_path(&current)
        .filter(|path| path.is_file())
        .unwrap_or(current))
}

fn replaced_executable_path(current: &std::path::Path) -> Option<std::path::PathBuf> {
    use std::os::unix::ffi::OsStrExt;
    current
        .as_os_str()
        .as_bytes()
        .strip_suffix(b" (deleted)")
        .map(|path| std::path::PathBuf::from(std::ffi::OsStr::from_bytes(path)))
}

fn init_tracing(log_level: &str, capture: Arc<LogCapture>) {
    tokenswitch_client::logging::init_tracing(log_level, capture);
}

fn print_version(json: bool) -> anyhow::Result<()> {
    let info = tokenswitch_client::build_info::build_info();
    if json {
        println!("{}", serde_json::to_string_pretty(&info)?);
    } else {
        println!("{}", info.format_human());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    #[test]
    fn workspace_switch_follows_an_in_place_upgrade() {
        assert_eq!(
            super::replaced_executable_path(std::path::Path::new(
                "/usr/local/bin/tokenswitch-client (deleted)"
            )),
            Some("/usr/local/bin/tokenswitch-client".into())
        );
        assert_eq!(
            super::replaced_executable_path(std::path::Path::new(
                "/usr/local/bin/tokenswitch-client"
            )),
            None
        );
    }
}
