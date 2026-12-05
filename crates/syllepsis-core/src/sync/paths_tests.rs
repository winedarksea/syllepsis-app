use super::*;

#[test]
fn is_containable_segment_accepts_only_single_normal_components() {
    assert!(is_containable_segment("note.md"));
    assert!(is_containable_segment("Characters"));
    assert!(!is_containable_segment(""));
    assert!(!is_containable_segment("."));
    assert!(!is_containable_segment(".."));
    assert!(!is_containable_segment("/etc"));
    assert!(!is_containable_segment("a/b"));
}

#[test]
fn is_containable_segment_treats_backslash_per_platform() {
    // On Windows `\` is a separator, so `a\b` is two components; on Unix it is one filename.
    assert_eq!(is_containable_segment("a\\b"), !cfg!(windows));
    assert_eq!(is_containable_segment("..\\escape"), !cfg!(windows));
}

#[test]
fn contained_join_joins_normal_relative_paths_under_root() {
    let root = Path::new("/books/mine");
    assert_eq!(
        contained_join(root, "Characters/alice.md"),
        Some(root.join("Characters").join("alice.md"))
    );
    assert_eq!(contained_join(root, "a.md"), Some(root.join("a.md")));
}

#[test]
fn contained_join_rejects_any_uncontainable_segment() {
    let root = Path::new("/books/mine");
    for hostile in [
        "",
        ".",
        "..",
        "../escape.md",
        "Characters/../../escape.md",
        "./a.md",
        "/etc/passwd",
        "a//b.md",
        "a/",
    ] {
        assert_eq!(contained_join(root, hostile), None, "{hostile:?}");
    }
}

#[test]
fn contained_join_handles_backslash_per_platform() {
    let root = Path::new("/books/mine");
    let joined = contained_join(root, "dir/..\\escape.md");
    if cfg!(windows) {
        assert_eq!(joined, None);
    } else {
        assert_eq!(joined, Some(root.join("dir").join("..\\escape.md")));
    }
}
