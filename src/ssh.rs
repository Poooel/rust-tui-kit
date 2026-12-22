//! SSH commands with the same options in all tools.

use std::process::{Command, ExitStatus};
use std::time::Duration;

use thiserror::Error;

use crate::process::{self, ProcessError, RunOptions};

/// No terminal, no password prompt, and a 10 s limit to connect.
const OPTIONS: [&str; 5] = ["-T", "-o", "BatchMode=yes", "-o", "ConnectTimeout=10"];

/// The ssh command that runs remote on target. "--" keeps ssh from reading the target as an
/// option.
pub fn command(target: &str, remote: &str) -> Command {
    let mut command = Command::new("ssh");
    command.args(OPTIONS).arg("--").arg(target).arg(remote);
    command
}

/// Runs remote on target and returns its stdout.
pub fn run(
    target: &str,
    remote: &str,
    timeout: Duration,
    options: RunOptions<'_>,
) -> Result<String, SshError> {
    let output = process::run(&mut command(target, remote), timeout, options)?;
    if output.status.success() {
        Ok(String::from_utf8_lossy(&output.stdout).into_owned())
    } else {
        Err(SshError::Exit {
            code: exit_code(output.status),
            detail: output.detail(),
        })
    }
}

/// Quotes value for a POSIX shell on the remote host.
pub fn quote(value: &str) -> Result<String, shlex::QuoteError> {
    shlex::try_quote(value).map(|quoted| quoted.into_owned())
}

#[derive(Debug, Error)]
pub enum SshError {
    #[error("ssh command not found")]
    NotFound,

    #[error("ssh timed out after {}s", .0.as_secs())]
    Timeout(Duration),

    #[error("ssh was cancelled")]
    Cancelled,

    #[error("ssh exited {code}{}", detail_suffix(.detail))]
    Exit { code: String, detail: String },

    #[error("ssh failed: {0}")]
    Failed(String),
}

pub(crate) fn exit_code(status: ExitStatus) -> String {
    status
        .code()
        .map_or_else(|| "signal".to_owned(), |code| code.to_string())
}

pub(crate) fn detail_suffix(detail: &str) -> String {
    if detail.is_empty() {
        String::new()
    } else {
        format!(": {detail}")
    }
}

impl From<ProcessError> for SshError {
    fn from(error: ProcessError) -> Self {
        match error {
            ProcessError::NotFound => Self::NotFound,
            ProcessError::Timeout(timeout) => Self::Timeout(timeout),
            ProcessError::Cancelled => Self::Cancelled,
            ProcessError::Io(error) => Self::Failed(error.to_string()),
            ProcessError::ReaderPanicked => {
                Self::Failed("output reader stopped unexpectedly".to_owned())
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_the_command_with_the_shared_options() {
        let command = command("-oProxyCommand=x", "echo hi");
        let args = command
            .get_args()
            .map(|arg| arg.to_str().unwrap())
            .collect::<Vec<_>>();

        assert_eq!(command.get_program(), "ssh");
        assert_eq!(
            args,
            [
                "-T",
                "-o",
                "BatchMode=yes",
                "-o",
                "ConnectTimeout=10",
                "--",
                "-oProxyCommand=x",
                "echo hi"
            ]
        );
    }

    #[test]
    fn describes_errors_with_their_detail() {
        let exit = |detail: &str| SshError::Exit {
            code: "255".to_owned(),
            detail: detail.to_owned(),
        };

        assert_eq!(exit("").to_string(), "ssh exited 255");
        assert_eq!(exit("denied").to_string(), "ssh exited 255: denied");
        assert_eq!(
            SshError::Timeout(Duration::from_secs(10)).to_string(),
            "ssh timed out after 10s"
        );
        assert_eq!(
            SshError::from(ProcessError::NotFound).to_string(),
            "ssh command not found"
        );
    }

    #[test]
    fn quotes_for_a_posix_shell() {
        assert_eq!(
            quote("/var/log/it's here").unwrap(),
            r#""/var/log/it's here""#
        );
        assert!(quote("nul\0").is_err());
    }
}
