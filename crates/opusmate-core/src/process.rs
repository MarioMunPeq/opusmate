//! Lanzamiento centralizado de procesos externos.
//!
//! Todos los ejecutables que arranca el núcleo (FFmpeg, ffprobe, fpcalc) se
//! crean aquí. En Windows se aplica `CREATE_NO_WINDOW` para que la app de
//! escritorio no abra ventanas de consola. La CLI conserva su propia consola
//! porque no usa `windows_subsystem = "windows"`.

use std::ffi::OsStr;
use std::process::Command;

/// Bandera de Windows para no crear ventana de consola.
pub const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// Crea un `std::process::Command` sin ventana de consola en Windows.
pub fn new_command(program: impl AsRef<OsStr>) -> Command {
    #[cfg(windows)]
    let mut command = Command::new(program);
    #[cfg(not(windows))]
    let command = Command::new(program);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    command
}

/// Crea un `tokio::process::Command` sin ventana de consola en Windows.
#[cfg(feature = "tokio-process")]
pub fn new_tokio_command(program: impl AsRef<OsStr>) -> tokio::process::Command {
    #[cfg(windows)]
    let mut command = tokio::process::Command::new(program);
    #[cfg(not(windows))]
    let command = tokio::process::Command::new(program);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    command
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn creates_a_command_with_the_requested_program() {
        let command = new_command("ffmpeg");
        assert_eq!(command.get_program(), "ffmpeg");
    }
}
