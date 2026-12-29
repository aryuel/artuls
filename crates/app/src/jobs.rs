use std::fs;
use std::io::{self, Read};
use std::path::{Path, PathBuf};

const MAX_LIST_BYTES: u64 = 1024 * 1024;
const MAX_FILE_BYTES: u64 = 500 * 1024 * 1024;

pub fn read_job(list: &Path, jobs_dir: &Path) -> io::Result<Vec<PathBuf>> {
    let jobs_dir = jobs_dir.canonicalize()?;
    let metadata = fs::symlink_metadata(list)?;
    if !metadata.is_file() || metadata.file_type().is_symlink() {
        return Err(invalid("File daftar tidak valid."));
    }
    let canonical = list.canonicalize()?;
    if canonical.parent() != Some(jobs_dir.as_path()) {
        return Err(invalid("Lokasi file daftar tidak valid."));
    }
    let mut bytes = Vec::new();
    let read_result = fs::File::open(&canonical)?
        .take(MAX_LIST_BYTES + 1)
        .read_to_end(&mut bytes);
    fs::remove_file(&canonical)?;
    read_result?;
    if bytes.len() as u64 > MAX_LIST_BYTES {
        return Err(invalid("Daftar file terlalu besar."));
    }
    let text = String::from_utf8(bytes).map_err(|_| invalid("Daftar file bukan UTF-8."))?;
    let mut paths = Vec::new();
    for line in text.lines() {
        let path = PathBuf::from(line);
        if !path.is_absolute()
            || !path
                .extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("pdf"))
        {
            return Err(invalid("Daftar berisi path PDF yang tidak valid."));
        }
        let metadata = fs::metadata(&path)?;
        if !metadata.is_file() || metadata.len() > MAX_FILE_BYTES {
            return Err(invalid("File tidak valid atau lebih dari 500 MB."));
        }
        paths.push(path);
    }
    if paths.is_empty() {
        return Err(invalid("Daftar file kosong."));
    }
    Ok(paths)
}

fn invalid(message: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn reads_unicode_and_spaces_and_removes_list() -> io::Result<()> {
        let dir = std::env::temp_dir().join(format!(
            "pdftools-test-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map_err(io::Error::other)?
                .as_nanos()
        ));
        let jobs = dir.join("jobs");
        fs::create_dir_all(&jobs)?;
        let pdf = dir.join("berkas café 你好.pdf");
        fs::write(&pdf, b"test")?;
        let list = jobs.join("job.txt");
        fs::write(&list, format!("{}\n", pdf.display()))?;
        assert_eq!(read_job(&list, &jobs)?, vec![pdf]);
        assert!(!list.exists());
        fs::remove_dir_all(dir)?;
        Ok(())
    }

    #[test]
    fn rejects_list_outside_jobs_without_deleting_it() -> io::Result<()> {
        let dir = std::env::temp_dir().join(format!(
            "pdftools-outside-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map_err(io::Error::other)?
                .as_nanos()
        ));
        let jobs = dir.join("jobs");
        fs::create_dir_all(&jobs)?;
        let list = dir.join("outside.txt");
        fs::write(&list, "data")?;
        assert!(read_job(&list, &jobs).is_err());
        assert!(list.exists());
        fs::remove_dir_all(dir)?;
        Ok(())
    }

    #[test]
    fn removes_invalid_utf8_list() -> io::Result<()> {
        let dir = std::env::temp_dir().join(format!(
            "pdftools-invalid-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map_err(io::Error::other)?
                .as_nanos()
        ));
        fs::create_dir_all(&dir)?;
        let list = dir.join("job.txt");
        fs::write(&list, [0xff])?;
        assert!(read_job(&list, &dir).is_err());
        assert!(!list.exists());
        fs::remove_dir_all(dir)?;
        Ok(())
    }
}
