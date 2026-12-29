mod jobs;

use slint::{ComponentHandle, ModelRc, SharedString};
use std::path::PathBuf;

slint::slint! {
    #[edition = "1.19"]
    import { ScrollView, VerticalBox } from "std-widgets.slint";
    export component JobWindow inherits Window {
        title: "artuls · Kecilkan ukuran";
        width: 720px;
        height: 520px;
        in property <[string]> paths;
        in property <string> message;
        VerticalBox {
            padding: 20px;
            spacing: 12px;
            Text { text: "Kecilkan ukuran"; font-size: 22px; }
            Text { text: root.message; wrap: word-wrap; }
            ScrollView {
                VerticalLayout {
                    spacing: 8px;
                    for path in root.paths: Text { text: path; wrap: word-wrap; }
                }
            }
        }
    }
}

fn main() -> Result<(), slint::PlatformError> {
    let window = JobWindow::new()?;
    match load_paths() {
        Ok(paths) => {
            let entries: Vec<SharedString> = paths
                .iter()
                .map(|p| p.to_string_lossy().as_ref().into())
                .collect();
            window.set_paths(ModelRc::from(entries.as_slice()));
            window.set_message("File yang dipilih:".into());
        }
        Err(_) => window
            .set_message("Daftar file tidak bisa dibaca. Coba lagi dari File Explorer.".into()),
    }
    window.run()
}

fn load_paths() -> Result<Vec<PathBuf>, Box<dyn std::error::Error>> {
    let mut args = std::env::args_os().skip(1);
    if args.next().as_deref() != Some(std::ffi::OsStr::new("compress"))
        || args.next().as_deref() != Some(std::ffi::OsStr::new("--list"))
    {
        return Err("Invalid arguments".into());
    }
    let list = args.next().ok_or("Missing list")?;
    if args.next().is_some() {
        return Err("Invalid arguments".into());
    }
    let local_app_data = std::env::var_os("LOCALAPPDATA").ok_or("Missing LOCALAPPDATA")?;
    let jobs_dir = PathBuf::from(local_app_data).join("PDFTools").join("jobs");
    Ok(jobs::read_job(&PathBuf::from(list), &jobs_dir)?)
}
