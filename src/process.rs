//! Runs a command with a timeout, optional input and optional cancellation.

use std::io::{self, Read, Write};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use crossbeam_channel::Receiver;
use thiserror::Error;

const POLL_INTERVAL: Duration = Duration::from_millis(10);

#[derive(Debug)]
pub struct Output {
    pub status: ExitStatus,
    pub stdout: Vec<u8>,
    pub stderr: Vec<u8>,
}

impl Output {
    /// The trimmed stderr, or the trimmed stdout when stderr is empty.
    pub fn detail(&self) -> String {
        let stderr = String::from_utf8_lossy(&self.stderr).trim().to_owned();
        if stderr.is_empty() {
            String::from_utf8_lossy(&self.stdout).trim().to_owned()
        } else {
            stderr
        }
    }
}

#[derive(Debug, Error)]
pub enum ProcessError {
    #[error("command not found")]
    NotFound,

    #[error("command timed out after {0:?}")]
    Timeout(Duration),

    #[error("command was cancelled")]
    Cancelled,

    #[error("command failed: {0}")]
    Io(#[from] io::Error),

    #[error("command output reader panicked")]
    ReaderPanicked,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct RunOptions<'a> {
    /// The bytes for the standard input. Without them, the standard input is empty.
    pub input: Option<&'a [u8]>,
    /// A message on this channel stops the command.
    pub cancel: Option<&'a Receiver<()>>,
}

/// Runs command and collects its output. The command is killed after timeout or when a
/// message arrives on the cancel channel.
pub fn run(
    command: &mut Command,
    timeout: Duration,
    options: RunOptions<'_>,
) -> Result<Output, ProcessError> {
    let mut child = command
        .stdin(if options.input.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|error| {
            if error.kind() == io::ErrorKind::NotFound {
                ProcessError::NotFound
            } else {
                ProcessError::Io(error)
            }
        })?;

    let writer = options.input.map(|input| {
        let mut stdin = child
            .stdin
            .take()
            .expect("stdin is piped when there is input");
        let input = input.to_owned();
        thread::spawn(move || stdin.write_all(&input))
    });
    let stdout = read_all(child.stdout.take().expect("stdout is piped"));
    let stderr = read_all(child.stderr.take().expect("stderr is piped"));

    let status = wait(&mut child, timeout, options.cancel);
    if status.is_err() {
        let _ = child.kill();
        let _ = child.wait();
    }
    if let Some(writer) = writer {
        let _ = writer.join();
    }
    let stdout = join_reader(stdout);
    let stderr = join_reader(stderr);
    Ok(Output {
        status: status?,
        stdout: stdout?,
        stderr: stderr?,
    })
}

fn wait(
    child: &mut Child,
    timeout: Duration,
    cancel: Option<&Receiver<()>>,
) -> Result<ExitStatus, ProcessError> {
    let started = Instant::now();
    loop {
        if cancel.is_some_and(|cancel| cancel.try_recv().is_ok()) {
            return Err(ProcessError::Cancelled);
        }
        if let Some(status) = child.try_wait()? {
            return Ok(status);
        }
        if started.elapsed() >= timeout {
            return Err(ProcessError::Timeout(timeout));
        }
        thread::sleep(POLL_INTERVAL);
    }
}

fn read_all<R>(mut reader: R) -> JoinHandle<io::Result<Vec<u8>>>
where
    R: Read + Send + 'static,
{
    thread::spawn(move || {
        let mut bytes = Vec::new();
        reader.read_to_end(&mut bytes)?;
        Ok(bytes)
    })
}

fn join_reader(reader: JoinHandle<io::Result<Vec<u8>>>) -> Result<Vec<u8>, ProcessError> {
    reader
        .join()
        .map_err(|_| ProcessError::ReaderPanicked)?
        .map_err(ProcessError::Io)
}

#[cfg(test)]
mod tests {
    use crossbeam_channel::bounded;

    use super::*;

    fn shell(script: &str) -> Command {
        let mut command = Command::new("sh");
        command.args(["-c", script]);
        command
    }

    #[test]
    fn captures_stdout_and_stderr() {
        let output = run(
            &mut shell("printf hello; printf problem >&2"),
            Duration::from_secs(5),
            RunOptions::default(),
        )
        .unwrap();

        assert!(output.status.success());
        assert_eq!(output.stdout, b"hello");
        assert_eq!(output.stderr, b"problem");
        assert_eq!(output.detail(), "problem");
    }

    #[test]
    fn writes_the_input_to_stdin() {
        let output = run(
            &mut shell("cat"),
            Duration::from_secs(5),
            RunOptions {
                input: Some(b"new\n"),
                ..RunOptions::default()
            },
        )
        .unwrap();

        assert_eq!(output.stdout, b"new\n");
    }

    #[test]
    fn stops_a_command_after_the_timeout() {
        let started = Instant::now();

        let error = run(
            &mut shell("exec sleep 5"),
            Duration::from_millis(50),
            RunOptions::default(),
        )
        .unwrap_err();

        assert!(matches!(error, ProcessError::Timeout(_)));
        assert!(started.elapsed() < Duration::from_secs(2));
    }

    #[test]
    fn stops_a_cancelled_command() {
        let (cancel_sender, cancel) = bounded(1);
        cancel_sender.send(()).unwrap();

        let error = run(
            &mut shell("exec sleep 5"),
            Duration::from_secs(5),
            RunOptions {
                cancel: Some(&cancel),
                ..RunOptions::default()
            },
        )
        .unwrap_err();

        assert!(matches!(error, ProcessError::Cancelled));
    }

    #[test]
    fn reports_a_missing_program() {
        let error = run(
            &mut Command::new("rust-tui-kit-missing-program"),
            Duration::from_secs(1),
            RunOptions::default(),
        )
        .unwrap_err();

        assert!(matches!(error, ProcessError::NotFound));
    }

    #[test]
    fn uses_stdout_as_detail_without_stderr() {
        let output = run(
            &mut shell("echo ' only stdout '; exit 3"),
            Duration::from_secs(5),
            RunOptions::default(),
        )
        .unwrap();

        assert_eq!(output.status.code(), Some(3));
        assert_eq!(output.detail(), "only stdout");
    }
}
