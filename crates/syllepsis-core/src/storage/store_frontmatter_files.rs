//! Parse and serialize the frontmatter files the store keeps beside notes: categories and worlds.

use crate::error::{CoreError, CoreResult};
use crate::markdown::frontmatter::{self, split_frontmatter};
use crate::model::{Category, World};

/// Categories are frontmatter files; any markdown body a user wrote below it is kept verbatim.
pub(super) fn serialize_category(category: &Category) -> CoreResult<String> {
    frontmatter::serialize_frontmatter_document(category, &category.body)
}

pub(super) fn parse_category(content: &str) -> CoreResult<Category> {
    let (frontmatter, body) = split_frontmatter(content)
        .ok_or_else(|| CoreError::parse("category file", "missing frontmatter"))?;
    let mut category: Category = serde_yaml::from_str(&frontmatter)?;
    // Single migration boundary for categories (mirrors `frontmatter::parse_note`).
    category.normalize();
    category.body = body;
    Ok(category)
}

/// Worlds, like categories, are frontmatter files in `_worlds/`; any markdown body below the
/// frontmatter is kept verbatim.
pub(super) fn serialize_world(world: &World) -> CoreResult<String> {
    frontmatter::serialize_frontmatter_document(world, &world.body)
}

pub(super) fn parse_world(content: &str) -> CoreResult<World> {
    let (frontmatter, body) = split_frontmatter(content)
        .ok_or_else(|| CoreError::parse("world file", "missing frontmatter"))?;
    let mut world: World = serde_yaml::from_str(&frontmatter)?;
    world.body = body;
    Ok(world)
}
