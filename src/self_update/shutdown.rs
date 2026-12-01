//! Remote shutdown requested from the Router.
//!
//! A shutdown is meant to keep the Client down until someone on the machine
//! runs `tokenswitch-client resume`. The service manager is told to stop and
//! not start the unit at boot, but supervisors differ (Docker restart
//! policies, OpenRC respawn, ad-hoc scripts). The latch file is the guarantee:
//! while it exists, a started process parks without opening the listener, the
//! tunnel or any Router traffic, and waits to be stopped.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::self_update::restart::{
    detect_restart_target, process_is_active, signal_process, write_json_atomic, RestartStrategy,
};
use crate::self_update::version::{is_containerized, run_command_with_timeout, SelfUpdateError};

pub const SHUTDOWN_LATCH_FILENAME: &str = "shutdown-latch.json";
/// Environment that shapes how the server binds and where it keeps data. It is
/// recorded so `resume` can start a standalone process the same way.
const SERVER_ENV_KEYS: [&str; 5] = [
    "TOKENSWITCH_CLIENT_HOST",
    "TOKENSWITCH_CLIENT_PORT",
    "TOKENSWITCH_CLIENT_CONFIG_DIR",
    "TOKENSWITCH_CLIENT_WEB_DIST_DIR",
    "TOKENSWITCH_CLIENT_LOG",
];
/// Data directories used by the shipped systemd unit and Docker image. `resume`
/// also looks there, because an operator shell rarely has the service's env.
const WELL_KNOWN_CONFIG_DIRS: [&str; 2] =
    ["/var/lib/tokenswitch-client", "/data/tokenswitch-client"];
const SERVICE_COMMAND_TIMEOUT: Duration = Duration::from_secs(20);
const PARKED_EXIT_TIMEOUT: Duration = Duration::from_secs(15);
pub const MAX_REASON_CHARS: usize = 200;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ShutdownStrategy {
    Systemd,
    OpenRc,
    Standalone,
    Container,
}

impl ShutdownStrategy {
    pub fn label(self) -> &'static str {
        match self {
            Self::Systemd => "systemd",
            Self::OpenRc => "openrc",
            Self::Standalone => "standalone",
            Self::Container => "container",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ShutdownActorRole {
    ClientOwner,
    RouterOwner,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ShutdownLatch {
    pub request_id: String,
    pub actor_role: ShutdownActorRole,
    pub actor_email: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    pub requested_at: String,
    pub strategy: ShutdownStrategy,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub service_unit: Option<String>,
    #[serde(default)]
    pub server_args: Vec<String>,
    #[serde(default)]
    pub server_env: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parked_pid: Option<u32>,
}

/// What a start finds in the config directory.
#[derive(Debug)]
pub enum LatchState {
    Absent,
    Present(ShutdownLatch),
    /// The file exists but cannot be read. It still holds the Client down:
    /// a shutdown that was asked for must not turn into a running service.
    Unreadable(String),
}

pub fn latch_path(config_dir: &Path) -> PathBuf {
    config_dir.join(SHUTDOWN_LATCH_FILENAME)
}

pub fn read_latch(config_dir: &Path) -> LatchState {
    let path = latch_path(config_dir);
    match std::fs::read(&path) {
        Ok(bytes) => match serde_json::from_slice(&bytes) {
            Ok(latch) => LatchState::Present(latch),
            Err(error) => LatchState::Unreadable(format!("parse {}: {error}", path.display())),
        },
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => LatchState::Absent,
        Err(error) => LatchState::Unreadable(format!("read {}: {error}", path.display())),
    }
}

pub fn detect_shutdown_target() -> (ShutdownStrategy, Option<String>) {
    if is_containerized() {
        return (ShutdownStrategy::Container, None);
    }
    match detect_restart_target() {
        (RestartStrategy::Systemd, unit) => (ShutdownStrategy::Systemd, unit),
        (RestartStrategy::OpenRc, unit) => (ShutdownStrategy::OpenRc, unit),
        (RestartStrategy::Standalone, _) => (ShutdownStrategy::Standalone, None),
    }
}

/// A Router request ID: short, printable and safe to log.
pub fn valid_request_id(value: &str) -> bool {
    (8..=64).contains(&value.len())
        && value
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || c == b'-' || c == b'_')
}

pub struct ShutdownRequest {
    pub request_id: String,
    pub actor_role: ShutdownActorRole,
    pub actor_email: String,
    pub reason: Option<String>,
}

/// Write the latch. It must be on disk before anything is stopped, so a
/// supervisor that restarts the process right away already finds it.
pub fn write_latch(
    config_dir: &Path,
    request: ShutdownRequest,
) -> Result<ShutdownLatch, SelfUpdateError> {
    let (strategy, service_unit) = detect_shutdown_target();
    let latch = ShutdownLatch {
        request_id: request.request_id,
        actor_role: request.actor_role,
        actor_email: request.actor_email,
        reason: request.reason,
        requested_at: chrono::Utc::now().to_rfc3339(),
        strategy,
        service_unit,
        server_args: std::env::args().skip(1).collect(),
        server_env: SERVER_ENV_KEYS
            .iter()
            .filter_map(|key| {
                std::env::var(key)
                    .ok()
                    .map(|value| ((*key).to_owned(), value))
            })
            .collect(),
        parked_pid: None,
    };
    write_json_atomic(&latch_path(config_dir), &latch)?;
    Ok(latch)
}

/// Ask the service manager to stop the unit and leave it out of boot.
/// Returns true when the manager accepted the stop and will deliver SIGTERM;
/// otherwise the caller stops the process itself.
pub fn stop_service(latch: &ShutdownLatch) -> bool {
    match (latch.strategy, latch.service_unit.as_deref()) {
        (ShutdownStrategy::Systemd, Some(unit)) => {
            if let Err(error) = service_command("systemctl", &["disable", unit]) {
                tracing::warn!(%error, unit, "could not disable the service; the shutdown latch still keeps it down");
            }
            match service_command("systemctl", &["--no-block", "stop", unit]) {
                Ok(()) => true,
                Err(error) => {
                    tracing::warn!(%error, unit, "systemd refused the stop; exiting directly");
                    false
                }
            }
        }
        (ShutdownStrategy::OpenRc, Some(service)) => {
            // `rc-service stop` would run inside this service's own process
            // group and can be torn down with it, so OpenRC only loses the
            // boot entry and the process exits by itself.
            if let Err(error) = service_command("rc-update", &["del", service, "default"]) {
                tracing::warn!(%error, service, "could not remove the service from the default runlevel");
            }
            false
        }
        _ => false,
    }
}

/// Runs instead of the server while the latch exists. Opens nothing and only
/// waits for SIGTERM or Ctrl-C, so whatever relaunched the process can stop it.
pub async fn park(config_dir: &Path, state: LatchState) -> anyhow::Result<()> {
    let latch_file = latch_path(config_dir);
    match state {
        LatchState::Present(mut latch) => {
            tracing::warn!(
                path = %latch_file.display(),
                requested_at = %latch.requested_at,
                actor_role = ?latch.actor_role,
                "tokenswitch-client was shut down from the Router and stays stopped; run `tokenswitch-client resume` on this machine to start it again"
            );
            latch.parked_pid = Some(std::process::id());
            if let Err(error) = write_json_atomic(&latch_file, &latch) {
                tracing::warn!(%error, "could not record the parked process");
            }
            let (strategy, unit) = detect_shutdown_target();
            if let (ShutdownStrategy::Systemd, Some(unit)) = (strategy, unit) {
                // Started at boot or by hand after a shutdown: stop the unit
                // again so it does not sit "active" while doing nothing.
                let latch = ShutdownLatch {
                    strategy,
                    service_unit: Some(unit),
                    ..latch
                };
                tokio::task::spawn_blocking(move || stop_service(&latch));
            }
        }
        LatchState::Unreadable(error) => {
            tracing::error!(
                %error,
                path = %latch_file.display(),
                "shutdown latch is unreadable; staying stopped. Run `tokenswitch-client resume` to clear it"
            );
        }
        LatchState::Absent => return Ok(()),
    }
    wait_for_stop_signal().await;
    Ok(())
}

async fn wait_for_stop_signal() {
    #[cfg(unix)]
    {
        use tokio::signal::unix::{signal, SignalKind};
        match signal(SignalKind::terminate()) {
            Ok(mut terminate) => {
                tokio::select! {
                    _ = terminate.recv() => {}
                    _ = tokio::signal::ctrl_c() => {}
                }
                return;
            }
            Err(error) => tracing::warn!(%error, "SIGTERM handler unavailable"),
        }
    }
    let _ = tokio::signal::ctrl_c().await;
}

/// `tokenswitch-client resume`: clear the latch and start the Client again
/// the way it was running before the shutdown.
pub fn run_resume(config_dir: &Path, explicit_dir: bool, no_start: bool) -> anyhow::Result<()> {
    let mut searched = vec![config_dir.to_path_buf()];
    if !explicit_dir {
        for dir in WELL_KNOWN_CONFIG_DIRS {
            let dir = PathBuf::from(dir);
            if !searched.contains(&dir) {
                searched.push(dir);
            }
        }
    }
    let Some((dir, state)) = searched.iter().find_map(|dir| match read_latch(dir) {
        LatchState::Absent => None,
        state => Some((dir.clone(), state)),
    }) else {
        let places = searched
            .iter()
            .map(|dir| dir.display().to_string())
            .collect::<Vec<_>>()
            .join(", ");
        println!("No shutdown latch found in {places}; nothing to resume.");
        println!("If the Client keeps its data elsewhere, pass --config-dir <DIR>.");
        return Ok(());
    };
    let path = latch_path(&dir);
    std::fs::remove_file(&path)
        .map_err(|error| anyhow::anyhow!("remove {}: {error}", path.display()))?;
    println!("Cleared shutdown latch {}", path.display());
    let latch = match state {
        LatchState::Present(latch) => latch,
        LatchState::Unreadable(error) => {
            println!(
                "The latch was unreadable ({error}). Start the Client the way you normally do."
            );
            return Ok(());
        }
        LatchState::Absent => unreachable!("absent latches are skipped"),
    };
    if no_start {
        println!("--no-start given: start the Client yourself when ready.");
        return Ok(());
    }
    let parked = latch
        .parked_pid
        .filter(|pid| process_is_active(&PathBuf::from(format!("/proc/{pid}"))));
    match (latch.strategy, latch.service_unit.as_deref()) {
        (ShutdownStrategy::Systemd, Some(unit)) => {
            if let Err(error) = service_command("systemctl", &["enable", unit]) {
                println!("warning: could not re-enable {unit} at boot: {error}");
            }
            // restart, not start: a parked process may still hold the unit.
            service_command("systemctl", &["restart", unit])?;
            println!("Started {unit}.");
        }
        (ShutdownStrategy::OpenRc, Some(service)) => {
            if let Err(error) = service_command("rc-update", &["add", service, "default"]) {
                println!("warning: could not add {service} back to the default runlevel: {error}");
            }
            service_command("rc-service", &[service, "restart"])?;
            println!("Started {service}.");
        }
        (ShutdownStrategy::Container, _) => match parked {
            Some(pid) => {
                stop_parked(pid)?;
                println!("Stopped the parked process. The container restarts it under its restart policy; otherwise run `docker start` on the container.");
            }
            None => println!("Start the container again, for example with `docker start`."),
        },
        _ => match parked {
            // Something relaunched the process after the shutdown, so the same
            // supervisor starts it again once the parked copy exits.
            Some(pid) => {
                stop_parked(pid)?;
                println!("Stopped the parked process {pid}; whatever relaunched it starts the Client again. If nothing does, start it the way you normally do.");
            }
            None => {
                let pid = spawn_standalone(&dir, &latch)?;
                println!(
                    "Started tokenswitch-client (pid {pid}). Logs: {}",
                    crate::logging::process_log_path(&dir).display()
                );
            }
        },
    }
    Ok(())
}

fn stop_parked(pid: u32) -> anyhow::Result<()> {
    signal_process(pid, libc::SIGTERM)?;
    let proc_dir = PathBuf::from(format!("/proc/{pid}"));
    let deadline = std::time::Instant::now() + PARKED_EXIT_TIMEOUT;
    while process_is_active(&proc_dir) {
        if std::time::Instant::now() >= deadline {
            anyhow::bail!(
                "parked process {pid} did not exit within {}s",
                PARKED_EXIT_TIMEOUT.as_secs()
            );
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    Ok(())
}

fn spawn_standalone(config_dir: &Path, latch: &ShutdownLatch) -> anyhow::Result<u32> {
    use std::os::unix::process::CommandExt;
    let exe = std::env::current_exe()?;
    crate::logging::ensure_log_dir(config_dir)?;
    let log = crate::logging::open_log_append(&crate::logging::process_log_path(config_dir))?;
    let err_log = log.try_clone()?;
    let mut command = Command::new(exe);
    command
        .args(&latch.server_args)
        .envs(&latch.server_env)
        .stdin(Stdio::null())
        .stdout(Stdio::from(log))
        .stderr(Stdio::from(err_log))
        // Its own process group: the server outlives this shell.
        .process_group(0);
    if !latch
        .server_env
        .contains_key("TOKENSWITCH_CLIENT_CONFIG_DIR")
        && !latch
            .server_args
            .iter()
            .any(|arg| arg.starts_with("--config-dir"))
    {
        command.env("TOKENSWITCH_CLIENT_CONFIG_DIR", config_dir);
    }
    Ok(command.spawn()?.id())
}

fn service_command(program: &str, args: &[&str]) -> anyhow::Result<()> {
    let mut command = Command::new(program);
    command.args(args).stdin(Stdio::null());
    let output = run_command_with_timeout(command, SERVICE_COMMAND_TIMEOUT)?;
    if output.status.success() {
        return Ok(());
    }
    anyhow::bail!(
        "{program} {} failed: {}",
        args.join(" "),
        String::from_utf8_lossy(&output.stderr).trim()
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    struct TempDir(PathBuf);

    impl TempDir {
        fn new() -> Self {
            let path = std::env::temp_dir().join(format!(
                "tokenswitch-client-shutdown-{}",
                rand::random::<u64>()
            ));
            std::fs::create_dir_all(&path).unwrap();
            Self(path)
        }

        fn path(&self) -> &Path {
            &self.0
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn request() -> ShutdownRequest {
        ShutdownRequest {
            request_id: "req_0123456789".into(),
            actor_role: ShutdownActorRole::RouterOwner,
            actor_email: "ops@example.com".into(),
            reason: Some("abuse report".into()),
        }
    }

    #[test]
    fn latch_round_trips_and_holds_the_client_down() {
        let dir = TempDir::new();
        assert!(matches!(read_latch(dir.path()), LatchState::Absent));
        let written = write_latch(dir.path(), request()).unwrap();
        match read_latch(dir.path()) {
            LatchState::Present(latch) => {
                assert_eq!(latch.request_id, written.request_id);
                assert_eq!(latch.actor_role, ShutdownActorRole::RouterOwner);
                assert_eq!(latch.reason.as_deref(), Some("abuse report"));
            }
            other => panic!("expected a latch, got {other:?}"),
        }
    }

    #[test]
    fn unreadable_latch_still_parks() {
        let dir = TempDir::new();
        std::fs::write(latch_path(dir.path()), b"{not json").unwrap();
        assert!(matches!(read_latch(dir.path()), LatchState::Unreadable(_)));
    }

    #[test]
    fn resume_without_start_clears_the_latch() {
        let dir = TempDir::new();
        write_latch(dir.path(), request()).unwrap();
        run_resume(dir.path(), true, true).unwrap();
        assert!(matches!(read_latch(dir.path()), LatchState::Absent));
    }

    #[test]
    fn request_ids_are_bounded_and_printable() {
        assert!(valid_request_id("req_0123456789"));
        assert!(!valid_request_id("short"));
        assert!(!valid_request_id("has space 0123"));
        assert!(!valid_request_id(&"a".repeat(65)));
    }
}
