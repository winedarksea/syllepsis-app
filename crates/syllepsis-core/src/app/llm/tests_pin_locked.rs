//! Decision 6: AI tools on a PIN-locked note the user unlocked. The note is read with the session
//! key, every result and archive is sealed, applies re-encrypt, and no file ever holds plaintext.

use std::path::Path;

use super::*;
use crate::app::commands::{create_note, update_note};
use crate::app::commentary::{
    apply_commentary, apply_commentary_with_pin_key, list_commentary, list_commentary_with_pin_key,
    ApplyCommentaryOptions,
};
use crate::app::dto::NoteDto;
use crate::app::pinlock::{set_book_pin, set_note_pin_locked};
use crate::config::LlmRouting;
use crate::llm::{LlmProvider, LlmRequest, LlmResponse};
use crate::model::{CommentaryKind, CommentaryTargetField, ObjectType};
use crate::pinlock::{decrypt_note, unseal_commentary_note};

const SECRET_BODY: &str = "Zanzibar vault combination is 31-41-59.";
const SECRET_SUMMARY: &str = "Quagga summary of the vault.";
const AI_REWRITE: &str = "Xylophone rewrite: the vault opens with 31-41-59.";
const AI_SUMMARY: &str = "Narwhal summary written by the model.";

fn locked_book_and_note() -> (tempfile::TempDir, Book, NoteDto, BookKey) {
    let dir = tempfile::tempdir().unwrap();
    let book = Book::create(dir.path(), "Test").unwrap();
    let mut note = create_note(&book, ObjectType::Note, "Vault", None).unwrap();
    note.body = SECRET_BODY.into();
    note.summary = SECRET_SUMMARY.into();
    let note = update_note(&book, note).unwrap();
    let key = set_book_pin(&book, "1234", None).unwrap();
    set_note_pin_locked(&book, &note.id, true, &key).unwrap();
    (dir, book, note, key)
}

/// Records the prompt it was given and answers with a fixed reply.
struct RecordingProvider {
    reply: &'static str,
    seen_user_prompt: std::sync::Mutex<String>,
}

impl LlmProvider for RecordingProvider {
    fn name(&self) -> &str {
        crate::llm::selection::LOCAL_PROVIDER
    }

    fn complete(&self, request: &LlmRequest) -> CoreResult<LlmResponse> {
        *self.seen_user_prompt.lock().unwrap() = request.user.clone();
        Ok(LlmResponse {
            text: self.reply.to_string(),
            truncated: false,
        })
    }
}

fn generate(
    book: &Book,
    note_id: &str,
    task: LlmTask,
    key: Option<&BookKey>,
) -> CoreResult<Proposal> {
    let reply = if task == LlmTask::Summarize {
        AI_SUMMARY
    } else {
        AI_REWRITE
    };
    let service = LlmService::new(
        Box::new(RecordingProvider {
            reply,
            seen_user_prompt: Default::default(),
        }),
        LlmRouting::default(),
    );
    generate_proposal_with_service_and_options(
        book,
        &service,
        note_id,
        task,
        None,
        &LlmTaskOptions::default(),
        key,
    )
}

/// Every file under the book root, as raw bytes, must be free of each plaintext.
fn assert_no_file_contains(root: &Path, plaintexts: &[&str]) {
    let mut directories = vec![root.to_path_buf()];
    while let Some(directory) = directories.pop() {
        for entry in std::fs::read_dir(&directory).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                directories.push(path);
                continue;
            }
            let text = String::from_utf8_lossy(&std::fs::read(&path).unwrap()).into_owned();
            for plaintext in plaintexts {
                assert!(
                    !text.contains(plaintext),
                    "{} holds plaintext {plaintext:?}",
                    path.display()
                );
            }
        }
    }
}

fn only_commentary(book: &Book) -> Note {
    let mut all = book.read_all_commentary_notes().unwrap();
    assert_eq!(all.len(), 1, "expected exactly one commentary");
    all.remove(0)
}

#[test]
fn a_locked_note_without_a_session_key_is_never_read_or_stored() {
    let (dir, mut book, note, _key) = locked_book_and_note();
    book.config.llm.routing.rewrite = ModelRef::new("anthropic", "claude-opus");

    assert!(matches!(
        generate(&book, &note.id, LlmTask::Rewrite, None).unwrap_err(),
        CoreError::Locked(_)
    ));
    let cloud = prepare_cloud_prompt_with_options(
        &book,
        &note.id,
        LlmTask::Rewrite,
        None,
        &LlmTaskOptions::default(),
        None,
    )
    .unwrap_err();
    assert!(matches!(cloud, CoreError::Locked(_)), "{cloud}");
    let proposal = Proposal::new(
        NoteId::parse(&note.id).unwrap(),
        LlmTask::Rewrite,
        ModelRef::new("anthropic", "claude-opus"),
        AI_REWRITE,
        true,
    );
    let error = store_llm_result_as_commentary_with_pin_key(&book, &proposal, None, None, None)
        .unwrap_err();
    assert!(matches!(error, CoreError::Locked(_)), "{error}");
    assert!(book.read_all_commentary_notes().unwrap().is_empty());
    assert_no_file_contains(dir.path(), &[AI_REWRITE, SECRET_BODY]);
}

#[test]
fn an_unlocked_note_is_prompted_in_plaintext_and_its_result_is_stored_sealed() {
    let (dir, mut book, note, key) = locked_book_and_note();
    // Auto-accept must not touch a PIN-locked note even when it is on.
    book.config.llm.auto_accept = true;
    book.config.llm.routing.rewrite = ModelRef::new("anthropic", "claude-opus");

    let cloud_prompt = prepare_cloud_prompt_with_options(
        &book,
        &note.id,
        LlmTask::Rewrite,
        None,
        &LlmTaskOptions::default(),
        Some(&key),
    )
    .unwrap();
    assert!(cloud_prompt.user.contains(SECRET_BODY));

    let proposal = generate(&book, &note.id, LlmTask::Rewrite, Some(&key)).unwrap();
    let stored = store_llm_result_as_commentary_with_pin_key(
        &book,
        &proposal,
        Some("job-1"),
        None,
        Some(&key),
    )
    .unwrap();
    assert!(stored.auto_applied_note.is_none());

    let sealed = only_commentary(&book);
    assert!(sealed.is_pin_locked());
    let unsealed = unseal_commentary_note(&sealed, &key).unwrap();
    assert_eq!(unsealed.body, AI_REWRITE);
    let metadata = unsealed.commentary.as_ref().unwrap();
    assert_eq!(metadata.base_body.as_deref(), Some(SECRET_BODY));
    assert_eq!(
        metadata.base_body_sha256.as_deref(),
        Some(note_body_sha256_hex(SECRET_BODY).as_str())
    );
    assert!(metadata.base_crdt_snapshot_b64.is_none());
    assert!(metadata.review_warnings.is_empty());

    let hashes = [
        note_body_sha256_hex(SECRET_BODY),
        note_body_sha256_hex(SECRET_SUMMARY),
    ];
    assert_no_file_contains(
        dir.path(),
        &[
            AI_REWRITE,
            SECRET_BODY,
            SECRET_SUMMARY,
            &hashes[0],
            &hashes[1],
        ],
    );
}

#[test]
fn a_summary_result_seals_its_summary_hash_and_review_warnings_survive_sealing() {
    let (dir, book, note, key) = locked_book_and_note();
    let mut proposal = generate(&book, &note.id, LlmTask::Summarize, Some(&key)).unwrap();
    proposal.truncated = true;
    store_llm_result_as_commentary_with_pin_key(&book, &proposal, None, None, Some(&key)).unwrap();

    let sealed = only_commentary(&book);
    let sealed_metadata = sealed.commentary.as_ref().unwrap();
    assert_eq!(
        sealed_metadata.review_warnings,
        vec![crate::model::CommentaryReviewWarning::Truncated]
    );
    let unsealed = unseal_commentary_note(&sealed, &key).unwrap();
    assert_eq!(
        unsealed
            .commentary
            .as_ref()
            .unwrap()
            .base_summary_sha256
            .as_deref(),
        Some(note_body_sha256_hex(SECRET_SUMMARY).as_str())
    );
    assert_no_file_contains(
        dir.path(),
        &[
            AI_SUMMARY,
            SECRET_SUMMARY,
            &note_body_sha256_hex(SECRET_SUMMARY),
        ],
    );
}

#[test]
fn listing_opens_sealed_commentary_only_with_the_key() {
    let (_dir, book, note, key) = locked_book_and_note();
    let proposal = generate(&book, &note.id, LlmTask::Rewrite, Some(&key)).unwrap();
    store_llm_result_as_commentary_with_pin_key(&book, &proposal, None, None, Some(&key)).unwrap();

    let without_key = list_commentary(&book, &note.id, false).unwrap();
    assert_eq!(without_key.len(), 1);
    assert!(without_key[0].sealed);
    assert!(without_key[0].body.is_empty());
    assert!(without_key[0].metadata.base_body.is_none());

    let with_key = list_commentary_with_pin_key(&book, &note.id, false, Some(&key)).unwrap();
    assert!(!with_key[0].sealed);
    assert_eq!(with_key[0].body, AI_REWRITE);
    assert_eq!(with_key[0].metadata.base_body.as_deref(), Some(SECRET_BODY));
}

#[test]
fn apply_on_an_unlocked_note_re_encrypts_it_and_seals_the_previous_version() {
    let (dir, book, note, key) = locked_book_and_note();
    let proposal = generate(&book, &note.id, LlmTask::Rewrite, Some(&key)).unwrap();
    let stored =
        store_llm_result_as_commentary_with_pin_key(&book, &proposal, None, None, Some(&key))
            .unwrap();
    let commentary_id = stored.commentary.id.clone();

    let refused =
        apply_commentary(&book, &commentary_id, ApplyCommentaryOptions::default()).unwrap_err();
    assert!(matches!(refused, CoreError::Locked(_)), "{refused}");

    let applied = apply_commentary_with_pin_key(
        &book,
        &commentary_id,
        ApplyCommentaryOptions::default(),
        Some(&key),
    )
    .unwrap();
    assert!(
        applied.pin_locked,
        "the returned DTO is the stored, still-locked note"
    );

    let parent_id = NoteId::parse(&note.id).unwrap();
    let stored_parent = book.store.read_note(&parent_id).unwrap();
    assert!(stored_parent.is_pin_locked());
    let plain_parent = decrypt_note(&stored_parent, &key).unwrap();
    assert_eq!(plain_parent.body, AI_REWRITE);
    assert_eq!(plain_parent.summary, SECRET_SUMMARY);
    assert!(plain_parent.metadata.authorship.ai_generated);

    let footnote = book
        .read_all_commentary_notes()
        .unwrap()
        .into_iter()
        .find(|commentary| commentary.commentary.as_ref().unwrap().kind == CommentaryKind::Footnote)
        .expect("the replaced body is archived");
    assert!(footnote.is_pin_locked());
    let footnote = unseal_commentary_note(&footnote, &key).unwrap();
    assert_eq!(footnote.body, SECRET_BODY);
    assert_eq!(
        footnote.commentary.as_ref().unwrap().target_field,
        Some(CommentaryTargetField::Body)
    );

    assert_no_file_contains(dir.path(), &[AI_REWRITE, SECRET_BODY, SECRET_SUMMARY]);
}

#[test]
fn a_stale_sealed_proposal_needs_an_explicit_replace() {
    let (dir, book, note, key) = locked_book_and_note();
    let mut proposal = generate(&book, &note.id, LlmTask::Rewrite, Some(&key)).unwrap();
    proposal.base_body_sha256 = Some(note_body_sha256_hex("an older body"));
    let stored =
        store_llm_result_as_commentary_with_pin_key(&book, &proposal, None, None, Some(&key))
            .unwrap();

    let stale = apply_commentary_with_pin_key(
        &book,
        &stored.commentary.id,
        ApplyCommentaryOptions::default(),
        Some(&key),
    )
    .unwrap_err();
    assert!(stale.to_string().contains("stale"), "{stale}");

    apply_commentary_with_pin_key(
        &book,
        &stored.commentary.id,
        ApplyCommentaryOptions {
            force_replace: true,
            ..Default::default()
        },
        Some(&key),
    )
    .unwrap();
    let plain = decrypt_note(
        &book
            .store
            .read_note(&NoteId::parse(&note.id).unwrap())
            .unwrap(),
        &key,
    )
    .unwrap();
    assert_eq!(plain.body, AI_REWRITE);
    assert_no_file_contains(dir.path(), &[AI_REWRITE, SECRET_BODY]);
}

/// The plaintext of a locked note must never be written before it is sealed: building a result or
/// an archive footnote is purely in memory, so a failed seal or a crash leaves no clear file.
#[test]
fn building_commentary_for_a_locked_parent_writes_nothing() {
    let (dir, book, note, key) = locked_book_and_note();
    let stored = book
        .store
        .read_note(&NoteId::parse(&note.id).unwrap())
        .unwrap();
    let plain_parent = decrypt_note(&stored, &key).unwrap();
    let proposal = generate(&book, &note.id, LlmTask::Rewrite, Some(&key)).unwrap();

    let built = crate::app::commentary::build_proposal_commentary(
        &book,
        &plain_parent,
        true,
        &proposal,
        None,
        None,
    )
    .unwrap();
    assert_eq!(
        built.commentary.as_ref().unwrap().base_body.as_deref(),
        Some(SECRET_BODY)
    );
    crate::app::commentary::build_previous_field_version_commentary(
        &book,
        &plain_parent,
        CommentaryTargetField::Body,
        SECRET_BODY,
    )
    .unwrap();

    assert!(book.read_all_commentary_notes().unwrap().is_empty());
    assert_no_file_contains(dir.path(), &[SECRET_BODY, AI_REWRITE]);
}

#[test]
fn listing_with_the_key_reseals_a_summary_hash_left_in_clear() {
    let (_dir, book, note, key) = locked_book_and_note();
    let proposal = generate(&book, &note.id, LlmTask::Summarize, Some(&key)).unwrap();
    store_llm_result_as_commentary_with_pin_key(&book, &proposal, None, None, Some(&key)).unwrap();
    let clear_hash = note_body_sha256_hex(SECRET_SUMMARY);
    let mut legacy = only_commentary(&book);
    legacy.commentary.as_mut().unwrap().base_summary_sha256 = Some(clear_hash.clone());
    book.save_commentary_note(&legacy).unwrap();

    let listed = list_commentary_with_pin_key(&book, &note.id, false, Some(&key)).unwrap();
    assert_eq!(
        listed[0].metadata.base_summary_sha256.as_deref(),
        Some(clear_hash.as_str())
    );
    let on_disk = only_commentary(&book);
    let stored_hash = on_disk
        .commentary
        .as_ref()
        .unwrap()
        .base_summary_sha256
        .clone();
    assert_ne!(stored_hash.as_deref(), Some(clear_hash.as_str()));
    assert!(stored_hash.unwrap().contains(':'));
}
