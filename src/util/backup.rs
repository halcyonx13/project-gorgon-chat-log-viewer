//! "Backup my chat logs": zip every log into a temp file, then let the user choose where to save.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::mpsc::Sender;

pub enum BackupMsg {
    Progress(usize, usize),
    Done(Result<PathBuf, String>),
}

pub fn backup_file_name() -> String {
    format!("PG-ChatLogs-{}.zip", chrono::Local::now().format("%Y-%m-%d_%H-%M-%S"))
}

/// Create the zip in the system temp folder. Runs on a worker thread.
pub fn create_zip(dir: &Path, tx: Sender<BackupMsg>, ctx: egui::Context) {
    let result = (|| -> Result<PathBuf, String> {
        let files: Vec<PathBuf> = std::fs::read_dir(dir)
            .map_err(|e| e.to_string())?
            .filter_map(|e| e.ok().map(|e| e.path()))
            .filter(|p| p.is_file() && p.extension().map(|x| x.eq_ignore_ascii_case("log")).unwrap_or(false))
            .collect();
        let out_dir = std::env::temp_dir().join("pg-chat-log-viewer");
        std::fs::create_dir_all(&out_dir).map_err(|e| e.to_string())?;
        let out = out_dir.join(backup_file_name());
        let f = std::fs::File::create(&out).map_err(|e| e.to_string())?;
        let mut zip = zip::ZipWriter::new(std::io::BufWriter::new(f));
        let opts = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated)
            .large_file(false);
        let total = files.len();
        for (i, p) in files.iter().enumerate() {
            let name = p.file_name().and_then(|n| n.to_str()).unwrap_or("log.log");
            let data = std::fs::read(p).map_err(|e| format!("{name}: {e}"))?;
            zip.start_file(format!("ChatLogs/{name}"), opts).map_err(|e| e.to_string())?;
            zip.write_all(&data).map_err(|e| e.to_string())?;
            let _ = tx.send(BackupMsg::Progress(i + 1, total));
            ctx.request_repaint();
        }
        zip.finish().map_err(|e| e.to_string())?;
        Ok(out)
    })();
    let _ = tx.send(BackupMsg::Done(result));
    ctx.request_repaint();
}
