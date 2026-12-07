//! Category side of pack import: renaming through the category map, and creating the categories
//! imported notes use without ever replacing an existing (possibly unreadable) category file.

use std::collections::{BTreeMap, BTreeSet};

use crate::error::{CoreError, CoreResult};
use crate::model::Category;
use crate::pack::Pack;
use crate::storage::{Book, NoteStore};

/// Rename each category through the map (`incoming → local`); unmapped names pass through.
pub(super) fn map_categories(categories: &[String], map: &BTreeMap<String, String>) -> Vec<String> {
    categories
        .iter()
        .map(|c| map.get(c).cloned().unwrap_or_else(|| c.clone()))
        .collect()
}

/// Whether `name` has a readable local category file. Only a missing file counts as absent: an
/// unreadable one may hold `hidden` / `exclude_*` flags we can't see, and replacing it with the
/// pack's definition could make a private category publishable, so it is an error.
fn local_category_exists(book: &Book, name: &str) -> CoreResult<bool> {
    match book.store.read_category(name) {
        Ok(_) => Ok(true),
        Err(CoreError::NotFound(_)) => Ok(false),
        // An invalid name (from `layout::category_filename`) is not an existing file: pass it on.
        Err(error @ CoreError::InvalidId(_)) => Err(error),
        Err(error) => Err(CoreError::InvalidBook(format!(
            "category \"{name}\" exists but could not be read, so it was not overwritten: {error}"
        ))),
    }
}

/// Called before any note is written, so an unreadable category stops the import up front rather
/// than half-done at [`ensure_categories`].
pub(super) fn refuse_unreadable_local_categories<'a>(
    book: &Book,
    names: impl IntoIterator<Item = &'a String>,
) -> CoreResult<()> {
    let unique_names: BTreeSet<&String> = names.into_iter().collect();
    for name in unique_names {
        local_category_exists(book, name)?;
    }
    Ok(())
}

/// Create any referenced category that does not exist locally, preferring the pack's definition
/// (icon/heading) and falling back to a bare category. Returns the names created.
pub(super) fn ensure_categories(
    book: &Book,
    needed: &BTreeSet<String>,
    pack: &Pack,
    map: &BTreeMap<String, String>,
) -> CoreResult<Vec<String>> {
    let mut created = Vec::new();
    for name in needed {
        if local_category_exists(book, name)? {
            continue;
        }
        // Find the pack's definition for this category (under its original, pre-mapping name).
        let definition = pack
            .categories
            .iter()
            .find(|c| map.get(&c.name).map(|m| m == name).unwrap_or(false) || &c.name == name);
        let mut category = definition.cloned().unwrap_or_else(|| Category::new(name));
        category.name = name.clone();
        book.store.write_category(&category)?;
        created.push(name.clone());
    }
    Ok(created)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn local_category_exists_passes_a_name_validation_error_through_unchanged() {
        let dir = tempfile::tempdir().unwrap();
        let book = Book::create(dir.path(), "Test").unwrap();

        let error = local_category_exists(&book, "../escape").unwrap_err();

        assert!(matches!(error, CoreError::InvalidId(_)), "{error:?}");
    }

    #[test]
    fn ensure_categories_leaves_an_existing_category_and_its_body_untouched() {
        use crate::pack::{ExportKind, PackManifest};
        let dir = tempfile::tempdir().unwrap();
        let book = Book::create(dir.path(), "Test").unwrap();
        let mut local = Category::new("garden");
        local.body = "Local intro the user wrote.".into();
        book.store.write_category(&local).unwrap();
        // The pack defines the same category differently; it must not replace the local file.
        let mut incoming = Category::new("garden");
        incoming.long_name = "Pack Garden".into();
        let pack = Pack::new(
            PackManifest {
                id: "pack".into(),
                name: "Pack".into(),
                version: "1.0.0".into(),
                description: String::new(),
                export_kind: ExportKind::Pack,
            },
            Vec::new(),
            vec![incoming],
        );

        let needed = BTreeSet::from(["garden".to_string()]);
        let created = ensure_categories(&book, &needed, &pack, &BTreeMap::new()).unwrap();

        assert!(created.is_empty());
        assert_eq!(book.store.read_category("garden").unwrap(), local);
    }
}
