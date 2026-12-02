//! Streams prompt attachments to the server's temporary directory and reports upload progress.
//! Each upload gets its own folder so the prompt can refer to the file by path.

use std::io::Read;

use serde_json::Value;

use super::{Server, encode_component, message_id};

/// Why an upload didn't land.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum UploadError {
    /// `sent` asked it to stop (cancelled, or stalled).
    Aborted,
    Failed(String),
}

impl Server {
    /// Streams `size` bytes from `body` to a temporary file named `name` on the server and
    /// returns its path. After each chunk, `sent` receives the cumulative byte count and can
    /// return `false` to cancel. The caller handles stall detection; the upload has no timeout of
    /// its own.
    pub fn upload(&self, directory: &str, name: &str, body: &mut dyn Read, size: u64, sent: &mut dyn FnMut(u64) -> bool) -> Result<String, UploadError> {
        // Include the HTTP status in the upload error message when available.
        let failed = |status: Option<u16>| UploadError::Failed(status.map_or_else(|| "Upload failed".to_owned(), |n| format!("Upload failed with status {n}")));
        let info = self.get("/api/info").map_err(|e| UploadError::Failed(e.to_string()))?;
        let tmp = info["paths"]["tmp"].as_str().ok_or_else(|| UploadError::Failed("GET /api/info: no paths.tmp".into()))?;
        let target = format!("{}/uploads/{}/{name}", tmp.trim_end_matches('/'), message_id());
        let path = format!(
            "/api/experimental/fs/write?location%5Bdirectory%5D={}&path={}",
            encode_component(directory),
            encode_component(&target)
        );
        let req = self
            .dress(self.agent().post(format!("{}{path}", self.base)), &[], None)
            .header("Content-Type", "application/octet-stream")
            .header("Content-Length", size.to_string());
        let mut reader = Progress { body, sent: 0, report: sent, stopped: false };
        let result = req.send(ureq::SendBody::from_reader(&mut reader));
        if reader.stopped {
            return Err(UploadError::Aborted);
        }
        let mut resp = result.map_err(|_| failed(None))?;
        let status = resp.status().as_u16();
        if !(200..300).contains(&status) {
            return Err(failed(Some(status)));
        }
        let text = resp.body_mut().read_to_string().map_err(|_| failed(None))?;
        let v: Value = serde_json::from_str(&text).map_err(|_| failed(None))?;
        v["data"]["path"].as_str().map(str::to_owned).ok_or_else(|| failed(None))
    }
}

/// The body as it's read for sending, counting what has gone.
struct Progress<'a> {
    body: &'a mut dyn Read,
    sent: u64,
    report: &'a mut dyn FnMut(u64) -> bool,
    stopped: bool,
}

impl Read for Progress<'_> {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        if self.stopped {
            return Err(std::io::Error::other("upload aborted"));
        }
        let n = self.body.read(buf)?;
        self.sent += n as u64;
        if !(self.report)(self.sent) {
            self.stopped = true;
            return Err(std::io::Error::other("upload aborted"));
        }
        Ok(n)
    }
}
