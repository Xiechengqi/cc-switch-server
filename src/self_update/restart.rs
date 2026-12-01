use std::fs::OpenOptions;
use std::io::{Read, Write};
use std::net::{IpAddr, Ipv4Addr, SocketAddr, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use crate::self_update::version::{
    is_containerized, run_command_with_timeout, SelfUpdateError, BINARY_INSTALL_PATH,
    BINARY_ROLLBACK_PATH, BINARY_STAGING_PATH, SERVICE_NAME, SERVICE_UNIT,
};

const HELPER_SPEC_FILENAME: &str = "upgrade-helper.json";
const RESTART_OPERATION_FILENAME: &str = "restart-operation.json";
const HEALTH_TIMEOUT: Duration = Duration::from_secs(180);
const STARTUP_IDLE_TIMEOUT: Duration = Duration::from_secs(45);
const TOTAL_RESTART_TIMEOUT: Duration = Duration::from_secs(14 * 60);
/// A start that commits the SQLite authority does so before it listens, so
/// its first health answer can take much longer than a plain restart's.
const MIGRATION_HEALTH_TIMEOUT: Duration = Duration::from_secs(600);
const PROCESS_GRACEFUL_TIMEOUT: Duration = Duration::from_secs(45);
const PROCESS_KILL_TIMEOUT: Duration = Duration::from_secs(5);
const SERVICE_DETECTION_TIMEOUT: Duration = Duration::from_secs(3);
const SERVICE_COMMAND_TIMEOUT: Duration = Duration::from_secs(55);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RestartStrategy {
    Systemd,
    OpenRc,
    Standalone,
}

impl RestartStrategy {
    pub fn label(&self) -> &'static str {
        match self {
            RestartStrategy::Systemd => "systemd",
            RestartStrategy::OpenRc => "openrc",
            RestartStrategy::Standalone => "standalone",
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum HelperMode {
    InstallStaged,
    RestartOnly,
    Rollback,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct UpdateHelperSpec {
    operation_id: String,
    task_id: Option<String>,
    mode: HelperMode,
    strategy: RestartStrategy,
    #[serde(default)]
    service_unit: Option<String>,
    parent_pid: u32,
    health_addr: SocketAddr,
    expected_commit: Option<String>,
    #[serde(default)]
    previous_commit: Option<String>,
    config_dir: PathBuf,
    server_args: Vec<String>,
    install_path: PathBuf,
    staging_path: PathBuf,
    rollback_path: PathBuf,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RestartOperationSnapshot {
    pub operation_id: String,
    pub status: String,
    pub stage: String,
    pub strategy: RestartStrategy,
    pub old_pid: u32,
    pub new_pid: Option<u32>,
    pub requested_at: String,
    pub updated_at: String,
    pub message: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub failure_code: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub exit_code: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub diagnostic: Option<String>,
}

#[derive(Debug, Clone)]
struct ReplacementFailure {
    failure_code: String,
    stage: String,
    exit_code: Option<i32>,
    diagnostic: String,
}

impl std::fmt::Display for ReplacementFailure {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(&self.diagnostic)
    }
}

impl ReplacementFailure {
    fn with_startup_phase(mut self, phase: Option<&str>) -> Self {
        if let Some(phase) = phase {
            self.stage = phase.to_owned();
            self.diagnostic =
                bounded_diagnostic(&format!("startup stage {phase}: {}", self.diagnostic));
        }
        self
    }

    fn upgrade_diagnostic(&self) -> crate::self_update::upgrade::UpgradeFailureDiagnostic {
        crate::self_update::upgrade::UpgradeFailureDiagnostic {
            failure_code: self.failure_code.clone(),
            stage: self.stage.clone(),
            exit_code: self.exit_code,
            diagnostic: self.diagnostic.clone(),
        }
    }
}

#[derive(Debug)]
pub struct RestartSchedule {
    pub operation_id: String,
    pub command: String,
}

pub fn read_restart_operation(config_dir: &Path) -> Option<RestartOperationSnapshot> {
    serde_json::from_slice(&std::fs::read(config_dir.join(RESTART_OPERATION_FILENAME)).ok()?).ok()
}

pub(crate) fn restart_in_progress(config_dir: &Path) -> bool {
    read_restart_operation(config_dir).is_some_and(|op| {
        op.status == "running"
            && chrono::DateTime::parse_from_rfc3339(&op.updated_at).is_ok_and(|at| {
                chrono::Utc::now()
                    .timestamp()
                    .saturating_sub(at.timestamp())
                    < 120
            })
    })
}

fn update_restart_operation(
    config_dir: &Path,
    operation_id: &str,
    status: &str,
    stage: &str,
    message: impl Into<String>,
    new_pid: Option<u32>,
) -> anyhow::Result<()> {
    let path = config_dir.join(RESTART_OPERATION_FILENAME);
    let mut snapshot: RestartOperationSnapshot = serde_json::from_slice(&std::fs::read(&path)?)?;
    if snapshot.operation_id != operation_id {
        return Ok(());
    }
    snapshot.status = status.to_string();
    snapshot.stage = stage.to_string();
    snapshot.message = message.into();
    snapshot.updated_at = chrono::Utc::now().to_rfc3339();
    if new_pid.is_some() {
        snapshot.new_pid = new_pid;
    }
    write_json_atomic(&path, &snapshot).map_err(|error| anyhow::anyhow!(error.to_string()))
}

fn update_restart_failure(
    config_dir: &Path,
    operation_id: &str,
    failure: &ReplacementFailure,
) -> anyhow::Result<()> {
    let path = config_dir.join(RESTART_OPERATION_FILENAME);
    let mut snapshot: RestartOperationSnapshot = serde_json::from_slice(&std::fs::read(&path)?)?;
    if snapshot.operation_id != operation_id {
        return Ok(());
    }
    snapshot.failure_code = Some(failure.failure_code.clone());
    snapshot.exit_code = failure.exit_code;
    snapshot.diagnostic = Some(failure.diagnostic.clone());
    snapshot.updated_at = chrono::Utc::now().to_rfc3339();
    write_json_atomic(&path, &snapshot).map_err(|error| anyhow::anyhow!(error.to_string()))
}

fn new_operation_id() -> String {
    use rand::RngCore;
    let mut bytes = [0u8; 16];
    rand::thread_rng().fill_bytes(&mut bytes);
    hex::encode(bytes)
}

pub fn detect_restart_strategy() -> RestartStrategy {
    detect_restart_target().0
}

pub(crate) fn detect_restart_target() -> (RestartStrategy, Option<String>) {
    choose_restart_target(current_systemd_service_unit(), openrc_service_running())
}

fn choose_restart_target(
    systemd_unit: Option<String>,
    openrc_available: bool,
) -> (RestartStrategy, Option<String>) {
    if let Some(unit) = systemd_unit {
        return (RestartStrategy::Systemd, Some(unit));
    }
    if openrc_available {
        return (RestartStrategy::OpenRc, Some(SERVICE_NAME.to_string()));
    }
    (RestartStrategy::Standalone, None)
}

fn current_systemd_service_unit() -> Option<String> {
    std::fs::read_to_string("/proc/self/cgroup")
        .ok()
        .and_then(|cgroup| service_unit_from_cgroup(&cgroup))
        .or_else(|| {
            service_main_pid(SERVICE_UNIT)
                .is_some_and(|pid| pid == std::process::id())
                .then(|| SERVICE_UNIT.to_string())
        })
}

fn openrc_service_running() -> bool {
    if !Path::new("/etc/init.d").join(SERVICE_NAME).is_file() || !command_exists("rc-service") {
        return false;
    }
    let mut command = Command::new("rc-service");
    command.args([SERVICE_NAME, "status"]);
    run_command_with_timeout(command, SERVICE_DETECTION_TIMEOUT)
        .is_ok_and(|output| output.status.success())
}

fn command_exists(command: &str) -> bool {
    std::env::var_os("PATH").is_some_and(|paths| {
        std::env::split_paths(&paths).any(|directory| directory.join(command).is_file())
    })
}

fn service_unit_from_cgroup(cgroup: &str) -> Option<String> {
    cgroup
        .lines()
        .filter_map(|line| line.rsplit_once(':').map(|(_, path)| path))
        .filter_map(|path| path.rsplit('/').find(|component| !component.is_empty()))
        .find(|component| component.ends_with(".service"))
        .map(str::to_string)
}

fn service_main_pid(unit: &str) -> Option<u32> {
    let mut command = Command::new("systemctl");
    command.args(["show", "--property=MainPID", "--value", unit]);
    let output = run_command_with_timeout(command, SERVICE_DETECTION_TIMEOUT).ok()?;
    if !output.status.success() {
        return None;
    }
    String::from_utf8(output.stdout)
        .ok()?
        .trim()
        .parse::<u32>()
        .ok()
        .filter(|pid| *pid > 0)
}

pub fn schedule_upgrade_restart(
    task_id: &str,
    target_commit: &str,
    config_dir: &Path,
    health_addr: SocketAddr,
) -> Result<String, SelfUpdateError> {
    let (strategy, service_unit) = detect_restart_target();
    launch_helper(UpdateHelperSpec {
        operation_id: new_operation_id(),
        task_id: Some(task_id.to_string()),
        mode: HelperMode::InstallStaged,
        strategy,
        service_unit,
        parent_pid: std::process::id(),
        health_addr: loopback_health_addr(health_addr),
        expected_commit: Some(target_commit.to_string()),
        previous_commit: None,
        config_dir: config_dir.to_path_buf(),
        server_args: std::env::args().skip(1).collect(),
        install_path: BINARY_INSTALL_PATH.into(),
        staging_path: BINARY_STAGING_PATH.into(),
        rollback_path: BINARY_ROLLBACK_PATH.into(),
    })
}

pub fn restart_from_detected_service(
    config_dir: &Path,
    health_addr: SocketAddr,
) -> Result<RestartSchedule, SelfUpdateError> {
    if is_containerized() {
        return Err(SelfUpdateError::Forbidden(
            "in-process restart is disabled in containers; restart the container instead".into(),
        ));
    }
    let pending = pending_upgrade(config_dir);
    let current_exe = std::env::current_exe().map_err(|error| {
        SelfUpdateError::Internal(format!("resolve current executable failed: {error}"))
    })?;
    let install_path = restart_install_path(pending.is_some(), current_exe);
    let (strategy, service_unit) = detect_restart_target();
    let operation_id = new_operation_id();
    let command = launch_helper(UpdateHelperSpec {
        operation_id: operation_id.clone(),
        task_id: pending.as_ref().map(|value| value.0.clone()),
        mode: if pending.is_some() {
            HelperMode::InstallStaged
        } else {
            HelperMode::RestartOnly
        },
        strategy,
        service_unit,
        parent_pid: std::process::id(),
        health_addr: loopback_health_addr(health_addr),
        expected_commit: pending
            .map(|value| value.1)
            .or_else(|| Some(crate::build_info::build_info().commit_id.to_string())),
        previous_commit: None,
        config_dir: config_dir.to_path_buf(),
        server_args: std::env::args().skip(1).collect(),
        install_path,
        staging_path: BINARY_STAGING_PATH.into(),
        rollback_path: BINARY_ROLLBACK_PATH.into(),
    })?;
    Ok(RestartSchedule {
        operation_id,
        command,
    })
}

fn restart_install_path(has_pending_upgrade: bool, current_exe: PathBuf) -> PathBuf {
    if has_pending_upgrade {
        PathBuf::from(BINARY_INSTALL_PATH)
    } else {
        current_exe
    }
}

fn pending_upgrade(config_dir: &Path) -> Option<(String, String)> {
    pending_upgrade_at(config_dir, Path::new(BINARY_STAGING_PATH))
}

fn pending_upgrade_at(config_dir: &Path, staging_path: &Path) -> Option<(String, String)> {
    if !staging_path.is_file() {
        return None;
    }
    let snapshot: crate::self_update::upgrade::UpgradeStatusSnapshot =
        serde_json::from_slice(&std::fs::read(config_dir.join("upgrade-state.json")).ok()?).ok()?;
    if snapshot.status != crate::self_update::upgrade::UpgradeStatus::Success
        || !snapshot.restart_pending
    {
        return None;
    }
    let task_id = snapshot.task_id;
    let target_commit = snapshot.target_commit_id?;
    (!task_id.is_empty() && !target_commit.is_empty()).then_some((task_id, target_commit))
}

pub fn rollback_from_backup_and_restart(
    config_dir: &Path,
    health_addr: SocketAddr,
) -> Result<String, SelfUpdateError> {
    if !Path::new(BINARY_ROLLBACK_PATH).exists() {
        return Err(SelfUpdateError::Forbidden(format!(
            "rollback backup not found at {BINARY_ROLLBACK_PATH}"
        )));
    }
    let (strategy, service_unit) = detect_restart_target();
    launch_helper(UpdateHelperSpec {
        operation_id: new_operation_id(),
        task_id: None,
        mode: HelperMode::Rollback,
        strategy,
        service_unit,
        parent_pid: std::process::id(),
        health_addr: loopback_health_addr(health_addr),
        expected_commit: None,
        previous_commit: None,
        config_dir: config_dir.to_path_buf(),
        server_args: std::env::args().skip(1).collect(),
        install_path: BINARY_INSTALL_PATH.into(),
        staging_path: BINARY_STAGING_PATH.into(),
        rollback_path: BINARY_ROLLBACK_PATH.into(),
    })
}

fn launch_helper(mut spec: UpdateHelperSpec) -> Result<String, SelfUpdateError> {
    spec.previous_commit = Some(crate::build_info::build_info().commit_id.to_owned());
    crate::logging::ensure_log_dir(&spec.config_dir).map_err(|error| {
        SelfUpdateError::Internal(format!(
            "initialize restart log directory under {} failed: {error}",
            spec.config_dir.display()
        ))
    })?;
    let now = chrono::Utc::now().to_rfc3339();
    write_json_atomic(
        &spec.config_dir.join(RESTART_OPERATION_FILENAME),
        &RestartOperationSnapshot {
            operation_id: spec.operation_id.clone(),
            status: "running".into(),
            stage: "helper_spawning".into(),
            strategy: spec.strategy,
            old_pid: spec.parent_pid,
            new_pid: None,
            requested_at: now.clone(),
            updated_at: now,
            message: "restart helper is being launched".into(),
            failure_code: None,
            exit_code: None,
            diagnostic: None,
        },
    )?;
    let spec_path = spec.config_dir.join(HELPER_SPEC_FILENAME);
    write_json_atomic(&spec_path, &spec)?;
    let current_exe = std::env::current_exe().map_err(|err| {
        SelfUpdateError::Internal(format!("resolve current executable failed: {err}"))
    })?;
    let command_label = format!(
        "{} self-update-helper --spec {}",
        current_exe.display(),
        spec_path.display()
    );

    if let Err(error) = spawn_detached_helper(&spec, &current_exe, &spec_path) {
        if read_restart_operation(&spec.config_dir).is_some_and(|operation| {
            operation.operation_id == spec.operation_id && operation.status == "running"
        }) {
            let _ = update_restart_operation(
                &spec.config_dir,
                &spec.operation_id,
                "failed",
                "helper_spawn_failed",
                error.to_string(),
                None,
            );
        }
        return Err(error);
    }
    Ok(command_label)
}

fn spawn_detached_helper(
    spec: &UpdateHelperSpec,
    current_exe: &Path,
    spec_path: &Path,
) -> Result<(), SelfUpdateError> {
    match spec.strategy {
        RestartStrategy::Systemd => {
            let suffix = spec
                .task_id
                .as_deref()
                .unwrap_or("manual")
                .chars()
                .take(12)
                .collect::<String>();
            let transient_unit = format!("tokenswitch-client-update-{suffix}");
            let mut command = Command::new("systemd-run");
            command
                .args(["--quiet", "--collect", "--property=Type=exec"])
                .arg(format!("--unit={transient_unit}"))
                .arg(current_exe)
                .arg("self-update-helper")
                .arg("--spec")
                .arg(spec_path);
            let launch = run_command_with_timeout(command, SERVICE_COMMAND_TIMEOUT);
            if launch.as_ref().is_ok_and(|output| output.status.success())
                && wait_for_helper_start_confirmation(spec, Duration::from_secs(2))
            {
                return Ok(());
            }
            if helper_start_confirmed(spec) {
                return Ok(());
            }
            stop_transient_helper(&transient_unit);
            Err(match launch {
                Ok(output) if output.status.success() => SelfUpdateError::Internal(
                    "systemd update helper did not confirm startup within 2s".into(),
                ),
                Ok(output) => SelfUpdateError::Internal(format!(
                    "systemd-run update helper exited with {}",
                    output.status
                )),
                Err(error) => SelfUpdateError::Internal(format!(
                    "launch systemd update helper failed: {error}"
                )),
            })
        }
        RestartStrategy::OpenRc | RestartStrategy::Standalone => {
            use std::os::unix::process::CommandExt;

            let helper_log_path = crate::logging::restart_helper_log_path(&spec.config_dir);
            let helper_log = crate::logging::open_log_append(&helper_log_path).map_err(|err| {
                SelfUpdateError::Internal(format!(
                    "open restart helper log {} failed: {err}",
                    helper_log_path.display()
                ))
            })?;
            let helper_error_log = helper_log.try_clone().map_err(|err| {
                SelfUpdateError::Internal(format!("clone restart helper log failed: {err}"))
            })?;
            let mut command = Command::new(current_exe);
            command
                .arg("self-update-helper")
                .arg("--spec")
                .arg(spec_path)
                .stdin(Stdio::null())
                .stdout(Stdio::from(helper_log))
                .stderr(Stdio::from(helper_error_log));
            unsafe {
                command.pre_exec(|| {
                    if libc::setsid() == -1 {
                        return Err(std::io::Error::last_os_error());
                    }
                    Ok(())
                });
            }
            let mut child = command.spawn().map_err(|err| {
                SelfUpdateError::Internal(format!("spawn update helper failed: {err}"))
            })?;
            let deadline = Instant::now() + Duration::from_secs(2);
            while Instant::now() < deadline {
                if helper_start_confirmed(spec) {
                    return Ok(());
                }
                if let Some(status) = child.try_wait().map_err(|err| {
                    SelfUpdateError::Internal(format!("inspect update helper failed: {err}"))
                })? {
                    return Err(SelfUpdateError::Internal(format!(
                        "update helper exited before startup confirmation with {status}; see {}",
                        helper_log_path.display()
                    )));
                }
                std::thread::sleep(Duration::from_millis(25));
            }
            let _ = child.kill();
            Err(SelfUpdateError::Internal(format!(
                "update helper did not confirm startup within 2s; see {}",
                helper_log_path.display()
            )))
        }
    }
}

fn helper_start_confirmed(spec: &UpdateHelperSpec) -> bool {
    read_restart_operation(&spec.config_dir).is_some_and(|operation| {
        operation.operation_id == spec.operation_id
            && operation.status == "running"
            && operation.stage != "helper_spawning"
    })
}

fn wait_for_helper_start_confirmation(spec: &UpdateHelperSpec, timeout: Duration) -> bool {
    let deadline = Instant::now() + timeout;
    while Instant::now() < deadline {
        if helper_start_confirmed(spec) {
            return true;
        }
        std::thread::sleep(Duration::from_millis(25));
    }
    helper_start_confirmed(spec)
}

fn stop_transient_helper(unit: &str) {
    let mut command = Command::new("systemctl");
    command.args(["stop", "--no-block", unit]);
    let _ = run_command_with_timeout(command, SERVICE_DETECTION_TIMEOUT);
}

pub fn run_update_helper(spec_path: &Path) -> anyhow::Result<()> {
    let bytes = std::fs::read(spec_path)?;
    let spec: UpdateHelperSpec = serde_json::from_slice(&bytes)?;
    let result = run_update_helper_inner(spec_path, &spec);
    if let Err(error) = &result {
        if read_restart_operation(&spec.config_dir)
            .is_some_and(|operation| operation.status == "running")
        {
            let _ = update_restart_operation(
                &spec.config_dir,
                &spec.operation_id,
                "failed",
                "helper_failed",
                format!("restart helper failed: {error}"),
                None,
            );
        }
        if let Some(task_id) = spec.task_id.as_deref() {
            let _ = crate::self_update::upgrade::record_helper_outcome(
                &spec.config_dir,
                task_id,
                false,
                &format!("update helper failed: {error}"),
            );
        }
    }
    result
}

fn run_update_helper_inner(spec_path: &Path, spec: &UpdateHelperSpec) -> anyhow::Result<()> {
    run_update_helper_inner_with_timeout(spec_path, spec, health_timeout_for(&spec.config_dir))
}

/// Stopping a replacement that is still migrating would leave the Server down
/// (a restart-only helper has nothing to roll back to), so wait longer when
/// the next start will commit or roll forward the SQLite authority.
fn health_timeout_for(config_dir: &Path) -> Duration {
    use crate::repository::server_sqlite;
    let request_pending = server_sqlite::read_activation_request(config_dir)
        .ok()
        .flatten()
        .is_some_and(|request| request.status == server_sqlite::ActivationRequestStatus::Pending);
    let roll_forward = server_sqlite::read_marker(config_dir)
        .ok()
        .flatten()
        .is_some_and(|marker| marker.authority == server_sqlite::AuthorityState::Prepared);
    if request_pending || roll_forward {
        MIGRATION_HEALTH_TIMEOUT
    } else {
        HEALTH_TIMEOUT
    }
}

fn run_update_helper_inner_with_timeout(
    spec_path: &Path,
    spec: &UpdateHelperSpec,
    health_timeout: Duration,
) -> anyhow::Result<()> {
    let task_deadline = Instant::now() + TOTAL_RESTART_TIMEOUT;
    update_restart_operation(
        &spec.config_dir,
        &spec.operation_id,
        "running",
        "helper_started",
        "detached restart helper started",
        None,
    )?;
    std::thread::sleep(Duration::from_secs(2));

    let rollback_source = match spec.mode {
        HelperMode::InstallStaged => Some(spec.rollback_path.clone()),
        HelperMode::Rollback => {
            let current_backup = spec.staging_path.with_extension("rollback-current");
            std::fs::copy(&spec.install_path, &current_backup)?;
            std::fs::copy(&spec.rollback_path, &spec.staging_path)?;
            Some(current_backup)
        }
        HelperMode::RestartOnly => None,
    };

    stop_process(spec, task_deadline)?;
    if !matches!(spec.mode, HelperMode::RestartOnly) {
        if let Err(error) = install_staged_binary(&spec.staging_path, &spec.install_path) {
            let recovery = start_process(spec, task_deadline)
                .map(|_| "previous binary restarted".to_string())
                .unwrap_or_else(|restart_error| {
                    format!("previous binary restart also failed: {restart_error}")
                });
            anyhow::bail!("install staged binary failed: {error}; {recovery}");
        }
    }
    let (mut started_process, restart_error) = match start_process(spec, task_deadline) {
        Ok(child) => (child, None),
        Err(error) => (None, Some(error)),
    };

    let replacement_result = match restart_error.as_ref() {
        Some(error) => Err(ReplacementFailure {
            failure_code: "replacement_start_failed".into(),
            stage: "replacement_start".into(),
            exit_code: None,
            diagnostic: bounded_diagnostic(&format!("restart failed: {error}")),
        }),
        None => wait_for_expected_version(
            spec,
            started_process.as_mut(),
            spec.expected_commit.as_deref(),
            Some(spec.parent_pid),
            health_timeout.min(task_deadline.saturating_duration_since(Instant::now())),
        ),
    };
    if let Ok(new_pid) = replacement_result {
        update_restart_operation(
            &spec.config_dir,
            &spec.operation_id,
            "success",
            "health_check_passed",
            "replacement process passed health and version checks",
            Some(new_pid),
        )?;
        if let Some(task_id) = spec.task_id.as_deref() {
            crate::self_update::upgrade::record_helper_outcome(
                &spec.config_dir,
                task_id,
                true,
                "new binary passed health and version checks",
            )?;
        }
        let _ = std::fs::remove_file(spec_path);
        return Ok(());
    }

    let replacement_failure =
        replacement_result.expect_err("failed replacement must carry probe or restart diagnostics");
    let replacement_error = replacement_failure.to_string();
    update_restart_operation(
        &spec.config_dir,
        &spec.operation_id,
        "failed",
        "replacement_failed",
        &replacement_error,
        None,
    )?;
    update_restart_failure(&spec.config_dir, &spec.operation_id, &replacement_failure)?;
    if let Some(task_id) = spec.task_id.as_deref() {
        crate::self_update::upgrade::record_helper_outcome_with_diagnostic(
            &spec.config_dir,
            task_id,
            false,
            &format!("replacement failed: {replacement_error}; attempting rollback"),
            Some(replacement_failure.upgrade_diagnostic()),
        )?;
    }
    stop_replacement_process(spec, started_process.as_mut(), task_deadline).map_err(|error| {
        anyhow::anyhow!(
            "replacement failed: {replacement_error}; stopping replacement failed: {error}"
        )
    })?;
    let (rollback_stage, rollback_result) =
        match rollback_source.as_deref().filter(|path| path.exists()) {
            Some(source) => match (|| -> anyhow::Result<()> {
                std::fs::copy(source, &spec.staging_path)?;
                install_staged_binary(&spec.staging_path, &spec.install_path)?;
                let mut rollback_process = start_process(spec, task_deadline)?;
                wait_for_expected_version(
                    spec,
                    rollback_process.as_mut(),
                    spec.previous_commit.as_deref(),
                    started_process.as_ref().map(std::process::Child::id),
                    HEALTH_TIMEOUT.min(task_deadline.saturating_duration_since(Instant::now())),
                )
                .map(|_| ())
                .map_err(anyhow::Error::msg)
            })() {
                Ok(()) => (
                    "rollback_succeeded",
                    "rollback passed health checks".to_string(),
                ),
                Err(error) => ("rollback_failed", format!("rollback failed: {error}")),
            },
            None => (
                "rollback_unavailable",
                "rollback was not available".to_string(),
            ),
        };
    let final_message = format!("replacement failed: {replacement_error}; {rollback_result}");
    let _ = update_restart_operation(
        &spec.config_dir,
        &spec.operation_id,
        "failed",
        rollback_stage,
        &final_message,
        None,
    );
    if let Some(task_id) = spec.task_id.as_deref() {
        crate::self_update::upgrade::record_helper_outcome(
            &spec.config_dir,
            task_id,
            false,
            &final_message,
        )?;
    }
    anyhow::bail!(final_message)
}

fn stop_process(spec: &UpdateHelperSpec, deadline: Instant) -> anyhow::Result<()> {
    update_restart_operation(
        &spec.config_dir,
        &spec.operation_id,
        "running",
        "old_process_exiting",
        format!("requesting process {} to exit", spec.parent_pid),
        None,
    )?;
    match spec.strategy {
        RestartStrategy::Systemd => {
            let unit = spec
                .service_unit
                .as_deref()
                .ok_or_else(|| anyhow::anyhow!("systemd stop target is missing"))?;
            run_service_command("systemctl", &["stop", unit], deadline)?;
        }
        RestartStrategy::OpenRc => {
            let service = spec
                .service_unit
                .as_deref()
                .ok_or_else(|| anyhow::anyhow!("OpenRC stop target is missing"))?;
            run_service_command("rc-service", &[service, "stop"], deadline)?;
        }
        RestartStrategy::Standalone => {
            signal_process(spec.parent_pid, libc::SIGTERM)?;
        }
    }
    let remaining = deadline.saturating_duration_since(Instant::now());
    let forced = wait_for_process_exit_with_timeouts(
        spec.parent_pid,
        PROCESS_GRACEFUL_TIMEOUT.min(remaining.saturating_sub(PROCESS_KILL_TIMEOUT)),
        PROCESS_KILL_TIMEOUT.min(remaining),
    )?;
    update_restart_operation(
        &spec.config_dir,
        &spec.operation_id,
        "running",
        "old_process_stopped",
        if forced {
            format!(
                "process {} exceeded the graceful shutdown deadline and was killed",
                spec.parent_pid
            )
        } else {
            format!("process {} stopped cleanly", spec.parent_pid)
        },
        None,
    )?;
    Ok(())
}

fn start_process(
    spec: &UpdateHelperSpec,
    deadline: Instant,
) -> anyhow::Result<Option<std::process::Child>> {
    anyhow::ensure!(Instant::now() < deadline, "restart task deadline exhausted");
    let child = match spec.strategy {
        RestartStrategy::Systemd => {
            let unit = spec
                .service_unit
                .as_deref()
                .ok_or_else(|| anyhow::anyhow!("systemd start target is missing"))?;
            run_service_command("systemctl", &["start", unit], deadline)?;
            None
        }
        RestartStrategy::OpenRc => {
            let service = spec
                .service_unit
                .as_deref()
                .ok_or_else(|| anyhow::anyhow!("OpenRC start target is missing"))?;
            run_service_command("rc-service", &[service, "start"], deadline)?;
            None
        }
        RestartStrategy::Standalone => {
            crate::logging::ensure_log_dir(&spec.config_dir)?;
            let log_path = crate::logging::process_log_path(&spec.config_dir);
            let log = crate::logging::open_log_append(&log_path)?;
            let err_log = log.try_clone()?;
            let child = Command::new(&spec.install_path)
                .args(&spec.server_args)
                .stdin(Stdio::null())
                .stdout(Stdio::from(log))
                .stderr(Stdio::from(err_log))
                .spawn()?;
            Some(child)
        }
    };
    let child_pid = child.as_ref().map(std::process::Child::id);
    update_restart_operation(
        &spec.config_dir,
        &spec.operation_id,
        "running",
        "replacement_started",
        match spec.strategy {
            RestartStrategy::Systemd => "systemd service started; waiting for health checks".into(),
            RestartStrategy::OpenRc => "OpenRC service started; waiting for health checks".into(),
            RestartStrategy::Standalone => format!(
                "replacement process {} started; waiting for health checks",
                child_pid.unwrap_or_default()
            ),
        },
        child_pid,
    )?;
    Ok(child)
}

fn stop_replacement_process(
    spec: &UpdateHelperSpec,
    child: Option<&mut std::process::Child>,
    deadline: Instant,
) -> anyhow::Result<()> {
    match spec.strategy {
        RestartStrategy::Systemd => {
            if let Some(unit) = spec.service_unit.as_deref() {
                run_service_command("systemctl", &["stop", unit], deadline)?;
            }
        }
        RestartStrategy::OpenRc => {
            if let Some(service) = spec.service_unit.as_deref() {
                run_service_command("rc-service", &[service, "stop"], deadline)?;
            }
        }
        RestartStrategy::Standalone => {
            if let Some(child) = child {
                if child.try_wait()?.is_none() {
                    child.kill()?;
                }
                let kill_deadline = (Instant::now() + PROCESS_KILL_TIMEOUT).min(deadline);
                while child.try_wait()?.is_none() {
                    anyhow::ensure!(
                        Instant::now() < kill_deadline,
                        "replacement process remained active after SIGKILL"
                    );
                    std::thread::sleep(Duration::from_millis(50));
                }
            }
        }
    }
    // Managed services can report a successful stop while a child is draining.
    if let Some(progress) = read_startup_progress(spec, None, None, 0) {
        let pid = progress.process_id;
        let remaining = deadline.saturating_duration_since(Instant::now());
        wait_for_process_exit_with_timeouts(
            pid,
            Duration::ZERO,
            PROCESS_KILL_TIMEOUT.min(remaining),
        )?;
    }
    Ok(())
}

fn run_service_command(program: &str, args: &[&str], task_deadline: Instant) -> anyhow::Result<()> {
    anyhow::ensure!(
        Instant::now() < task_deadline,
        "restart task deadline exhausted"
    );
    let mut child = Command::new(program).args(args).spawn()?;
    let deadline = (Instant::now() + SERVICE_COMMAND_TIMEOUT).min(task_deadline);
    loop {
        if let Some(status) = child.try_wait()? {
            anyhow::ensure!(
                status.success(),
                "{program} {} exited with {status}",
                args.join(" ")
            );
            return Ok(());
        }
        if Instant::now() >= deadline {
            let _ = child.kill();
            while child.try_wait()?.is_none() && Instant::now() < task_deadline {
                std::thread::sleep(Duration::from_millis(50));
            }
            anyhow::bail!(
                "{program} {} timed out after {}s",
                args.join(" "),
                SERVICE_COMMAND_TIMEOUT.as_secs()
            );
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}

pub(crate) fn signal_process(pid: u32, signal: i32) -> anyhow::Result<()> {
    let proc_dir = PathBuf::from(format!("/proc/{pid}"));
    if !process_is_active(&proc_dir) {
        return Ok(());
    }
    let pid = i32::try_from(pid).map_err(|_| anyhow::anyhow!("process id is out of range"))?;
    let result = unsafe { libc::kill(pid, signal) };
    if result == 0 {
        return Ok(());
    }
    let error = std::io::Error::last_os_error();
    if error.raw_os_error() == Some(libc::ESRCH) {
        return Ok(());
    }
    Err(error.into())
}

fn wait_for_process_exit_with_timeouts(
    pid: u32,
    graceful_timeout: Duration,
    kill_timeout: Duration,
) -> anyhow::Result<bool> {
    let proc_dir = PathBuf::from(format!("/proc/{pid}"));
    let graceful_deadline = Instant::now() + graceful_timeout;
    while Instant::now() < graceful_deadline && process_is_active(&proc_dir) {
        std::thread::sleep(Duration::from_millis(200));
    }
    if !process_is_active(&proc_dir) {
        return Ok(false);
    }

    signal_process(pid, libc::SIGKILL)?;
    let kill_deadline = Instant::now() + kill_timeout;
    while Instant::now() < kill_deadline && process_is_active(&proc_dir) {
        std::thread::sleep(Duration::from_millis(100));
    }
    anyhow::ensure!(
        !process_is_active(&proc_dir),
        "current server process remained active after SIGKILL"
    );
    Ok(true)
}

pub(crate) fn process_is_active(proc_dir: &Path) -> bool {
    match std::fs::read_to_string(proc_dir.join("stat")) {
        Ok(stat) => process_stat_is_active(&stat),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => false,
        Err(_) => proc_dir.exists(),
    }
}

fn process_stat_is_active(stat: &str) -> bool {
    stat.rsplit_once(") ")
        .and_then(|(_, rest)| rest.chars().next())
        .is_some_and(|state| !matches!(state, 'Z' | 'X' | 'x'))
}

fn install_staged_binary(staging: &Path, install: &Path) -> anyhow::Result<()> {
    use std::os::unix::fs::PermissionsExt;

    anyhow::ensure!(staging.exists(), "staged binary is missing");
    let mut permissions = std::fs::metadata(staging)?.permissions();
    permissions.set_mode(0o755);
    std::fs::set_permissions(staging, permissions)?;
    std::fs::rename(staging, install)?;
    if let Some(parent) = install.parent() {
        std::fs::File::open(parent)?.sync_all()?;
    }
    Ok(())
}

fn wait_for_expected_version(
    spec: &UpdateHelperSpec,
    mut child: Option<&mut std::process::Child>,
    expected_commit: Option<&str>,
    replaced_pid: Option<u32>,
    timeout: Duration,
) -> Result<u32, ReplacementFailure> {
    let deadline = Instant::now() + timeout;
    let started_at_ms = crate::infra::time::now_ms();
    let expected_pid = child.as_ref().map(|child| child.id());
    let mut last_error = "version endpoint did not respond".to_string();
    let mut last_progress: Option<(String, String, u64)> = None;
    let mut last_advance = Instant::now();
    let mut last_phase = "health_check".to_owned();
    let mut stalled = false;
    let mut initialization_failed = false;
    while Instant::now() < deadline {
        if let Some(failure) = replacement_exited(spec, child.as_deref_mut()) {
            return Err(
                failure.with_startup_phase(last_progress.as_ref().map(|_| last_phase.as_str()))
            );
        }
        if let Some(progress) =
            read_startup_progress(spec, expected_pid, expected_commit, started_at_ms)
        {
            let key = (
                progress.instance_id.clone(),
                progress.stage.clone(),
                progress.completed,
            );
            if last_progress.as_ref() != Some(&key) {
                last_advance = Instant::now();
                last_phase = progress.stage.clone();
                let _ = update_restart_operation(
                    &spec.config_dir,
                    &spec.operation_id,
                    "running",
                    "replacement_startup",
                    format!(
                        "startup stage {} processed {} after {}ms",
                        progress.stage, progress.completed, progress.elapsed_ms
                    ),
                    Some(progress.process_id),
                );
                last_progress = Some(key);
            }
            if progress.status == "failed" {
                last_error = format!("replacement initialization failed in {}", progress.stage);
                initialization_failed = true;
                break;
            }
            if progress.status == "starting" && last_advance.elapsed() >= STARTUP_IDLE_TIMEOUT {
                stalled = true;
                break;
            }
        }
        match probe_replacement_ready(
            spec.health_addr,
            expected_commit,
            replaced_pid,
            expected_pid,
            deadline,
        ) {
            Ok(pid) => return Ok(pid),
            Err(error) => last_error = error,
        }
        let remaining = deadline.saturating_duration_since(Instant::now());
        std::thread::sleep(Duration::from_secs(1).min(remaining));
    }
    if let Some(failure) = replacement_exited(spec, child) {
        return Err(failure.with_startup_phase(last_progress.as_ref().map(|_| last_phase.as_str())));
    }
    Err(ReplacementFailure {
        failure_code: if initialization_failed {
            "startup_failed"
        } else if stalled {
            "startup_stalled"
        } else {
            "health_check_timeout"
        }
        .into(),
        stage: last_phase,
        exit_code: None,
        diagnostic: bounded_diagnostic(&format!(
            "health/version checks timed out after {}s; last probe: {last_error}",
            timeout.as_secs()
        )),
    })
}

fn read_startup_progress(
    spec: &UpdateHelperSpec,
    expected_pid: Option<u32>,
    expected_commit: Option<&str>,
    since_ms: u128,
) -> Option<crate::infra::startup::StartupProgress> {
    let file =
        std::fs::File::open(spec.config_dir.join(crate::infra::startup::PROGRESS_FILE)).ok()?;
    let progress: crate::infra::startup::StartupProgress =
        serde_json::from_reader(file.take(16 * 1024)).ok()?;
    if progress.started_at_ms.saturating_add(1000) < since_ms
        || progress.process_id == spec.parent_pid
        || expected_pid.is_some_and(|pid| pid != progress.process_id)
        || expected_commit.is_some_and(|commit| !commits_match(&progress.commit_id, commit))
        || progress.process_start_ticks.is_none()
        || progress.process_start_ticks
            != crate::infra::startup::process_start_ticks(progress.process_id)
        || !process_is_active(&PathBuf::from(format!("/proc/{}", progress.process_id)))
    {
        return None;
    }
    Some(progress)
}

fn probe_replacement_ready(
    addr: SocketAddr,
    expected_commit: Option<&str>,
    replaced_pid: Option<u32>,
    expected_pid: Option<u32>,
    deadline: Instant,
) -> Result<u32, String> {
    let pid = probe_version_pid(addr, expected_commit, replaced_pid, deadline)?;
    if expected_pid.is_some_and(|expected| expected != pid) {
        return Err("version endpoint belongs to a different replacement process".into());
    }
    let ready = probe_json(addr, "/ready", deadline)?;
    if ready.get("ok").and_then(serde_json::Value::as_bool) != Some(true) {
        return Err("replacement has not completed local recovery".into());
    }
    if ready
        .get("processId")
        .and_then(serde_json::Value::as_u64)
        .is_some_and(|ready_pid| ready_pid != u64::from(pid))
    {
        return Err("readiness endpoint belongs to a different process".into());
    }
    let confirmed = probe_json(addr, "/version", deadline)?;
    if confirmed
        .get("processId")
        .and_then(serde_json::Value::as_u64)
        != Some(u64::from(pid))
    {
        return Err("replacement changed during readiness probe".into());
    }
    if expected_commit.is_some_and(|commit| {
        !commits_match(
            confirmed
                .get("commitId")
                .and_then(serde_json::Value::as_str)
                .unwrap_or_default(),
            commit,
        )
    }) {
        return Err("replacement version changed during readiness probe".into());
    }
    if let Some(instance) = ready.get("processInstanceId") {
        if confirmed.get("processInstanceId") != Some(instance) {
            return Err("replacement instance changed during readiness probe".into());
        }
    }
    Ok(pid)
}

fn replacement_exited(
    spec: &UpdateHelperSpec,
    child: Option<&mut std::process::Child>,
) -> Option<ReplacementFailure> {
    match spec.strategy {
        RestartStrategy::Standalone => {
            let child = child?;
            let status = child.try_wait().ok()??;
            let exit_code = status.code();
            let log_tail = process_log_diagnostic(&spec.config_dir);
            Some(ReplacementFailure {
                failure_code: "replacement_exited".into(),
                stage: "replacement_startup".into(),
                exit_code,
                diagnostic: bounded_diagnostic(&format!(
                    "replacement exited with {status}{}",
                    log_tail
                        .as_deref()
                        .map(|value| format!("; startup log: {value}"))
                        .unwrap_or_default()
                )),
            })
        }
        RestartStrategy::Systemd | RestartStrategy::OpenRc => service_exit_failure(spec),
    }
}

fn service_exit_failure(spec: &UpdateHelperSpec) -> Option<ReplacementFailure> {
    let unit = spec.service_unit.as_deref()?;
    let (program, args): (&str, Vec<&str>) = match spec.strategy {
        RestartStrategy::Systemd => (
            "systemctl",
            vec![
                "show",
                unit,
                "--property=ActiveState,SubState,MainPID,ExecMainStatus",
            ],
        ),
        RestartStrategy::OpenRc => ("rc-service", vec![unit, "status"]),
        RestartStrategy::Standalone => return None,
    };
    let mut command = Command::new(program);
    command.args(&args);
    let output = run_command_with_timeout(command, SERVICE_DETECTION_TIMEOUT).ok()?;
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    match spec.strategy {
        RestartStrategy::Systemd => {
            match classify_systemd_service(output.status.success(), &text) {
                SystemdServiceState::RunningOrStarting | SystemdServiceState::Unknown => {
                    return None;
                }
                SystemdServiceState::Stopped => {}
            }
        }
        RestartStrategy::OpenRc if output.status.success() => return None,
        RestartStrategy::OpenRc => {}
        RestartStrategy::Standalone => return None,
    }
    let exit_code = text.lines().find_map(|line| {
        line.strip_prefix("ExecMainStatus=")
            .and_then(|value| value.trim().parse::<i32>().ok())
    });
    Some(ReplacementFailure {
        failure_code: "replacement_exited".into(),
        stage: "replacement_startup".into(),
        exit_code,
        diagnostic: bounded_diagnostic(&format!(
            "{} service is not running after start: {}",
            spec.strategy.label(),
            text.trim()
        )),
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SystemdServiceState {
    RunningOrStarting,
    Stopped,
    Unknown,
}

fn classify_systemd_service(command_succeeded: bool, output: &str) -> SystemdServiceState {
    if !command_succeeded {
        return SystemdServiceState::Unknown;
    }
    let active_state = systemd_property(output, "ActiveState");
    let sub_state = systemd_property(output, "SubState");
    let main_pid = systemd_property(output, "MainPID")
        .and_then(|value| value.parse::<u32>().ok())
        .unwrap_or_default();
    if active_state == Some("activating") || (active_state == Some("active") && main_pid > 0) {
        return SystemdServiceState::RunningOrStarting;
    }
    if matches!(active_state, Some("failed" | "inactive"))
        || matches!(sub_state, Some("failed" | "dead"))
    {
        return SystemdServiceState::Stopped;
    }
    SystemdServiceState::Unknown
}

fn systemd_property<'a>(output: &'a str, name: &str) -> Option<&'a str> {
    output
        .lines()
        .find_map(|line| line.trim().strip_prefix(name)?.strip_prefix('='))
        .map(str::trim)
}

fn process_log_diagnostic(config_dir: &Path) -> Option<String> {
    let path = crate::logging::process_log_path(config_dir);
    let lines = crate::logging::tail_file_lines(&path, 20).ok()?;
    (!lines.is_empty()).then(|| lines.join(" | "))
}

fn bounded_diagnostic(value: &str) -> String {
    const MAX_DIAGNOSTIC_BYTES: usize = 4_096;
    const TRUNCATED_SUFFIX: &str = "...[truncated]";
    let mut value = crate::logging::redact_sensitive_text(value)
        .trim()
        .replace(['\r', '\n'], " ");
    if value.len() > MAX_DIAGNOSTIC_BYTES {
        let mut boundary = MAX_DIAGNOSTIC_BYTES - TRUNCATED_SUFFIX.len();
        while !value.is_char_boundary(boundary) {
            boundary -= 1;
        }
        value.truncate(boundary);
        value.push_str(TRUNCATED_SUFFIX);
    }
    if value.is_empty() {
        "no diagnostic output".into()
    } else {
        value
    }
}

#[cfg(test)]
fn probe_version(
    addr: SocketAddr,
    expected_commit: Option<&str>,
    replaced_pid: Option<u32>,
) -> Result<(), String> {
    probe_version_pid(
        addr,
        expected_commit,
        replaced_pid,
        Instant::now() + Duration::from_secs(2),
    )
    .map(|_| ())
}

fn probe_version_pid(
    addr: SocketAddr,
    expected_commit: Option<&str>,
    replaced_pid: Option<u32>,
    deadline: Instant,
) -> Result<u32, String> {
    let value = probe_json(addr, "/version", deadline)?;
    let actual_pid = value
        .get("processId")
        .and_then(serde_json::Value::as_u64)
        .and_then(|pid| u32::try_from(pid).ok())
        .ok_or_else(|| "version response is missing processId".to_string())?;
    if let Some(replaced_pid) = replaced_pid {
        if actual_pid == replaced_pid {
            return Err(format!(
                "version endpoint is still served by previous process {replaced_pid}"
            ));
        }
    }
    if let Some(expected) = expected_commit {
        let actual = value
            .get("commitId")
            .and_then(serde_json::Value::as_str)
            .unwrap_or_default();
        if !commits_match(actual, expected) {
            return Err(format!(
                "version commit mismatch: expected {expected}, got {}",
                if actual.is_empty() {
                    "missing commitId"
                } else {
                    actual
                }
            ));
        }
    }
    Ok(actual_pid)
}

fn probe_json(
    addr: SocketAddr,
    path: &str,
    deadline: Instant,
) -> Result<serde_json::Value, String> {
    let timeout = Duration::from_secs(2).min(deadline.saturating_duration_since(Instant::now()));
    if timeout.is_zero() {
        return Err("restart task deadline exhausted".into());
    }
    let mut stream = TcpStream::connect_timeout(&addr, timeout)
        .map_err(|error| format!("connect {addr} failed: {error}"))?;
    stream
        .set_read_timeout(Some(timeout))
        .map_err(|error| error.to_string())?;
    stream
        .set_write_timeout(Some(timeout))
        .map_err(|error| error.to_string())?;
    stream
        .write_all(
            format!("GET {path} HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n")
                .as_bytes(),
        )
        .map_err(|error| error.to_string())?;
    let mut response = Vec::new();
    let mut buffer = [0_u8; 4096];
    loop {
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            return Err("restart task deadline exhausted while reading health response".into());
        }
        stream
            .set_read_timeout(Some(Duration::from_secs(2).min(remaining)))
            .map_err(|error| error.to_string())?;
        let count = stream
            .read(&mut buffer)
            .map_err(|error| error.to_string())?;
        if count == 0 {
            break;
        }
        if response.len().saturating_add(count) > 64 * 1024 {
            return Err("health response exceeds 64 KiB".into());
        }
        response.extend_from_slice(&buffer[..count]);
    }
    let response = String::from_utf8_lossy(&response);
    let (headers, body) = response
        .split_once("\r\n\r\n")
        .ok_or("health probe returned an invalid HTTP response")?;
    let status = headers.lines().next().unwrap_or_default();
    if !status.contains(" 200 ") {
        return Err(format!("{path} probe returned {status}"));
    }
    serde_json::from_str(body).map_err(|error| format!("parse {path} response failed: {error}"))
}

fn commits_match(actual: &str, expected: &str) -> bool {
    let actual = actual.trim().to_ascii_lowercase();
    let expected = expected.trim().to_ascii_lowercase();
    let prefix = actual.len().min(expected.len()).min(12);
    prefix >= 7 && actual[..prefix] == expected[..prefix]
}

fn loopback_health_addr(addr: SocketAddr) -> SocketAddr {
    if addr.ip().is_unspecified() {
        let ip = match addr.ip() {
            IpAddr::V4(_) => IpAddr::V4(Ipv4Addr::LOCALHOST),
            IpAddr::V6(_) => IpAddr::V6(std::net::Ipv6Addr::LOCALHOST),
        };
        SocketAddr::new(ip, addr.port())
    } else {
        addr
    }
}

pub(crate) fn write_json_atomic(
    path: &Path,
    value: &impl Serialize,
) -> Result<(), SelfUpdateError> {
    let bytes = serde_json::to_vec_pretty(value)
        .map_err(|err| SelfUpdateError::Internal(format!("serialize helper spec failed: {err}")))?;
    let tmp = path.with_extension(format!("json.{}.tmp", std::process::id()));
    let mut file = OpenOptions::new()
        .create(true)
        .truncate(true)
        .write(true)
        .open(&tmp)
        .map_err(|err| SelfUpdateError::Internal(format!("write helper spec failed: {err}")))?;
    file.write_all(&bytes)
        .and_then(|_| file.sync_all())
        .map_err(|err| SelfUpdateError::Internal(format!("flush helper spec failed: {err}")))?;
    std::fs::rename(&tmp, path)
        .map_err(|err| SelfUpdateError::Internal(format!("commit helper spec failed: {err}")))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::Arc;
    use std::thread;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn loopback_health_address_replaces_unspecified_ip() {
        assert_eq!(
            loopback_health_addr("0.0.0.0:15721".parse().unwrap()),
            "127.0.0.1:15721".parse().unwrap()
        );
    }

    #[test]
    fn commit_matching_accepts_full_and_short_ids() {
        assert!(commits_match(
            "c276bd37b4b6a31bd0d41e99c9b1feef388faf8f",
            "c276bd37b4b6"
        ));
        assert!(!commits_match("c276bd37b4b6", "aaaaaaaaaaaa"));
    }

    #[test]
    fn service_unit_is_read_from_current_process_cgroup() {
        assert_eq!(
            service_unit_from_cgroup("0::/system.slice/tokenswitch-client.service\n"),
            Some("tokenswitch-client.service".into())
        );
        assert_eq!(
            service_unit_from_cgroup("0::/user.slice/user-1000.slice/session-3.scope\n"),
            None
        );
        assert_eq!(
            service_unit_from_cgroup(
                "0::/user.slice/user-1000.slice/user@1000.service/session.slice/app.scope\n"
            ),
            None
        );
    }

    #[test]
    fn health_window_widens_only_while_a_migration_is_due() {
        use crate::repository::server_sqlite::{
            clear_activation_request, write_activation_request, ActivationRequest,
            ActivationRequestStatus,
        };
        let dir = std::env::temp_dir().join(format!(
            "tokenswitch-client-migration-health-{}",
            rand::random::<u64>()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        assert_eq!(health_timeout_for(&dir), HEALTH_TIMEOUT);
        let mut request = ActivationRequest {
            status: ActivationRequestStatus::Pending,
            requested_at_ms: 1,
            requested_by: "owner@example.com".into(),
            failed_at_ms: None,
            error: None,
        };
        write_activation_request(&dir, &request).unwrap();
        assert_eq!(health_timeout_for(&dir), MIGRATION_HEALTH_TIMEOUT);
        request.status = ActivationRequestStatus::Failed;
        write_activation_request(&dir, &request).unwrap();
        assert_eq!(health_timeout_for(&dir), HEALTH_TIMEOUT);
        clear_activation_request(&dir).unwrap();
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn restart_target_prefers_systemd_then_openrc() {
        assert_eq!(
            choose_restart_target(Some("custom.service".into()), true),
            (RestartStrategy::Systemd, Some("custom.service".into()))
        );
        assert_eq!(
            choose_restart_target(None, true),
            (RestartStrategy::OpenRc, Some(SERVICE_NAME.into()))
        );
        assert_eq!(
            choose_restart_target(None, false),
            (RestartStrategy::Standalone, None)
        );
    }

    #[test]
    fn stuck_process_is_killed_after_graceful_deadline() {
        let mut child = Command::new("sh")
            .args(["-c", "trap '' TERM; while :; do sleep 1; done"])
            .spawn()
            .unwrap();
        let pid = child.id();
        std::thread::sleep(Duration::from_millis(50));
        signal_process(pid, libc::SIGTERM).unwrap();

        let forced = wait_for_process_exit_with_timeouts(
            pid,
            Duration::from_millis(50),
            Duration::from_secs(1),
        )
        .unwrap();

        assert!(forced);
        let _ = child.wait();
    }

    #[test]
    fn external_command_timeout_is_bounded() {
        let mut command = Command::new("sh");
        command.args(["-c", "exec sleep 5"]);
        let started = Instant::now();

        let error = run_command_with_timeout(command, Duration::from_millis(50))
            .expect_err("stalled command must time out");

        assert_eq!(error.kind(), std::io::ErrorKind::TimedOut);
        assert!(started.elapsed() < Duration::from_secs(1));
    }

    #[test]
    fn external_command_timeout_preserves_success_output() {
        let mut command = Command::new("sh");
        command.args(["-c", "printf helper-ready"]);

        let output = run_command_with_timeout(command, Duration::from_secs(1)).unwrap();

        assert!(output.status.success());
        assert_eq!(output.stdout, b"helper-ready");
    }

    #[test]
    fn process_state_treats_zombies_as_stopped() {
        assert!(process_stat_is_active("123 (tokenswitch-client) S 1 2 3"));
        assert!(!process_stat_is_active("123 (tokenswitch-client) Z 1 2 3"));
        assert!(!process_stat_is_active("123 (tokenswitch-client) X 1 2 3"));
    }

    #[test]
    fn helper_diagnostic_bounds_are_utf8_safe_and_protocol_compatible() {
        let diagnostic = bounded_diagnostic(&format!(
            "Authorization: Bearer super-secret-token\n{}",
            "测\n".repeat(2_000)
        ));
        assert!(diagnostic.len() <= 4_096);
        assert!(diagnostic.ends_with("...[truncated]"));
        assert!(!diagnostic.contains('\r'));
        assert!(!diagnostic.contains('\n'));
        assert!(!diagnostic.contains("super-secret-token"));
    }

    #[test]
    fn systemd_activating_state_waits_for_health_check() {
        let output = "ActiveState=activating\nSubState=start-pre\nMainPID=0\nExecMainStatus=0\n";
        assert_eq!(
            classify_systemd_service(true, output),
            SystemdServiceState::RunningOrStarting
        );
    }

    #[test]
    fn systemd_only_reports_definitive_stops_as_exits() {
        assert_eq!(
            classify_systemd_service(
                true,
                "ActiveState=active\nSubState=running\nMainPID=42\nExecMainStatus=0\n"
            ),
            SystemdServiceState::RunningOrStarting
        );
        assert_eq!(
            classify_systemd_service(
                true,
                "ActiveState=failed\nSubState=failed\nMainPID=0\nExecMainStatus=1\n"
            ),
            SystemdServiceState::Stopped
        );
        assert_eq!(
            classify_systemd_service(
                true,
                "ActiveState=deactivating\nSubState=stop-sigterm\nMainPID=42\nExecMainStatus=0\n"
            ),
            SystemdServiceState::Unknown
        );
        assert_eq!(
            classify_systemd_service(
                false,
                "ActiveState=inactive\nSubState=dead\nMainPID=0\nExecMainStatus=1\n"
            ),
            SystemdServiceState::Unknown
        );
    }

    #[test]
    fn pending_upgrade_requires_success_and_restart_pending() {
        let dir = std::env::temp_dir().join(format!(
            "tokenswitch-pending-upgrade-test-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let staging = dir.join("tokenswitch-client.new");
        std::fs::write(&staging, b"staged").unwrap();
        let mut snapshot = crate::self_update::upgrade::UpgradeStatusSnapshot {
            task_id: "pending-task".into(),
            status: crate::self_update::upgrade::UpgradeStatus::Failed,
            restart_pending: true,
            logs: Vec::new(),
            target_commit_id: Some("abcdef012345".into()),
            failure: None,
            restart_after: false,
            updated_at: String::new(),
        };
        let state_path = dir.join("upgrade-state.json");
        std::fs::write(&state_path, serde_json::to_vec(&snapshot).unwrap()).unwrap();
        assert_eq!(pending_upgrade_at(&dir, &staging), None);

        snapshot.status = crate::self_update::upgrade::UpgradeStatus::Success;
        snapshot.restart_pending = false;
        std::fs::write(&state_path, serde_json::to_vec(&snapshot).unwrap()).unwrap();
        assert_eq!(pending_upgrade_at(&dir, &staging), None);

        snapshot.restart_pending = true;
        std::fs::write(&state_path, serde_json::to_vec(&snapshot).unwrap()).unwrap();
        assert_eq!(
            pending_upgrade_at(&dir, &staging),
            Some(("pending-task".into(), "abcdef012345".into()))
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn manual_restart_reexecutes_the_running_binary_path() {
        let running = PathBuf::from("/root/tokenswitch-client");
        assert_eq!(restart_install_path(false, running.clone()), running);
        assert_eq!(
            restart_install_path(true, PathBuf::from("/tmp/dev-binary")),
            PathBuf::from(BINARY_INSTALL_PATH)
        );
    }

    #[test]
    fn staged_install_renames_on_same_filesystem() {
        use std::os::unix::fs::PermissionsExt;

        let dir = std::env::temp_dir().join(format!(
            "tokenswitch-install-test-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let install = dir.join("tokenswitch-client");
        let staging = dir.join(".tokenswitch-client.new");
        std::fs::write(&install, b"old").unwrap();
        std::fs::write(&staging, b"new").unwrap();

        install_staged_binary(&staging, &install).unwrap();

        assert_eq!(std::fs::read(&install).unwrap(), b"new");
        assert!(!staging.exists());
        assert_ne!(
            std::fs::metadata(&install).unwrap().permissions().mode() & 0o100,
            0
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn version_probe_requires_expected_commit() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let server = thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut request = [0u8; 512];
            let _ = stream.read(&mut request);
            let body = r#"{"commitId":"c276bd37b4b6a31bd0d41e99c9b1feef388faf8f","processId":456}"#;
            write!(
                stream,
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                body.len(),
                body
            )
            .unwrap();
        });

        probe_version(addr, Some("c276bd37b4b6"), Some(123)).unwrap();
        server.join().unwrap();
    }

    #[test]
    fn version_probe_reports_actual_commit_on_mismatch() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let server = thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut request = [0u8; 512];
            let _ = stream.read(&mut request);
            let body = r#"{"commitId":"aaaaaaaaaaaa","processId":456}"#;
            write!(
                stream,
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                body.len(),
                body
            )
            .unwrap();
        });

        let error = probe_version(addr, Some("bbbbbbbbbbbb"), None)
            .expect_err("mismatched replacement must fail its version probe");
        assert!(error.contains("expected bbbbbbbbbbbb, got aaaaaaaaaaaa"));
        server.join().unwrap();
    }

    #[test]
    fn version_probe_rejects_previous_process_pid() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let server = thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut request = [0u8; 512];
            let _ = stream.read(&mut request);
            let body = r#"{"commitId":"c276bd37b4b6","processId":123}"#;
            write!(
                stream,
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                body.len(),
                body
            )
            .unwrap();
        });

        let error = probe_version(addr, Some("c276bd37b4b6"), Some(123))
            .expect_err("the previous process must not satisfy restart health checks");
        assert!(error.contains("still served by previous process 123"));
        server.join().unwrap();
    }

    #[test]
    fn replacement_health_timeout_has_a_structured_failure_code() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let health_addr = listener.local_addr().unwrap();
        drop(listener);
        let spec = UpdateHelperSpec {
            operation_id: "health-timeout".into(),
            task_id: None,
            mode: HelperMode::InstallStaged,
            strategy: RestartStrategy::Standalone,
            service_unit: None,
            parent_pid: u32::MAX,
            health_addr,
            expected_commit: Some("aabbccddeeff".into()),
            previous_commit: None,
            config_dir: std::env::temp_dir(),
            server_args: Vec::new(),
            install_path: PathBuf::from("/nonexistent/server"),
            staging_path: PathBuf::from("/nonexistent/server.new"),
            rollback_path: PathBuf::from("/nonexistent/server.bak"),
        };

        let failure = wait_for_expected_version(
            &spec,
            None,
            spec.expected_commit.as_deref(),
            None,
            Duration::from_millis(10),
        )
        .expect_err("unbound health address must time out");
        assert_eq!(failure.failure_code, "health_check_timeout");
        assert_eq!(failure.stage, "health_check");
        assert!(failure.diagnostic.contains("Connection refused"));
    }

    #[test]
    fn standalone_helper_rolls_back_exited_replacement_and_persists_diagnostics() {
        use std::os::unix::fs::PermissionsExt;

        let dir = std::env::temp_dir().join(format!(
            "tokenswitch-helper-rollback-test-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let install_path = dir.join("tokenswitch-client");
        let staging_path = dir.join(".tokenswitch-client.new");
        let rollback_path = dir.join("tokenswitch-client.bak");
        let spec_path = dir.join(HELPER_SPEC_FILENAME);
        let replacement_executable = b"#!/bin/sh\nexit 0\n";
        let rollback_executable = b"#!/bin/sh\nsleep 2\n";
        for (path, executable) in [
            (&install_path, rollback_executable.as_slice()),
            (&staging_path, replacement_executable.as_slice()),
            (&rollback_path, rollback_executable.as_slice()),
        ] {
            std::fs::write(path, executable).unwrap();
            let mut permissions = std::fs::metadata(path).unwrap().permissions();
            permissions.set_mode(0o755);
            std::fs::set_permissions(path, permissions).unwrap();
        }
        let task_id = "rollback-diagnostics";
        let snapshot = crate::self_update::upgrade::UpgradeStatusSnapshot {
            task_id: task_id.into(),
            status: crate::self_update::upgrade::UpgradeStatus::Running,
            restart_pending: false,
            logs: Vec::new(),
            target_commit_id: Some("bbbbbbbbbbbb".into()),
            failure: None,
            restart_after: true,
            updated_at: String::new(),
        };
        std::fs::write(
            dir.join("upgrade-state.json"),
            serde_json::to_vec_pretty(&snapshot).unwrap(),
        )
        .unwrap();

        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let health_addr = listener.local_addr().unwrap();
        let stop = Arc::new(AtomicBool::new(false));
        let stop_server = stop.clone();
        let server_dir = dir.clone();
        let server = thread::spawn(move || {
            while !stop_server.load(Ordering::SeqCst) {
                match listener.accept() {
                    Ok((mut stream, _)) => {
                        let mut request = [0u8; 512];
                        let _ = stream.read(&mut request);
                        let pid = read_restart_operation(&server_dir)
                            .and_then(|operation| operation.new_pid)
                            .unwrap_or(42);
                        let ready = String::from_utf8_lossy(&request).starts_with("GET /ready ");
                        let body = if ready {
                            serde_json::json!({"ok":true,"processId":pid}).to_string()
                        } else {
                            serde_json::json!({"commitId":"aaaaaaaaaaaa","processId":pid})
                                .to_string()
                        };
                        write!(
                            stream,
                            "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                            body.len(),
                            body
                        )
                        .unwrap();
                    }
                    Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                        thread::sleep(Duration::from_millis(10));
                    }
                    Err(error) => panic!("health listener failed: {error}"),
                }
            }
        });
        let operation_id = "test-restart-operation".to_string();
        write_json_atomic(
            &dir.join(RESTART_OPERATION_FILENAME),
            &RestartOperationSnapshot {
                operation_id: operation_id.clone(),
                status: "running".into(),
                stage: "helper_spawning".into(),
                strategy: RestartStrategy::Standalone,
                old_pid: u32::MAX,
                new_pid: None,
                requested_at: chrono::Utc::now().to_rfc3339(),
                updated_at: chrono::Utc::now().to_rfc3339(),
                message: "test".into(),
                failure_code: None,
                exit_code: None,
                diagnostic: None,
            },
        )
        .unwrap();
        let spec = UpdateHelperSpec {
            operation_id,
            task_id: Some(task_id.into()),
            mode: HelperMode::InstallStaged,
            strategy: RestartStrategy::Standalone,
            service_unit: None,
            parent_pid: u32::MAX,
            health_addr,
            expected_commit: Some("bbbbbbbbbbbb".into()),
            previous_commit: None,
            config_dir: dir.clone(),
            server_args: Vec::new(),
            install_path: install_path.clone(),
            staging_path,
            rollback_path,
        };

        let error =
            run_update_helper_inner_with_timeout(&spec_path, &spec, Duration::from_millis(100))
                .expect_err("exited replacement must roll back");
        assert!(error.to_string().contains("replacement exited"));
        let persisted: crate::self_update::upgrade::UpgradeStatusSnapshot =
            serde_json::from_slice(&std::fs::read(dir.join("upgrade-state.json")).unwrap())
                .unwrap();
        assert_eq!(
            persisted.status,
            crate::self_update::upgrade::UpgradeStatus::Failed
        );
        assert_eq!(
            persisted
                .failure
                .as_ref()
                .map(|value| value.failure_code.as_str()),
            Some("replacement_exited")
        );
        assert!(persisted.logs.iter().any(|entry| entry
            .message
            .contains("replacement exited with exit status: 0; rollback passed health checks")));
        let operation = read_restart_operation(&dir).unwrap();
        assert_eq!(operation.status, "failed");
        assert_eq!(operation.stage, "rollback_succeeded");
        assert_eq!(
            operation.failure_code.as_deref(),
            Some("replacement_exited")
        );
        assert_eq!(operation.exit_code, Some(0));
        assert!(operation.message.contains("rollback passed health checks"));
        assert_eq!(std::fs::read(&install_path).unwrap(), rollback_executable);

        stop.store(true, Ordering::SeqCst);
        server.join().unwrap();
        let _ = std::fs::remove_dir_all(dir);
    }
    #[test]
    fn startup_progress_rejects_stale_and_reused_process_identities() {
        let dir = std::env::temp_dir().join(format!(
            "tokenswitch-startup-progress-{:016x}",
            rand::random::<u64>()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let pid = std::process::id();
        let spec = UpdateHelperSpec {
            operation_id: "progress-identity".into(),
            task_id: None,
            mode: HelperMode::RestartOnly,
            strategy: RestartStrategy::Standalone,
            service_unit: None,
            parent_pid: u32::MAX,
            health_addr: "127.0.0.1:15721".parse().unwrap(),
            expected_commit: Some("aabbccddeeff".into()),
            previous_commit: None,
            config_dir: dir.clone(),
            server_args: Vec::new(),
            install_path: dir.join("server"),
            staging_path: dir.join("new"),
            rollback_path: dir.join("old"),
        };
        let mut progress = crate::infra::startup::StartupProgress {
            process_id: pid,
            process_start_ticks: crate::infra::startup::process_start_ticks(pid),
            instance_id: "boot-a".into(),
            commit_id: "aabbccddeeff".into(),
            started_at_ms: crate::infra::time::now_ms(),
            stage: "payload_validation".into(),
            completed: 256,
            elapsed_ms: 10,
            status: "starting".into(),
        };
        let path = dir.join(crate::infra::startup::PROGRESS_FILE);
        crate::infra::storage::write_json_pretty(&path, &progress).unwrap();
        assert!(read_startup_progress(
            &spec,
            Some(pid),
            spec.expected_commit.as_deref(),
            progress.started_at_ms
        )
        .is_some());
        assert!(read_startup_progress(&spec, Some(pid.saturating_add(1)), None, 0).is_none());
        assert!(read_startup_progress(&spec, Some(pid), Some("112233445566"), 0).is_none());
        assert!(
            read_startup_progress(&spec, Some(pid), None, progress.started_at_ms + 2000).is_none()
        );
        progress.process_start_ticks = progress
            .process_start_ticks
            .map(|ticks| ticks.saturating_add(1));
        crate::infra::storage::write_json_pretty(&path, &progress).unwrap();
        assert!(read_startup_progress(&spec, Some(pid), None, 0).is_none());
        std::fs::remove_dir_all(dir).unwrap();
    }
}
