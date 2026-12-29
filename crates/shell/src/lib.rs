#[cfg(windows)]
extern crate self as windows_core;
#[cfg(windows)]
pub use windows::core::*;

use std::path::PathBuf;

#[cfg(windows)]
pub mod jobs;

#[cfg(windows)]
mod com;

pub fn is_pdf_selection(paths: &[PathBuf]) -> bool {
    !paths.is_empty()
        && paths.iter().all(|path| {
            path.extension()
                .is_some_and(|extension| extension.eq_ignore_ascii_case("pdf"))
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_single_and_multiple_pdfs_case_insensitively() {
        assert!(is_pdf_selection(&[PathBuf::from("contoh.pdf")]));
        assert!(is_pdf_selection(&[
            PathBuf::from("contoh satu.PDF"),
            PathBuf::from("日本.pdf"),
        ]));
    }

    #[test]
    fn rejects_empty_and_mixed_selection() {
        assert!(!is_pdf_selection(&[]));
        assert!(!is_pdf_selection(&[
            PathBuf::from("contoh.pdf"),
            PathBuf::from("lainnya.docx"),
        ]));
        assert!(!is_pdf_selection(&[PathBuf::from("tanpa_ekstensi")]));
    }
}
