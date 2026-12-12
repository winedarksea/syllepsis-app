//! Rust face of `PickedFilePlugin.kt`: the display name the provider reports for a picked
//! `content://` URI (`OpenableColumns.DISPLAY_NAME`), so a localized copy can carry the name the
//! user saw instead of a neutral one.

use serde::{Deserialize, Serialize};
use tauri::{plugin::PluginHandle, Manager, Runtime};

#[derive(Serialize)]
struct GetDisplayNameArgs<'a> {
    uri: &'a str,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct GetDisplayNameResponse {
    #[serde(default)]
    display_name: Option<String>,
}

pub struct PickedFileMetadataReader<R: Runtime>(PluginHandle<R>);

impl<R: Runtime> PickedFileMetadataReader<R> {
    pub(crate) fn new(handle: PluginHandle<R>) -> Self {
        Self(handle)
    }

    /// `Ok(None)` when the provider reports no name. The name is untrusted provider text: the
    /// caller must sanitize it before using it in a path. Blocks until the Kotlin command
    /// resolves; the command is dispatched to the Android main thread, so calling this from that
    /// thread deadlocks.
    pub fn display_name(&self, content_uri: &str) -> Result<Option<String>, String> {
        let response: GetDisplayNameResponse = self
            .0
            .run_mobile_plugin("getDisplayName", GetDisplayNameArgs { uri: content_uri })
            .map_err(|error| format!("read display name of {content_uri}: {error}"))?;
        Ok(response.display_name)
    }
}

pub trait PickedFileExt<R: Runtime> {
    fn picked_file_metadata(&self) -> &PickedFileMetadataReader<R>;
}

impl<R: Runtime, T: Manager<R>> PickedFileExt<R> for T {
    fn picked_file_metadata(&self) -> &PickedFileMetadataReader<R> {
        self.state::<PickedFileMetadataReader<R>>().inner()
    }
}
