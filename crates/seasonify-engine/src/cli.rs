use std::path::PathBuf;
use std::time::Duration;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RunMode {
    Overlay,
    Help,
    Version,
    Sandbox,
    HeadlessSmoke,
    IpcTestServer(String),
    WebUiTestServer(PathBuf),
    ValidatePack(PathBuf),
    ValidatePacksDir,
    PreviewPack(PathBuf),
    PerfBench {
        duration: Duration,
        stress_max: bool,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LaunchPlan {
    pub mode: RunMode,
    pub watchdog: Option<Duration>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CliError {
    UnknownFlag(String),
    ConflictingModes,
    DuplicateFlag(String),
    MissingValue(String),
    InvalidDuration(String),
}

impl std::fmt::Display for CliError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::UnknownFlag(flag) => write!(f, "unknown CLI flag: '{flag}'"),
            Self::ConflictingModes => write!(f, "conflicting run modes specified"),
            Self::DuplicateFlag(flag) => write!(f, "duplicate CLI flag: '{flag}'"),
            Self::MissingValue(flag) => write!(f, "missing value for '{flag}'"),
            Self::InvalidDuration(val) => {
                write!(
                    f,
                    "invalid --test-run duration '{val}' (expected 1..=3600s)"
                )
            }
        }
    }
}

pub fn format_help_text() -> String {
    format!(
        "Seasonify {} — portable Windows desktop weather and seasonal overlay\n\
         \n\
         USAGE:\n\
           Seasonify.exe [OPTIONS]\n\
         \n\
         OPTIONS:\n\
           --help, -h                     Show this help message and exit\n\
           --version, -V                  Show version and exit\n\
           --validate-pack <file>         Validate a single *.pack.json file\n\
           --validate-packs               Validate all *.pack.json files in ./packs\n\
           --preview-pack <file>          Preview a validated pack in a sandbox window\n\
           --sandbox                      Launch the standalone sandbox window\n\
           --perf-bench <Ns> [--stress-max]  Run headless performance benchmark (1..=3600s)\n\
           --headless-smoke               Run a single headless simulation tick and exit\n\
           --test-run <Ns>                Auto-exit after N seconds (1..=3600s)\n\
         \n\
         EXIT CODES:\n\
           0  Success\n\
           1  Runtime or pack validation error\n\
           2  Invalid CLI arguments\n",
        env!("CARGO_PKG_VERSION")
    )
}

impl LaunchPlan {
    fn parse_duration_secs(raw: &str) -> Result<Duration, CliError> {
        let digits = raw.strip_suffix('s').unwrap_or(raw);
        if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
            return Err(CliError::InvalidDuration(raw.to_string()));
        }
        let secs = digits
            .parse::<u64>()
            .map_err(|_| CliError::InvalidDuration(raw.to_string()))?;
        if !(1..=3600).contains(&secs) {
            return Err(CliError::InvalidDuration(raw.to_string()));
        }
        Ok(Duration::from_secs(secs))
    }

    fn take_flag_value<I: Iterator<Item = String>>(
        iter: &mut I,
        flag: &'static str,
    ) -> Result<String, CliError> {
        let val = iter
            .next()
            .ok_or_else(|| CliError::MissingValue(flag.into()))?;
        if val.starts_with('-') || val.trim().is_empty() {
            return Err(CliError::MissingValue(flag.into()));
        }
        Ok(val)
    }

    fn set_unique_mode(slot: &mut Option<RunMode>, next: RunMode) -> Result<(), CliError> {
        if slot.replace(next).is_some() {
            Err(CliError::ConflictingModes)
        } else {
            Ok(())
        }
    }

    pub fn parse<I: IntoIterator<Item = String>>(args: I) -> Result<Self, CliError> {
        let mut mode: Option<RunMode> = None;
        let mut watchdog: Option<Duration> = None;
        let mut stress_max = false;
        let mut iter = args.into_iter().skip(1);

        while let Some(arg) = iter.next() {
            match arg.as_str() {
                "--help" | "-h" => Self::set_unique_mode(&mut mode, RunMode::Help)?,
                "--version" | "-V" => Self::set_unique_mode(&mut mode, RunMode::Version)?,
                "--sandbox" => Self::set_unique_mode(&mut mode, RunMode::Sandbox)?,
                "--headless-smoke" => Self::set_unique_mode(&mut mode, RunMode::HeadlessSmoke)?,
                "--validate-packs" => Self::set_unique_mode(&mut mode, RunMode::ValidatePacksDir)?,
                "--ipc-test-pipe" => {
                    let pipe = Self::take_flag_value(&mut iter, "--ipc-test-pipe")?;
                    Self::set_unique_mode(&mut mode, RunMode::IpcTestServer(pipe))?;
                }
                "--web-ui-test-server" => {
                    let raw = Self::take_flag_value(&mut iter, "--web-ui-test-server")?;
                    Self::set_unique_mode(&mut mode, RunMode::WebUiTestServer(PathBuf::from(raw)))?;
                }
                "--validate-pack" => {
                    let raw = Self::take_flag_value(&mut iter, "--validate-pack")?;
                    Self::set_unique_mode(&mut mode, RunMode::ValidatePack(PathBuf::from(raw)))?;
                }
                "--preview-pack" => {
                    let raw = Self::take_flag_value(&mut iter, "--preview-pack")?;
                    Self::set_unique_mode(&mut mode, RunMode::PreviewPack(PathBuf::from(raw)))?;
                }
                "--perf-bench" => {
                    let raw = Self::take_flag_value(&mut iter, "--perf-bench")?;
                    let duration = Self::parse_duration_secs(&raw)?;
                    Self::set_unique_mode(
                        &mut mode,
                        RunMode::PerfBench {
                            duration,
                            stress_max: false,
                        },
                    )?;
                }
                "--stress-max" => stress_max = true,
                "--test-run" => {
                    if watchdog.is_some() {
                        return Err(CliError::DuplicateFlag("--test-run".into()));
                    }
                    let raw = Self::take_flag_value(&mut iter, "--test-run")?;
                    watchdog = Some(Self::parse_duration_secs(&raw)?);
                }
                other => return Err(CliError::UnknownFlag(other.to_string())),
            }
        }

        let resolved_mode = match mode.unwrap_or(RunMode::Overlay) {
            RunMode::PerfBench { duration, .. } => RunMode::PerfBench {
                duration,
                stress_max,
            },
            _ if stress_max => return Err(CliError::UnknownFlag("--stress-max".into())),
            other => other,
        };

        Ok(Self {
            mode: resolved_mode,
            watchdog,
        })
    }
}
