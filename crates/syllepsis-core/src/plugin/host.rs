//! The WASM runtime that actually *runs* plugins, behind the `extism` feature — the optional half
//! of the seam, exactly as [`crate::crdt::loro_backend`] is the optional CRDT backend.
//!
//! One [`PluginHost`] owns the loaded [`extism::Plugin`] instances and dispatches the two hook
//! calls: `run_import` (bytes → text) and `run_render` (lang+code → html).
//!
//! Trust boundary (a plugin is untrusted code):
//! - Every plugin runs under a per-call wall-clock timeout and a linear-memory cap from
//!   [`PluginSandboxConfig`], so a loop or allocation bomb cannot hang or exhaust the app.
//! - The note-write host functions (`create_note`, `replace_body`, forwarding into
//!   [`super::note_write`]) are linked only into plugins whose manifest declares
//!   [`NOTE_WRITE_CAPABILITY`]. A plugin that imports them without declaring it fails to load.
//! - Even a plugin holding the capability can write only inside an import the user has already
//!   confirmed ([`PluginHost::run_import_with_note_writes`]). The preview import
//!   ([`PluginHost::run_import`], run on every file pick in the Note Importer) and render calls
//!   (which also run during export and publish) are refused at the host function, so previewing a
//!   file or displaying a note can never create or change notes.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use extism::{convert::Json, CurrentPlugin, Function, Manifest, Plugin, UserData, Val, Wasm, PTR};
use serde::{Deserialize, Serialize};

use crate::app::text_import::SourcePageSpan;
use crate::config::PluginSandboxConfig;
use crate::error::{CoreError, CoreResult};
use crate::storage::Book;

use super::manifest::{PluginKind, PluginManifest, NOTE_WRITE_CAPABILITY};
use super::note_write::{self, CreateNoteInput};
use super::registry::PluginRegistry;

/// Plugin output for an import call: the extracted plain text the importer will chunk, plus
/// where each page sits in it when the format has pages.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ImportOutput {
    pub text: String,
    /// Byte spans of `text` per page. Defaulted so plugins built before page support still load.
    #[serde(default)]
    pub pages: Vec<SourcePageSpan>,
}

/// Plugin input for a render call.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RenderInput {
    pub language: String,
    pub code: String,
}

/// Plugin output for a render call: HTML to be sanitized and shown in place of the code block.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RenderOutput {
    pub html: String,
}

/// The open book's root, shared by every plugin's write context. A host-function call opens its
/// own [`Book`] handle from it, sidestepping lock re-entrancy with the caller that is mid-`run_*`.
type SharedBookRoot = Arc<Mutex<Option<PathBuf>>>;

/// Per-plugin state behind the note-write host functions. Only exists for plugins that declared
/// [`NOTE_WRITE_CAPABILITY`].
struct NoteWriteContext {
    plugin_id: String,
    book_root: SharedBookRoot,
    /// True only while this plugin is inside a confirmed import. Set and cleared by
    /// the host while it holds the plugin's mutex, so it never leaks into another call.
    writes_permitted_in_current_call: bool,
}

#[derive(Debug, Clone, Deserialize)]
struct ReplaceBodyInput {
    note_id: String,
    body: String,
}

fn host_error(message: String) -> extism::Error {
    extism::Error::msg(message)
}

/// Gate shared by both write host functions: refuse outside a write-permitted hook, then open the
/// current book. The permission check runs before the plugin's input is even decoded.
fn open_book_for_permitted_write(
    user_data: &UserData<NoteWriteContext>,
    host_function_name: &str,
) -> Result<Book, extism::Error> {
    let context = user_data.get()?;
    let context = context
        .lock()
        .map_err(|_| host_error("plugin write context lock poisoned".to_string()))?;
    if !context.writes_permitted_in_current_call {
        return Err(host_error(format!(
            "plugin '{}' may not call {host_function_name} outside a confirmed import \
             (previews and renders are read-only)",
            context.plugin_id
        )));
    }
    let book_root = context
        .book_root
        .lock()
        .map_err(|_| host_error("plugin book-root lock poisoned".to_string()))?
        .clone()
        .ok_or_else(|| host_error("no book is open".to_string()))?;
    Ok(Book::open(book_root)?)
}

/// `create_note(json) -> note_id`: create a note from a plugin-supplied JSON payload.
fn host_create_note(
    plugin: &mut CurrentPlugin,
    inputs: &[Val],
    outputs: &mut [Val],
    user_data: UserData<NoteWriteContext>,
) -> Result<(), extism::Error> {
    let book = open_book_for_permitted_write(&user_data, "create_note")?;
    let Json(input): Json<CreateNoteInput> = plugin.memory_get_val(&inputs[0])?;
    let note_id = note_write::create_note(&book, &input)?;
    let handle = plugin.memory_new(&note_id)?;
    outputs[0] = plugin.memory_to_val(handle);
    Ok(())
}

/// `replace_body(json{note_id, body}) -> note_id`: replace a note's body wholesale.
fn host_replace_body(
    plugin: &mut CurrentPlugin,
    inputs: &[Val],
    outputs: &mut [Val],
    user_data: UserData<NoteWriteContext>,
) -> Result<(), extism::Error> {
    let book = open_book_for_permitted_write(&user_data, "replace_body")?;
    let Json(input): Json<ReplaceBodyInput> = plugin.memory_get_val(&inputs[0])?;
    note_write::replace_body(&book, &input.note_id, &input.body)?;
    let handle = plugin.memory_new(&input.note_id)?;
    outputs[0] = plugin.memory_to_val(handle);
    Ok(())
}

/// One instantiated plugin plus its write context (present only with the capability).
struct LoadedPlugin {
    /// Behind a `Mutex` because [`Plugin::call`] takes `&mut self`; calls are short.
    plugin: Mutex<Plugin>,
    note_write_context: Option<UserData<NoteWriteContext>>,
}

/// Clears the write permission when the import call ends, including on error or panic, so a
/// failed import cannot leave the plugin write-enabled for its next (render) call.
struct NoteWritePermissionGuard<'a> {
    context: Option<&'a UserData<NoteWriteContext>>,
}

impl<'a> NoteWritePermissionGuard<'a> {
    fn grant(context: Option<&'a UserData<NoteWriteContext>>) -> CoreResult<Self> {
        set_writes_permitted(context, true)?;
        Ok(NoteWritePermissionGuard { context })
    }
}

impl Drop for NoteWritePermissionGuard<'_> {
    fn drop(&mut self) {
        if let Err(error) = set_writes_permitted(self.context, false) {
            tracing::error!(%error, "failed to revoke plugin note-write permission");
        }
    }
}

fn set_writes_permitted(
    context: Option<&UserData<NoteWriteContext>>,
    permitted: bool,
) -> CoreResult<()> {
    let Some(context) = context else {
        return Ok(());
    };
    let context = context
        .get()
        .map_err(|e| CoreError::Plugin(format!("plugin write context: {e}")))?;
    let mut context = context
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    context.writes_permitted_in_current_call = permitted;
    Ok(())
}

/// The loaded set of runnable plugins.
pub struct PluginHost {
    plugins: HashMap<String, LoadedPlugin>,
    book_root: SharedBookRoot,
}

impl PluginHost {
    /// Load every plugin in `registry` into a runnable host under the sandbox `limits`. A plugin
    /// that fails to instantiate (including one importing write functions it did not declare the
    /// capability for) is logged and skipped — one bad plugin must not sink the rest.
    pub fn load(registry: &PluginRegistry, limits: &PluginSandboxConfig) -> PluginHost {
        let book_root: SharedBookRoot = Arc::new(Mutex::new(None));
        let mut plugins = HashMap::new();
        for installed in registry.all() {
            match build_plugin(
                &installed.wasm_path,
                &installed.manifest,
                limits,
                &book_root,
            ) {
                Ok(plugin) => {
                    plugins.insert(installed.manifest.id.clone(), plugin);
                }
                Err(error) => {
                    tracing::warn!(
                        id = %installed.manifest.id,
                        %error,
                        "failed to load plugin into WASM host"
                    );
                }
            }
        }
        PluginHost { plugins, book_root }
    }

    /// Whether the plugin with `plugin_id` instantiated successfully.
    pub fn is_loaded(&self, plugin_id: &str) -> bool {
        self.plugins.contains_key(plugin_id)
    }

    /// Point the note-write host functions at the currently open book (or `None` when closed).
    pub fn set_book_root(&self, root: Option<PathBuf>) {
        *self
            .book_root
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = root;
    }

    /// Run an import-source plugin over raw file bytes, returning the extracted text. Read-only:
    /// note writes are refused even for a plugin holding [`NOTE_WRITE_CAPABILITY`], because this
    /// serves the preview, which runs before the user confirms (and again on every re-pick).
    pub fn run_import(&self, plugin_id: &str, bytes: &[u8]) -> CoreResult<ImportOutput> {
        self.call_import(plugin_id, bytes, false)
    }

    /// [`Self::run_import`] with note writes permitted for the duration of the call. Only for an
    /// entry point that runs after the user confirmed the import; no app command calls it today
    /// (plugin imports go through the text importer's preview-then-commit flow instead).
    ///
    /// The plugin's writes go through a fresh `Book` (`open_book_for_permitted_write`), whose store
    /// change log the app's `SearchCorpusCache` never reads. A caller must invalidate the app's
    /// derived caches with `CacheScope::All` afterwards (the shell's file watcher also reports
    /// the files, but only while it runs).
    pub fn run_import_with_note_writes(
        &self,
        plugin_id: &str,
        bytes: &[u8],
    ) -> CoreResult<ImportOutput> {
        self.call_import(plugin_id, bytes, true)
    }

    fn call_import(
        &self,
        plugin_id: &str,
        bytes: &[u8],
        permit_note_writes: bool,
    ) -> CoreResult<ImportOutput> {
        let loaded = self.loaded_plugin(plugin_id)?;
        let mut plugin = lock_plugin(loaded);
        let _permission = if permit_note_writes {
            Some(NoteWritePermissionGuard::grant(
                loaded.note_write_context.as_ref(),
            )?)
        } else {
            None
        };
        let Json(out): Json<ImportOutput> = plugin
            .call("import", bytes)
            .map_err(|e| CoreError::Plugin(format!("plugin '{plugin_id}' import failed: {e:#}")))?;
        Ok(out)
    }

    /// Run a code-block-renderer plugin over a fenced block, returning (unsanitized) HTML. Writes
    /// stay refused for the whole call (the permission flag is only raised by
    /// `run_import_with_note_writes`).
    pub fn run_render(&self, plugin_id: &str, language: &str, code: &str) -> CoreResult<String> {
        let loaded = self.loaded_plugin(plugin_id)?;
        let mut plugin = lock_plugin(loaded);
        let input = RenderInput {
            language: language.to_string(),
            code: code.to_string(),
        };
        let Json(out): Json<RenderOutput> = plugin
            .call("render", Json(input))
            .map_err(|e| CoreError::Plugin(format!("plugin '{plugin_id}' render failed: {e:#}")))?;
        Ok(out.html)
    }

    fn loaded_plugin(&self, plugin_id: &str) -> CoreResult<&LoadedPlugin> {
        self.plugins
            .get(plugin_id)
            .ok_or_else(|| CoreError::Plugin(format!("plugin '{plugin_id}' is not loaded")))
    }
}

fn lock_plugin(loaded: &LoadedPlugin) -> MutexGuard<'_, Plugin> {
    // A panic mid-call leaves the Extism instance in an unknown state, but Extism resets the
    // instance before each call, so recovering the guard is safe.
    loaded
        .plugin
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// The Extism manifest for one plugin with the sandbox limits applied. The timeout follows the
/// plugin's kind because a plugin only ever serves one hook.
pub(crate) fn sandboxed_extism_manifest(
    wasm: Wasm,
    kind: PluginKind,
    limits: &PluginSandboxConfig,
) -> Manifest {
    let call_timeout_ms = match kind {
        PluginKind::CodeBlockRenderer => limits.render_call_timeout_ms,
        PluginKind::ImportSource => limits.import_call_timeout_ms,
    };
    Manifest::new([wasm])
        .with_timeout(Duration::from_millis(call_timeout_ms))
        .with_memory_max(limits.max_memory_pages)
}

/// Instantiate one Extism plugin from its `.wasm`, linking the note-write host functions only if
/// the manifest declares [`NOTE_WRITE_CAPABILITY`].
fn build_plugin(
    wasm_path: &Path,
    plugin_manifest: &PluginManifest,
    limits: &PluginSandboxConfig,
    book_root: &SharedBookRoot,
) -> CoreResult<LoadedPlugin> {
    let extism_manifest =
        sandboxed_extism_manifest(Wasm::file(wasm_path), plugin_manifest.kind, limits);
    let note_write_context = plugin_manifest
        .declares_capability(NOTE_WRITE_CAPABILITY)
        .then(|| {
            UserData::new(NoteWriteContext {
                plugin_id: plugin_manifest.id.clone(),
                book_root: Arc::clone(book_root),
                writes_permitted_in_current_call: false,
            })
        });
    let functions: Vec<Function> = match &note_write_context {
        Some(context) => vec![
            Function::new(
                "create_note",
                [PTR],
                [PTR],
                context.clone(),
                host_create_note,
            ),
            Function::new(
                "replace_body",
                [PTR],
                [PTR],
                context.clone(),
                host_replace_body,
            ),
        ],
        None => Vec::new(),
    };
    let plugin = Plugin::new(&extism_manifest, functions, true)
        .map_err(|e| CoreError::Plugin(format!("instantiate {}: {e}", wasm_path.display())))?;
    Ok(LoadedPlugin {
        plugin: Mutex::new(plugin),
        note_write_context,
    })
}

#[cfg(test)]
#[path = "host_tests.rs"]
mod tests;
