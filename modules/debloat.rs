use std::io;
use std::process::Command;

#[cfg(windows)]
use std::os::windows::process::CommandExt;

#[cfg(windows)]
const CREATE_NEW_CONSOLE: u32 = 0x00000010;

const DEBLOAT_SCRIPT: &str = r#"& ([scriptblock]::Create((irm "https://debloat.raphi.re/")))"#;

#[cfg(windows)]
pub fn launch() -> io::Result<()> {
    Command::new("powershell.exe")
        .args(["-NoLogo", "-NoProfile", "-Command", DEBLOAT_SCRIPT])
        .creation_flags(CREATE_NEW_CONSOLE)
        .spawn()
        .map(|_| ())
}

#[cfg(not(windows))]
pub fn launch() -> io::Result<()> {
    Err(io::Error::new(
        io::ErrorKind::Unsupported,
        "The debloat tool can only be launched on Windows",
    ))
}
