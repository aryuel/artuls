use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::Command;
use windows::Win32::Security::Cryptography::{BCRYPT_USE_SYSTEM_PREFERRED_RNG, BCryptGenRandom};

const MAX_LIST_BYTES: usize = 1024 * 1024;

pub fn write_job(paths: &[PathBuf], jobs_dir: &Path) -> io::Result<PathBuf> {
    if !crate::is_pdf_selection(paths) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "Invalid selection",
        ));
    }
    let mut contents = String::new();
    for path in paths {
        let value = path
            .to_str()
            .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "Invalid path"))?;
        if !path.is_absolute() || value.contains(['\r', '\n']) {
            return Err(io::Error::new(io::ErrorKind::InvalidInput, "Invalid path"));
        }
        contents.push_str(value);
        contents.push('\n');
        if contents.len() > MAX_LIST_BYTES {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "List too large",
            ));
        }
    }
    fs::create_dir_all(jobs_dir)?;
    for _ in 0..10 {
        let mut random = [0u8; 16];
        unsafe { BCryptGenRandom(None, &mut random, BCRYPT_USE_SYSTEM_PREFERRED_RNG) }
            .ok()
            .map_err(io::Error::other)?;
        let filename: String = random.iter().map(|byte| format!("{byte:02x}")).collect();
        let path = jobs_dir.join(format!("{filename}.txt"));
        match OpenOptions::new().write(true).create_new(true).open(&path) {
            Ok(mut file) => {
                if let Err(error) = file.write_all(contents.as_bytes()) {
                    drop(file);
                    let _ = fs::remove_file(&path);
                    return Err(error);
                }
                return Ok(path);
            }
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(error),
        }
    }
    Err(io::Error::new(
        io::ErrorKind::AlreadyExists,
        "Cannot create a unique job",
    ))
}

pub fn launch(executable: &Path, list: &Path) -> io::Result<()> {
    if !executable.is_absolute() {
        let _ = fs::remove_file(list);
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "Executable path must be absolute",
        ));
    }
    match Command::new(executable)
        .arg("compress")
        .arg("--list")
        .arg(list)
        .spawn()
    {
        Ok(_) => Ok(()),
        Err(error) => {
            let _ = fs::remove_file(list);
            Err(error)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn writes_utf8_job_and_removes_it_when_launch_fails() -> io::Result<()> {
        let dir = std::env::temp_dir().join(format!(
            "artuls-shell-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map_err(io::Error::other)?
                .as_nanos()
        ));
        let selected = dir.join("café 日本.pdf");
        let list = write_job(std::slice::from_ref(&selected), &dir)?;
        assert_eq!(
            fs::read_to_string(&list)?,
            format!("{}\n", selected.display())
        );
        assert!(launch(&dir.join("missing.exe"), &list).is_err());
        assert!(!list.exists());
        fs::remove_dir_all(dir)?;
        Ok(())
    }

    #[test]
    fn rejects_invalid_selection_without_creating_job_directory() -> io::Result<()> {
        let dir = std::env::temp_dir().join(format!(
            "artuls-invalid-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map_err(io::Error::other)?
                .as_nanos()
        ));
        assert!(write_job(&[PathBuf::from("relative.pdf")], &dir).is_err());
        assert!(write_job(&[dir.join("file.docx")], &dir).is_err());
        assert!(!dir.exists());
        Ok(())
    }
}
