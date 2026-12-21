use std::io::{self, BufRead, BufReader};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::thread::{self, JoinHandle};

#[cfg(windows)]
use std::os::windows::process::CommandExt;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x08000000;

// Keep the streams separate so the GUI can distinguish normal output, diagnostics,
// and errors that occur while reading a pipe.
#[derive(Debug, PartialEq, Eq)]
pub enum InstallOutput {
    Stdout(String),
    Stderr(String),
    ReadError(String),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum JobKind {
    AppInstall,
    WingetSetup,
}

pub struct InstallJob {
    pub app_name: String,
    pub kind: JobKind,
    // Child lets the GUI check the result without blocking.
    child: Child,
    // Reader threads drain the pipes; this channel delivers lines when the GUI is ready.
    output: Receiver<InstallOutput>,
    reader_threads: Vec<JoinHandle<()>>,
}

impl InstallJob {
    // `None` means Winget is still running, so the GUI can check again on the next frame.
    pub fn try_complete(&mut self) -> io::Result<Option<ExitStatus>> {
        self.child.try_wait()
    }

    // Do not wait for a line: return `None` immediately if no output is ready,
    // keeping the interface responsive while Winget downloads or installs.
    pub fn try_read_output(&self) -> Option<InstallOutput> {
        match self.output.try_recv() {
            Ok(output) => Some(output),
            Err(TryRecvError::Empty | TryRecvError::Disconnected) => None,
        }
    }

    // Call after the process exits to collect final lines and join both reader threads.
    pub fn join_readers(&mut self) -> io::Result<()> {
        for reader in self.reader_threads.drain(..) {
            reader
                .join()
                .map_err(|_| io::Error::other("A Winget output reader stopped unexpectedly"))?;
        }
        Ok(())
    }
}

pub fn is_available() -> io::Result<bool> {
    match Command::new("winget").arg("--version").output() {
        Ok(output) => Ok(output.status.success()),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(error) => Err(error),
    }
}

pub fn start_winget_setup() -> io::Result<InstallJob> {
    const SETUP_SCRIPT: &str = r#"
$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'

$appInstaller = Get-AppxPackage -Name Microsoft.DesktopAppInstaller
if ($null -ne $appInstaller) {
    Add-AppxPackage -RegisterByFamilyName -MainPackage Microsoft.DesktopAppInstaller_8wekyb3d8bbwe
}

if (-not (Get-Command winget -ErrorAction SilentlyContinue)) {
    Install-PackageProvider -Name NuGet -Force | Out-Null
    Install-Module -Name Microsoft.WinGet.Client -Scope CurrentUser -Repository PSGallery -Force
    Repair-WinGetPackageManager
}

if (-not (Get-Command winget -ErrorAction SilentlyContinue)) {
    throw 'WinGet setup completed, but the winget command is still unavailable.'
}
"#;

    let mut command = Command::new("powershell.exe");
    command
        .args([
            "-NoLogo",
            "-NoProfile",
            "-NonInteractive",
            "-Command",
            SETUP_SCRIPT,
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());

    start_job("Windows Package Manager", JobKind::WingetSetup, command)
}

// Start one installation. The GUI decides when to start the next one so multiple
// installations do not compete for Winget at the same time.
pub fn start_install(app_name: &str, package_id: &str) -> io::Result<InstallJob> {
    validate_package_id(package_id)?;

    // Separate arguments avoid manual quoting and are not interpreted by a shell.
    let mut command = Command::new("winget");
    command
        .args([
            "install",
            "--id",
            package_id,
            "--exact",  // Do not install a package with only a similar ID.
            "--silent", // Ask Winget to use a non-interactive installer.
            "--accept-package-agreements", // Prevent Winget from waiting for GUI confirmation.
            "--accept-source-agreements", // Accept agreements for the configured source.
            "--disable-interactivity", // Disable prompts that cannot be shown in this GUI.
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());

    start_job(app_name, JobKind::AppInstall, command)
}

fn start_job(app_name: &str, kind: JobKind, mut command: Command) -> io::Result<InstallJob> {
    #[cfg(windows)]
    command.creation_flags(CREATE_NO_WINDOW);

    let mut child = command.spawn()?;
    let stdout = match child.stdout.take() {
        Some(stdout) => stdout,
        None => {
            stop_child(&mut child);
            return Err(io::Error::other(
                "Winget's standard output pipe was not created",
            ));
        }
    };
    let stderr = match child.stderr.take() {
        Some(stderr) => stderr,
        None => {
            stop_child(&mut child);
            return Err(io::Error::other(
                "Winget's standard error pipe was not created",
            ));
        }
    };

    let (sender, output) = mpsc::channel();
    // Read both streams in parallel so a full pipe cannot block Winget.
    let stdout_reader = match spawn_reader(stdout, sender.clone(), true) {
        Ok(reader) => reader,
        Err(error) => {
            stop_child(&mut child);
            return Err(error);
        }
    };

    let stderr_reader = match spawn_reader(stderr, sender, false) {
        Ok(reader) => reader,
        Err(error) => {
            stop_child(&mut child);
            let _ = stdout_reader.join();
            return Err(error);
        }
    };

    Ok(InstallJob {
        app_name: app_name.to_string(),
        kind,
        child,
        output,
        reader_threads: vec![stdout_reader, stderr_reader],
    })
}

fn validate_package_id(package_id: &str) -> io::Result<()> {
    // An empty ID or one containing whitespace cannot identify a valid catalog package.
    // Command still receives separate arguments, never a shell-interpreted command string.
    if package_id.trim().is_empty() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "The Winget package ID cannot be empty",
        ));
    }

    if package_id.chars().any(char::is_whitespace) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "The Winget package ID cannot contain whitespace",
        ));
    }

    Ok(())
}

fn spawn_reader<R>(
    stream: R,
    sender: mpsc::Sender<InstallOutput>,
    is_stdout: bool,
) -> io::Result<JoinHandle<()>>
where
    R: io::Read + Send + 'static,
{
    // Use one thread per pipe: reading stdout and then stderr sequentially could block
    // Winget if the unread stream's buffer fills up.
    thread::Builder::new()
        .name(if is_stdout {
            "winget-stdout".to_string()
        } else {
            "winget-stderr".to_string()
        })
        .spawn(move || {
            let mut reader = BufReader::new(stream);
            let mut line = String::new();

            loop {
                line.clear();
                match reader.read_line(&mut line) {
                    // EOF: the process closed this stream.
                    Ok(0) => break,
                    Ok(_) => {
                        let text = line.trim();
                        if !text.is_empty() {
                            // Sending does not wait for the GUI. Stop reading if it has closed,
                            // rather than keeping an unnecessary thread alive.
                            let message = if is_stdout {
                                InstallOutput::Stdout(text.to_string())
                            } else {
                                InstallOutput::Stderr(text.to_string())
                            };
                            if sender.send(message).is_err() {
                                break;
                            }
                        }
                    }
                    Err(error) => {
                        let _ = sender.send(InstallOutput::ReadError(error.to_string()));
                        break;
                    }
                }
            }
        })
}

fn stop_child(child: &mut Child) {
    // If a reader cannot be created, stop Winget before returning the error;
    // otherwise the process could remain active with nobody draining its pipes.
    let _ = child.kill();
    let _ = child.wait();
}

#[cfg(test)]
mod tests {
    use super::{InstallOutput, spawn_reader, validate_package_id};
    use std::io::{self, Cursor};
    use std::sync::mpsc;

    #[test]
    fn accepts_normal_winget_package_ids() {
        assert!(validate_package_id("Git.Git").is_ok());
        assert!(validate_package_id("Microsoft.VisualStudioCode").is_ok());
    }

    #[test]
    fn rejects_empty_package_ids() {
        let error = validate_package_id("  ").expect_err("empty ID should be rejected");
        assert_eq!(error.kind(), io::ErrorKind::InvalidInput);
    }

    #[test]
    fn rejects_whitespace_in_package_ids() {
        let error = validate_package_id("Git.Git\n").expect_err("newline should be rejected");
        assert_eq!(error.kind(), io::ErrorKind::InvalidInput);
    }

    #[test]
    fn reads_output_lines_without_empty_lines() {
        let (sender, receiver) = mpsc::channel();
        let reader = spawn_reader(
            Cursor::new(b"Starting\r\n\r\nInstalling\n".to_vec()),
            sender,
            true,
        )
        .expect("reader thread should start");

        reader.join().expect("reader thread should finish");

        assert_eq!(
            receiver.try_iter().collect::<Vec<_>>(),
            vec![
                InstallOutput::Stdout("Starting".to_string()),
                InstallOutput::Stdout("Installing".to_string())
            ]
        );
    }
}
