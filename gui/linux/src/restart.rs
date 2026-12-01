//! Restarting after a package upgrade. The packages' scripts send SIGUSR1 to a running copy once the new
//! files are in place (`packaging/`); the copy quits the way the Quit command does and then runs the
//! installed program again, in the background, as the same user in the same session.

use std::ffi::OsString;
use std::os::unix::ffi::OsStringExt;
use std::os::unix::process::CommandExt;
use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};

/// What Linux appends to `/proc/self/exe` once the program file was replaced.
const DELETED: &[u8] = b" (deleted)";

static REQUESTED: AtomicBool = AtomicBool::new(false);

/// The quit under way ends in a restart.
pub fn request() {
    REQUESTED.store(true, Ordering::SeqCst);
}

pub fn requested() -> bool {
    REQUESTED.load(Ordering::SeqCst)
}

/// Replaces this process with the program now installed where this one was started from. Returns only
/// when that fails, after logging why; the app has quit by then either way.
pub fn exec() {
    let program = match installed_program() {
        Ok(program) => program,
        Err(e) => {
            tracing::error!(error = %e, "the program to restart was not found; Phone Link stays quit");
            return;
        }
    };
    tracing::info!("Phone Link restarts after its upgrade");
    let e = Command::new(&program).arg("--background").exec();
    tracing::error!(error = %e, "Phone Link did not restart after its upgrade");
}

/// The path this program was started from.
fn installed_program() -> std::io::Result<PathBuf> {
    Ok(program_path(std::env::current_exe()?.into_os_string().into_vec()))
}

/// `current_exe`'s path without the [`DELETED`] the kernel appends once the upgrade replaced the file.
fn program_path(current: Vec<u8>) -> PathBuf {
    let path = match current.strip_suffix(DELETED) {
        Some(installed) => installed.to_vec(),
        None => current,
    };
    PathBuf::from(OsString::from_vec(path))
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::program_path;

    #[test]
    fn a_replaced_program_is_restarted_from_its_installed_path() {
        assert_eq!(program_path(b"/usr/bin/phonelink-linux (deleted)".to_vec()), Path::new("/usr/bin/phonelink-linux"));
        assert_eq!(program_path(b"/usr/bin/phonelink-linux".to_vec()), Path::new("/usr/bin/phonelink-linux"));
    }
}
