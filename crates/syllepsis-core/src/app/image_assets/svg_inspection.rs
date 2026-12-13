//! SVG validation for Drawing objects: rejects active or external content and reads dimensions.

use super::{validate_dimensions, InspectedImage};
use crate::error::{CoreError, CoreResult};
use crate::model::ObjectType;

pub(super) fn inspect_svg(bytes: &[u8]) -> CoreResult<InspectedImage> {
    let text = std::str::from_utf8(bytes)
        .map_err(|_| CoreError::parse("SVG", "SVG must be valid UTF-8"))?;
    let normalized = normalize_svg_text(text)?;
    let document = roxmltree::Document::parse(normalized)
        .map_err(|error| CoreError::parse("SVG", error.to_string()))?;
    let root = document.root_element();
    if root.tag_name().name() != "svg" {
        return Err(CoreError::parse("SVG", "document root must be <svg>"));
    }

    for node in document.descendants().filter(|node| node.is_element()) {
        let tag = node.tag_name().name().to_ascii_lowercase();
        if matches!(
            tag.as_str(),
            "script" | "foreignobject" | "iframe" | "object" | "embed"
        ) {
            return Err(CoreError::parse(
                "SVG",
                format!("active SVG element <{tag}> is not allowed"),
            ));
        }
        for attribute in node.attributes() {
            let name = attribute.name().to_ascii_lowercase();
            let value = attribute.value().trim().to_ascii_lowercase();
            if name.starts_with("on")
                || value.starts_with("javascript:")
                || ((name == "href" || name.ends_with(":href"))
                    && !value.is_empty()
                    && !value.starts_with('#')
                    && !value.starts_with("data:image/")
                    && !is_allowed_syllepsis_href(attribute.value().trim()))
                || value.contains("url(http:")
                || value.contains("url(https:")
            {
                return Err(CoreError::parse(
                    "SVG",
                    format!("external or active SVG attribute '{name}' is not allowed"),
                ));
            }
        }
    }

    let dimensions = svg_dimensions(&root)?;
    validate_dimensions(dimensions)?;
    Ok(InspectedImage {
        object_type: ObjectType::Drawing,
        extension: "svg",
        media_type: "image/svg+xml",
        dimensions,
        normalized_bytes: (normalized.as_ptr() != text.as_ptr())
            .then(|| normalized.as_bytes().to_vec()),
    })
}

/// Returns true for `syllepsis://note/<ulid-or-id>` hrefs produced by the in-app drawing editor.
/// The id must be non-empty and contain only URL-safe identifier characters so no path-traversal
/// or injection is possible through this allowance.
pub(super) fn is_allowed_syllepsis_href(href: &str) -> bool {
    // A `#heading` part is not allowed here: the drawing editor never writes one.
    let Some(parsed) = crate::note_links::parse_note_link_url(href) else {
        return false;
    };
    parsed.heading_slug.is_none()
        && parsed
            .note_ref
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || ch == '-' || ch == '_')
}

fn normalize_svg_text(text: &str) -> CoreResult<&str> {
    let svg_start = text
        .find("<svg")
        .ok_or_else(|| CoreError::parse("SVG", "document root must be <svg>"))?;
    Ok(&text[svg_start..])
}

fn svg_dimensions(root: &roxmltree::Node<'_, '_>) -> CoreResult<(u32, u32)> {
    let width = root.attribute("width").and_then(parse_svg_length);
    let height = root.attribute("height").and_then(parse_svg_length);
    if let (Some(width), Some(height)) = (width, height) {
        return Ok((width, height));
    }
    let values = root
        .attribute("viewBox")
        .or_else(|| root.attribute("viewbox"))
        .map(|view_box| {
            view_box
                .split(|character: char| character.is_ascii_whitespace() || character == ',')
                .filter(|value| !value.is_empty())
                .filter_map(|value| value.parse::<f64>().ok())
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    if values.len() == 4 && values[2] > 0.0 && values[3] > 0.0 {
        return Ok((values[2].round() as u32, values[3].round() as u32));
    }
    Err(CoreError::parse(
        "SVG",
        "SVG requires positive width/height or a valid viewBox",
    ))
}

fn parse_svg_length(value: &str) -> Option<u32> {
    if value.trim().ends_with('%') {
        return None;
    }
    let numeric = value
        .trim()
        .trim_end_matches(|character: char| character.is_ascii_alphabetic());
    let parsed = numeric.parse::<f64>().ok()?;
    (parsed.is_finite() && parsed > 0.0).then(|| parsed.round() as u32)
}
