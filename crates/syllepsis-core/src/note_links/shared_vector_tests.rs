//! The Rust side of the note-link vectors shared with `frontend/src/lib/noteLinks.test.ts`, so the
//! TypeScript mirror cannot drift from these rules unnoticed.

use serde::Deserialize;

use super::*;

const SHARED_VECTORS_JSON: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../frontend/src/lib/noteLinkTestVectors.json"
));

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct SharedVectors {
    heading_slug: Vec<HeadingSlugVector>,
    unique_heading_slugs: Vec<UniqueHeadingSlugsVector>,
    build_note_link_url: Vec<BuildUrlVector>,
    parse_note_link_url: Vec<ParseUrlVector>,
    note_link_markdown: Vec<LinkMarkdownVector>,
    ulid_tail: Vec<UlidTailVector>,
}

#[derive(Deserialize)]
struct HeadingSlugVector {
    text: String,
    slug: String,
}

#[derive(Deserialize)]
struct UniqueHeadingSlugsVector {
    headings: Vec<String>,
    slugs: Vec<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct BuildUrlVector {
    note_id: String,
    heading_slug: Option<String>,
    url: String,
}

#[derive(Deserialize)]
struct ParseUrlVector {
    url: String,
    parsed: Option<ParsedUrlVector>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ParsedUrlVector {
    note_ref: String,
    heading_slug: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct LinkMarkdownVector {
    link_text: String,
    note_id: String,
    heading_slug: Option<String>,
    markdown: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct UlidTailVector {
    note_ref: String,
    ulid: String,
}

fn shared_vectors() -> SharedVectors {
    serde_json::from_str(SHARED_VECTORS_JSON).expect("noteLinkTestVectors.json parses")
}

#[test]
fn note_link_rules_match_the_vectors_shared_with_the_frontend() {
    let vectors = shared_vectors();
    for vector in &vectors.heading_slug {
        assert_eq!(heading_slug(&vector.text), vector.slug, "{:?}", vector.text);
    }
    for vector in &vectors.unique_heading_slugs {
        let mut allocator = HeadingSlugAllocator::new();
        let slugs: Vec<String> = vector
            .headings
            .iter()
            .map(|heading| allocator.assign(heading))
            .collect();
        assert_eq!(slugs, vector.slugs);
    }
    for vector in &vectors.build_note_link_url {
        assert_eq!(
            build_note_link_url(&vector.note_id, vector.heading_slug.as_deref()),
            vector.url
        );
    }
    for vector in &vectors.parse_note_link_url {
        let parsed = parse_note_link_url(&vector.url).map(|parsed| {
            (
                parsed.note_ref.to_string(),
                parsed.heading_slug.map(str::to_string),
            )
        });
        let expected = vector
            .parsed
            .as_ref()
            .map(|expected| (expected.note_ref.clone(), expected.heading_slug.clone()));
        assert_eq!(parsed, expected, "{}", vector.url);
    }
    for vector in &vectors.note_link_markdown {
        assert_eq!(
            note_link_markdown(
                &vector.link_text,
                &vector.note_id,
                vector.heading_slug.as_deref()
            ),
            vector.markdown
        );
    }
    for vector in &vectors.ulid_tail {
        assert_eq!(ulid_tail(&vector.note_ref), vector.ulid);
    }
}
