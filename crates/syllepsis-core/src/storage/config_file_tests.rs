use super::*;

fn new_book(directory: &tempfile::TempDir) -> Book {
    Book::create(directory.path().join("book"), "Config revisions").unwrap()
}

/// Edit `_config.yaml` the way another editor would: plain text replacement, not through the app.
fn edit_config_externally(book: &Book, from: &str, to: &str) {
    let path = layout::config_path(&book.root);
    let text = std::fs::read_to_string(&path).unwrap();
    assert!(text.contains(from), "fixture text {from:?} not in config");
    std::fs::write(&path, text.replacen(from, to, 1)).unwrap();
}

#[test]
fn revision_matches_the_bytes_written_and_changes_with_each_save() {
    let directory = tempfile::tempdir().unwrap();
    let mut book = new_book(&directory);
    let on_disk = std::fs::read(layout::config_path(&book.root)).unwrap();
    assert_eq!(
        book.config_revision(),
        config_revision_for_bytes(Some(&on_disk))
    );
    assert_eq!(
        Book::open(&book.root).unwrap().config_revision(),
        book.config_revision()
    );

    let before = book.config_revision().to_string();
    book.update_config_if_unchanged(&before, |config| config.privacy.unlock_delay_hours = 72)
        .unwrap();
    assert_ne!(book.config_revision(), before);
    assert_eq!(book.config.privacy.unlock_delay_hours, 72);
    assert_eq!(
        Book::open(&book.root)
            .unwrap()
            .config
            .privacy
            .unlock_delay_hours,
        72
    );
}

#[test]
fn external_edit_to_another_field_of_the_same_section_rejects_a_stale_save_and_survives() {
    let directory = tempfile::tempdir().unwrap();
    let mut book = new_book(&directory);
    let form_revision = book.config_revision().to_string();
    let mut form_privacy = book.config.privacy.clone();
    let default_confirmation_hours = form_privacy.confirmation_delay_hours;
    edit_config_externally(
        &book,
        &format!("confirmation_delay_hours: {default_confirmation_hours}"),
        "confirmation_delay_hours: 99",
    );
    let externally_edited_bytes = std::fs::read(layout::config_path(&book.root)).unwrap();

    // The form changed a different privacy field and sends its whole (stale) section.
    form_privacy.unlock_delay_hours = 5;
    let error = book
        .update_config_if_unchanged(&form_revision, |config| config.privacy = form_privacy)
        .unwrap_err();

    let ConfigUpdateError::Stale {
        current,
        current_revision,
    } = error
    else {
        panic!("expected a stale-config refusal, got {error:?}");
    };
    assert_eq!(current.privacy.confirmation_delay_hours, 99);
    assert_ne!(current.privacy.unlock_delay_hours, 5);
    assert_eq!(
        current_revision,
        config_revision_for_bytes(Some(&externally_edited_bytes))
    );
    assert_eq!(
        std::fs::read(layout::config_path(&book.root)).unwrap(),
        externally_edited_bytes,
        "a refused save must not touch the file"
    );
    // The book adopted the external edit, so a re-applied save on the new revision keeps it.
    assert_eq!(book.config_revision(), current_revision);
    book.update_config_if_unchanged(&current_revision, |config| {
        config.privacy.unlock_delay_hours = 5
    })
    .unwrap();
    let reopened = Book::open(&book.root).unwrap();
    assert_eq!(reopened.config.privacy.confirmation_delay_hours, 99);
    assert_eq!(reopened.config.privacy.unlock_delay_hours, 5);
}

#[test]
fn an_unparseable_config_on_disk_refuses_to_save_and_is_left_as_is() {
    let directory = tempfile::tempdir().unwrap();
    let mut book = new_book(&directory);
    let path = layout::config_path(&book.root);
    let broken = b"privacy: [unclosed\n";
    std::fs::write(&path, broken).unwrap();
    // Even a caller holding the matching revision for the broken bytes may not overwrite them.
    let broken_revision = config_revision_for_bytes(Some(broken));
    let before_config_revision = book.config_revision().to_string();

    for expected in [before_config_revision.as_str(), broken_revision.as_str()] {
        let error = book
            .update_config_if_unchanged(expected, |config| config.privacy.unlock_delay_hours = 1)
            .unwrap_err();
        assert!(
            matches!(error, ConfigUpdateError::UnparseableOnDisk(_)),
            "{error:?}"
        );
    }
    assert_eq!(std::fs::read(&path).unwrap(), broken);
    assert_eq!(book.config_revision(), before_config_revision);
}

#[test]
fn a_save_keeps_unknown_keys_written_to_disk_by_another_build() {
    let directory = tempfile::tempdir().unwrap();
    let mut book = new_book(&directory);
    edit_config_externally(&book, "privacy:\n", "privacy:\n  future_knob: kept\n");
    book.reload_config_if_changed_on_disk().unwrap();
    // A client that never saw `future_knob` sends the section without it.
    let privacy = crate::config::PrivacyConfig {
        unlock_delay_hours: 3,
        ..Default::default()
    };
    let revision = book.config_revision().to_string();
    book.update_config_if_unchanged(&revision, |config| config.privacy = privacy)
        .unwrap();
    let text = std::fs::read_to_string(layout::config_path(&book.root)).unwrap();
    assert!(text.contains("future_knob: kept"), "{text}");
}

#[test]
fn a_save_keeps_prompt_overrides_for_tasks_only_a_newer_build_knows() {
    use crate::llm::LlmTask;
    let directory = tempfile::tempdir().unwrap();
    let book = new_book(&directory);
    edit_config_externally(
        &book,
        "llm:\n",
        "llm:\n  prompt_overrides:\n    summarize: Be brief.\n    task_from_a_newer_app: Keep me.\n",
    );
    let mut book = Book::open(&book.root).unwrap();
    assert_eq!(book.config.llm.prompt_overrides.len(), 1);

    // A settings save of the whole llm section, as the prompts panel sends it.
    let mut llm = book.config.llm.clone();
    llm.prompt_overrides
        .insert(LlmTask::FactCheck, "Check facts.".into());
    let revision = book.config_revision().to_string();
    book.update_config_if_unchanged(&revision, |config| config.llm = llm)
        .unwrap();
    let text = std::fs::read_to_string(layout::config_path(&book.root)).unwrap();
    assert!(text.contains("task_from_a_newer_app: Keep me."), "{text}");

    let reopened = Book::open(&book.root).unwrap();
    assert_eq!(
        reopened.config.llm.prompt_override(LlmTask::Summarize),
        Some("Be brief.")
    );
    assert_eq!(
        reopened.config.llm.prompt_override(LlmTask::FactCheck),
        Some("Check facts.")
    );
    assert_eq!(reopened.config.llm.prompt_overrides.len(), 2);

    // A save that never touches the llm section keeps it too.
    let mut book = reopened;
    let revision = book.config_revision().to_string();
    book.update_config_if_unchanged(&revision, |config| config.search.result_limit = 21)
        .unwrap();
    let text = std::fs::read_to_string(layout::config_path(&book.root)).unwrap();
    assert!(text.contains("task_from_a_newer_app: Keep me."), "{text}");
}

#[test]
fn a_save_keeps_malformed_prompt_overrides_it_could_not_read() {
    use crate::llm::LlmTask;
    let directory = tempfile::tempdir().unwrap();
    let book = new_book(&directory);
    edit_config_externally(
        &book,
        "llm:\n",
        "llm:\n  prompt_overrides:\n    summarize:\n    - first\n    - second\n    grammar: Fix it.\n",
    );
    let mut book = Book::open(&book.root).unwrap();
    assert_eq!(book.config.llm.prompt_overrides.len(), 1);
    let revision = book.config_revision().to_string();
    book.update_config_if_unchanged(&revision, |config| config.search.result_limit = 21)
        .unwrap();
    let text = std::fs::read_to_string(layout::config_path(&book.root)).unwrap();
    assert!(text.contains("- first"), "{text}");
    assert!(text.contains("grammar: Fix it."), "{text}");

    // The user writing a prompt for the same task replaces the unreadable one.
    let revision = book.config_revision().to_string();
    book.update_config_if_unchanged(&revision, |config| {
        config
            .llm
            .prompt_overrides
            .insert(LlmTask::Summarize, "Be brief.".into());
    })
    .unwrap();
    let text = std::fs::read_to_string(layout::config_path(&book.root)).unwrap();
    assert!(!text.contains("- first"), "{text}");
    let reopened = Book::open(&book.root).unwrap();
    assert_eq!(
        reopened.config.llm.prompt_override(LlmTask::Summarize),
        Some("Be brief.")
    );
}

#[test]
fn a_save_keeps_a_prompt_overrides_list_it_could_not_read() {
    let directory = tempfile::tempdir().unwrap();
    let book = new_book(&directory);
    edit_config_externally(
        &book,
        "llm:\n",
        "llm:\n  prompt_overrides:\n  - summarize\n",
    );
    let mut book = Book::open(&book.root).unwrap();
    assert!(book.config.llm.prompt_overrides.is_empty());
    let revision = book.config_revision().to_string();
    book.update_config_if_unchanged(&revision, |config| config.search.result_limit = 21)
        .unwrap();
    let text = std::fs::read_to_string(layout::config_path(&book.root)).unwrap();
    assert!(text.contains("- summarize"), "{text}");
}

#[test]
fn saving_an_override_over_an_unreadable_prompt_overrides_list_is_refused() {
    use crate::llm::LlmTask;
    let directory = tempfile::tempdir().unwrap();
    let book = new_book(&directory);
    edit_config_externally(
        &book,
        "llm:\n",
        "llm:\n  prompt_overrides:\n  - summarize\n",
    );
    let mut book = Book::open(&book.root).unwrap();
    let before = std::fs::read_to_string(layout::config_path(&book.root)).unwrap();
    let revision = book.config_revision().to_string();
    let error = book
        .update_config_if_unchanged(&revision, |config| {
            config
                .llm
                .prompt_overrides
                .insert(LlmTask::Summarize, "Be brief.".into());
        })
        .unwrap_err();
    assert!(
        error.to_string().contains("llm.prompt_overrides"),
        "{error}"
    );
    let after = std::fs::read_to_string(layout::config_path(&book.root)).unwrap();
    assert_eq!(after, before);
    assert!(book.config.llm.prompt_overrides.is_empty());
}

#[test]
fn reload_adopts_external_edits_and_ignores_the_books_own_writes() {
    let directory = tempfile::tempdir().unwrap();
    let mut book = new_book(&directory);
    let revision = book.config_revision().to_string();
    book.update_config_if_unchanged(&revision, |config| config.search.result_limit = 33)
        .unwrap();
    assert_eq!(
        book.reload_config_if_changed_on_disk().unwrap(),
        ConfigReloadOutcome::Unchanged
    );

    let own_revision = book.config_revision().to_string();
    edit_config_externally(&book, "result_limit: 33", "result_limit: 44");
    assert_eq!(
        book.reload_config_if_changed_on_disk().unwrap(),
        ConfigReloadOutcome::Reloaded
    );
    assert_eq!(book.config.search.result_limit, 44);
    assert_ne!(book.config_revision(), own_revision);
    assert_eq!(
        book.reload_config_if_changed_on_disk().unwrap(),
        ConfigReloadOutcome::Unchanged
    );
}

#[test]
fn a_deleted_config_counts_as_a_change_to_the_absent_revision() {
    let directory = tempfile::tempdir().unwrap();
    let mut book = new_book(&directory);
    let form_revision = book.config_revision().to_string();
    std::fs::remove_file(layout::config_path(&book.root)).unwrap();
    let error = book
        .update_config_if_unchanged(&form_revision, |config| config.search.result_limit = 9)
        .unwrap_err();
    assert!(matches!(
        error,
        ConfigUpdateError::Stale { ref current_revision, .. }
            if current_revision == ABSENT_CONFIG_REVISION
    ));
    assert!(!layout::config_path(&book.root).exists());
}

#[test]
fn an_unparseable_reload_keeps_the_live_config_and_reports_until_the_file_parses_again() {
    let directory = tempfile::tempdir().unwrap();
    let mut book = new_book(&directory);
    let path = layout::config_path(&book.root);
    let good_bytes = std::fs::read(&path).unwrap();
    let live_revision = book.config_revision().to_string();
    let live_result_limit = book.config.search.result_limit;
    std::fs::write(&path, b"search: [unclosed\n").unwrap();

    let outcome = book.reload_config_if_changed_on_disk().unwrap();
    assert!(
        matches!(outcome, ConfigReloadOutcome::Unparseable(_)),
        "{outcome:?}"
    );
    assert!(book.config_file_unparseable_reason().is_some());
    assert_eq!(book.config_revision(), live_revision);
    assert_eq!(book.config.search.result_limit, live_result_limit);

    // Restored to exactly the bytes last loaded: the config is the same, but the error clears.
    std::fs::write(&path, &good_bytes).unwrap();
    assert_eq!(
        book.reload_config_if_changed_on_disk().unwrap(),
        ConfigReloadOutcome::Reloaded
    );
    assert_eq!(book.config_file_unparseable_reason(), None);
    assert_eq!(
        book.reload_config_if_changed_on_disk().unwrap(),
        ConfigReloadOutcome::Unchanged
    );
}
