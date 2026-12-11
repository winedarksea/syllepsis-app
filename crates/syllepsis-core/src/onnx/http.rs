//! The real [`ModelFetcher`]: a blocking HTTP download from Hugging Face (feature `onnx`).
//!
//! This is the side-effecting half of [`download`](super::download) that the pure planning and
//! orchestration are tested without. It streams a response straight to disk via a `.part`
//! temp file that is renamed only on full success, so an interrupted download never leaves a
//! truncated file that the cache would later mistake for "present". Redirects (Hugging Face
//! serves LFS weights from a CDN via 302) are followed by reqwest's default policy.

use std::fs::OpenOptions;
use std::io::{Read, Write};
use std::time::Duration;

use crate::error::{CoreError, CoreResult};
use crate::onnx::download::{DownloadItem, ModelFetcher};

const MAX_DOWNLOAD_ATTEMPTS: usize = 5;
const INITIAL_RETRY_DELAY: Duration = Duration::from_secs(1);
/// Bytes streamed between checks of [`DownloadControl::keep_going`] and progress reports.
const STREAM_CHUNK_BYTES: usize = 256 * 1024;
/// Starts the message of the error a paused download returns; see [`is_paused_download_error`].
const DOWNLOAD_PAUSED_MESSAGE_PREFIX: &str = "model download paused";

/// Whether `error` is a download pausing (its `.part` bytes kept), not failing. Matches the error
/// itself: its `Display` adds a "model error: " prefix.
pub fn is_paused_download_error(error: &CoreError) -> bool {
    matches!(error, CoreError::Model(message) if message.starts_with(DOWNLOAD_PAUSED_MESSAGE_PREFIX))
}

/// Called with a file and the bytes of it on disk so far.
pub type DownloadProgressCallback = Box<dyn Fn(&DownloadItem, u64) + Send + Sync>;

/// Lets a caller pause a download between chunks (a phone unplugged or left Wi-Fi) and follow its
/// progress. A paused file keeps its `.part` bytes and resumes with a Range request next time.
pub struct DownloadControl {
    /// Checked between chunks; `false` pauses.
    pub keep_going: Box<dyn Fn() -> bool + Send + Sync>,
    /// Bytes of `item` on disk so far, after each chunk.
    pub on_progress: DownloadProgressCallback,
}

/// Downloads model files over HTTPS with a blocking client.
pub struct HttpModelFetcher {
    client: reqwest::blocking::Client,
    control: Option<DownloadControl>,
}

/// Why one attempt stopped short.
enum AttemptError {
    Paused,
    Failed(String),
}

impl HttpModelFetcher {
    /// Build a fetcher with a long timeout suited to multi-hundred-MB weight files.
    pub fn new() -> CoreResult<HttpModelFetcher> {
        let client = reqwest::blocking::Client::builder()
            .user_agent("syllepsis/0.1 (+https://github.com/)")
            // Weights are large; allow a generous read timeout but keep connect short.
            .connect_timeout(std::time::Duration::from_secs(30))
            .build()
            .map_err(|e| CoreError::Model(format!("http client init failed: {e}")))?;
        Ok(HttpModelFetcher {
            client,
            control: None,
        })
    }

    /// A fetcher that can be paused and reports progress (see [`DownloadControl`]).
    pub fn with_control(control: DownloadControl) -> CoreResult<HttpModelFetcher> {
        let mut fetcher = Self::new()?;
        fetcher.control = Some(control);
        Ok(fetcher)
    }

    fn should_keep_going(&self) -> bool {
        self.control
            .as_ref()
            .is_none_or(|control| (control.keep_going)())
    }

    fn report_progress(&self, item: &DownloadItem, bytes_on_disk: u64) {
        if let Some(control) = &self.control {
            (control.on_progress)(item, bytes_on_disk);
        }
    }
}

impl ModelFetcher for HttpModelFetcher {
    fn fetch(&self, item: &DownloadItem) -> CoreResult<()> {
        let part = partial_download_path(&item.dest);
        remove_oversized_partial_file(&part, item.size_bytes)?;

        let mut last_error = None;
        for attempt in 1..=MAX_DOWNLOAD_ATTEMPTS {
            let existing_bytes = part.metadata().map(|metadata| metadata.len()).unwrap_or(0);
            if item
                .size_bytes
                .is_some_and(|expected_bytes| existing_bytes == expected_bytes)
            {
                break;
            }

            if !self.should_keep_going() {
                return Err(paused_error(item, existing_bytes));
            }
            match self.download_attempt(item, &part, existing_bytes) {
                Err(AttemptError::Paused) => {
                    let kept_bytes = part.metadata().map(|metadata| metadata.len()).unwrap_or(0);
                    return Err(paused_error(item, kept_bytes));
                }
                Ok(()) => {
                    let downloaded_bytes =
                        part.metadata().map(|metadata| metadata.len()).unwrap_or(0);
                    if item
                        .size_bytes
                        .is_none_or(|expected_bytes| downloaded_bytes == expected_bytes)
                    {
                        break;
                    }
                    last_error = Some(format!(
                        "incomplete response: downloaded {downloaded_bytes} of {} bytes",
                        item.size_bytes.unwrap()
                    ));
                }
                Err(AttemptError::Failed(error)) => last_error = Some(error),
            }

            if attempt < MAX_DOWNLOAD_ATTEMPTS {
                std::thread::sleep(INITIAL_RETRY_DELAY * attempt as u32);
            }
        }

        if let Some(expected_bytes) = item.size_bytes {
            let downloaded_bytes = part.metadata().map(|metadata| metadata.len()).unwrap_or(0);
            if downloaded_bytes != expected_bytes {
                return Err(CoreError::Model(format!(
                    "download {} failed after {MAX_DOWNLOAD_ATTEMPTS} attempts \
                     ({downloaded_bytes}/{expected_bytes} bytes retained for resume): {}",
                    item.url,
                    last_error.unwrap_or_else(|| "incomplete response".to_string())
                )));
            }
        } else if let Some(error) = last_error {
            return Err(CoreError::Model(format!(
                "download {} failed after {MAX_DOWNLOAD_ATTEMPTS} attempts: {error}",
                item.url
            )));
        }

        std::fs::rename(&part, &item.dest)
            .map_err(|e| CoreError::Model(format!("finalize {}: {e}", item.dest.display())))?;
        Ok(())
    }
}

impl HttpModelFetcher {
    fn download_attempt(
        &self,
        item: &DownloadItem,
        part: &std::path::Path,
        existing_bytes: u64,
    ) -> Result<(), AttemptError> {
        let failed = AttemptError::Failed;
        let mut request = self.client.get(&item.url);
        if existing_bytes > 0 {
            request = request.header(reqwest::header::RANGE, format!("bytes={existing_bytes}-"));
        }
        let mut response = request
            .send()
            .map_err(|error| failed(format!("GET failed: {error}")))?
            .error_for_status()
            .map_err(|error| failed(format!("GET returned error: {error}")))?;

        let server_honored_range =
            existing_bytes > 0 && response.status() == reqwest::StatusCode::PARTIAL_CONTENT;
        let mut file = OpenOptions::new()
            .create(true)
            .write(true)
            .append(server_honored_range)
            .truncate(!server_honored_range)
            .open(part)
            .map_err(|error| failed(format!("open {}: {error}", part.display())))?;

        let mut bytes_on_disk = if server_honored_range {
            existing_bytes
        } else {
            0
        };
        let mut buffer = vec![0_u8; STREAM_CHUNK_BYTES];
        loop {
            let read = response.read(&mut buffer).map_err(|error| {
                failed(format!("stream response into {}: {error}", part.display()))
            })?;
            if read == 0 {
                break;
            }
            file.write_all(&buffer[..read])
                .map_err(|error| failed(format!("write {}: {error}", part.display())))?;
            bytes_on_disk += read as u64;
            self.report_progress(item, bytes_on_disk);
            if !self.should_keep_going() {
                file.flush()
                    .map_err(|error| failed(format!("flush {}: {error}", part.display())))?;
                return Err(AttemptError::Paused);
            }
        }
        file.flush()
            .map_err(|error| failed(format!("flush {}: {error}", part.display())))
    }
}

/// `<file name>.part`, never `with_extension`: `model.onnx` and `model.onnx_data` would share
/// `model.part`, and a paused download of one would resume as the other.
fn partial_download_path(destination: &std::path::Path) -> std::path::PathBuf {
    let mut file_name = destination
        .file_name()
        .map(std::ffi::OsStr::to_os_string)
        .unwrap_or_default();
    file_name.push(".part");
    destination.with_file_name(file_name)
}

fn paused_error(item: &DownloadItem, kept_bytes: u64) -> CoreError {
    CoreError::Model(format!(
        "{DOWNLOAD_PAUSED_MESSAGE_PREFIX}: {} ({kept_bytes} bytes kept for resume)",
        item.url
    ))
}

fn remove_oversized_partial_file(
    part: &std::path::Path,
    expected_size_bytes: Option<u64>,
) -> CoreResult<()> {
    let Some(expected_size_bytes) = expected_size_bytes else {
        return Ok(());
    };
    let Ok(metadata) = part.metadata() else {
        return Ok(());
    };
    if metadata.len() > expected_size_bytes {
        std::fs::remove_file(part)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn weights_and_their_external_data_never_share_a_partial_file() {
        let directory = std::path::Path::new("models/embeddinggemma-2/onnx");
        let weights = partial_download_path(&directory.join("model_quantized.onnx"));
        let data = partial_download_path(&directory.join("model_quantized.onnx_data"));
        assert_eq!(weights, directory.join("model_quantized.onnx.part"));
        assert_eq!(data, directory.join("model_quantized.onnx_data.part"));
    }

    #[test]
    fn a_pause_is_told_apart_from_a_failure_whatever_its_display_prefix() {
        let item = DownloadItem {
            url: "https://example.invalid/model.onnx".into(),
            dest: std::path::PathBuf::from("model.onnx"),
            sha256: None,
            size_bytes: Some(10),
        };
        let paused = paused_error(&item, 4);
        assert!(paused.to_string().starts_with("model error: "));
        assert!(is_paused_download_error(&paused));
        assert!(!is_paused_download_error(&CoreError::Model(
            "HTTP 503 for https://example.invalid/model.onnx".into()
        )));
    }
}
