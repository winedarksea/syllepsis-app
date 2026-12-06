//! The managed private-exclusion block of a book's `.gitignore`: a pure string transform, so the
//! "never lose the user's own rules" contract is unit-testable without a filesystem.

/// Start marker of the app-managed private-exclusion block in `.gitignore`. Everything between the
/// markers is owned by Syllepsis and rewritten on each refresh; anything outside is left untouched.
pub const GITIGNORE_BLOCK_START: &str = "# >>> syllepsis private (managed) >>>";
/// End marker of the managed block.
pub const GITIGNORE_BLOCK_END: &str = "# <<< syllepsis private (managed) <<<";

/// The existing `.gitignore` has a managed start marker but no end marker after it (hand-edited or
/// truncated). A rewrite would have to guess where the user's own rules resume, so callers refuse
/// instead of dropping everything below the marker.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UnterminatedManagedGitignoreBlock;

/// Replace (or insert) the managed private-exclusion block in an existing `.gitignore`, listing
/// `private_paths` (book-relative, `/`-separated). Each path is written root-anchored and
/// glob-escaped so it matches exactly that file. Idempotent: re-running with the same paths yields
/// the same file, and the user's own non-managed lines are preserved. An empty `private_paths`
/// removes the block entirely so nothing lingers once everything is un-private'd.
pub fn apply_managed_gitignore(
    existing: &str,
    private_paths: &[String],
) -> Result<String, UnterminatedManagedGitignoreBlock> {
    let mut kept = strip_managed_block(existing)?;

    if private_paths.is_empty() {
        return Ok(ensure_trailing_newline(&kept));
    }

    if !kept.is_empty() && !kept.ends_with('\n') {
        kept.push('\n');
    }
    if !kept.is_empty() {
        kept.push('\n');
    }
    kept.push_str(GITIGNORE_BLOCK_START);
    kept.push('\n');
    for path in private_paths {
        kept.push_str(&anchored_literal_gitignore_pattern(path));
        kept.push('\n');
    }
    kept.push_str(GITIGNORE_BLOCK_END);
    kept.push('\n');
    Ok(kept)
}

/// A gitignore line matching exactly the book-relative file `path`. Anchored with a leading `/` so
/// `a.md` does not also ignore `sub/a.md`, and with glob/comment/negation characters escaped so a
/// category named `*` cannot ignore every category file. Callers never pass line breaks (the
/// book-side caller refuses such paths before building the block).
fn anchored_literal_gitignore_pattern(path: &str) -> String {
    let mut pattern = String::with_capacity(path.len() + 2);
    pattern.push('/');
    for ch in path.chars() {
        if matches!(ch, '\\' | '*' | '?' | '[' | '!' | '#') {
            pattern.push('\\');
        }
        pattern.push(ch);
    }
    // Git strips unescaped trailing spaces from a pattern.
    let trailing_spaces = pattern.len() - pattern.trim_end_matches(' ').len();
    pattern.truncate(pattern.len() - trailing_spaces);
    for _ in 0..trailing_spaces {
        pattern.push_str("\\ ");
    }
    pattern
}

/// Remove the managed block (and the blank lines that precede it) from a `.gitignore` body.
fn strip_managed_block(existing: &str) -> Result<String, UnterminatedManagedGitignoreBlock> {
    let Some(start) = existing.find(GITIGNORE_BLOCK_START) else {
        return Ok(existing.to_string());
    };
    let Some(end_relative) = existing[start..].find(GITIGNORE_BLOCK_END) else {
        return Err(UnterminatedManagedGitignoreBlock);
    };
    let head = existing[..start].trim_end_matches([' ', '\t', '\n', '\r']);
    let after = start + end_relative + GITIGNORE_BLOCK_END.len();
    let tail = existing[after..].trim_start_matches(['\n', '\r']);
    Ok(if tail.is_empty() {
        head.to_string()
    } else {
        format!("{head}\n{tail}")
    })
}

fn ensure_trailing_newline(text: &str) -> String {
    if text.is_empty() || text.ends_with('\n') {
        text.to_string()
    } else {
        format!("{text}\n")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn managed_block_is_inserted_and_idempotent() {
        let base = "_derived/\n_sync/\n_crdt/\n";
        let paths = vec![
            "note-secret-01.md".to_string(),
            "_categories/private.md".to_string(),
        ];
        let once = apply_managed_gitignore(base, &paths).unwrap();
        assert!(once.contains(GITIGNORE_BLOCK_START));
        assert!(once.contains("\n/note-secret-01.md\n"));
        assert!(once.starts_with("_derived/")); // user lines preserved up front
        assert_eq!(apply_managed_gitignore(&once, &paths).unwrap(), once);
    }

    #[test]
    fn managed_block_updates_and_clears() {
        let base = "_derived/\n";
        let with = apply_managed_gitignore(base, &["a.md".into()]).unwrap();
        let changed = apply_managed_gitignore(&with, &["b.md".into()]).unwrap();
        assert!(changed.contains("/b.md"));
        assert!(!changed.contains("a.md"));
        // Clearing removes the block but keeps the user's lines.
        let cleared = apply_managed_gitignore(&changed, &[]).unwrap();
        assert!(!cleared.contains(GITIGNORE_BLOCK_START));
        assert_eq!(cleared, "_derived/\n");
    }

    #[test]
    fn unterminated_managed_block_is_refused_rather_than_truncating_user_rules() {
        let existing = format!("_derived/\n{GITIGNORE_BLOCK_START}\nold.md\nmy-own-rule/\n*.log\n");
        assert_eq!(
            apply_managed_gitignore(&existing, &["new.md".into()]),
            Err(UnterminatedManagedGitignoreBlock)
        );
        assert_eq!(
            apply_managed_gitignore(&existing, &[]),
            Err(UnterminatedManagedGitignoreBlock)
        );
    }

    #[test]
    fn user_rules_after_a_terminated_block_survive_a_rewrite() {
        let existing = format!(
            "_derived/\n\n{GITIGNORE_BLOCK_START}\n/old.md\n{GITIGNORE_BLOCK_END}\nmine/\n"
        );
        let updated = apply_managed_gitignore(&existing, &["new.md".into()]).unwrap();
        assert!(updated.starts_with("_derived/\nmine/\n"));
        assert!(updated.contains("/new.md"));
        assert!(!updated.contains("/old.md"));
    }

    #[test]
    fn managed_paths_are_anchored_and_glob_escaped() {
        assert_eq!(anchored_literal_gitignore_pattern("a.md"), "/a.md");
        assert_eq!(
            anchored_literal_gitignore_pattern("_categories/*.md"),
            "/_categories/\\*.md"
        );
        assert_eq!(
            anchored_literal_gitignore_pattern("_categories/[x]!#?.md"),
            "/_categories/\\[x]\\!\\#\\?.md"
        );
        assert_eq!(anchored_literal_gitignore_pattern("a  "), "/a\\ \\ ");
    }
}
