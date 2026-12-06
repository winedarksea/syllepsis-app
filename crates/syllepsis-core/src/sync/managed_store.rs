//! The object-store interface managed cloud sync talks to, plus an in-memory store for tests.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::error::{CoreError, CoreResult};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ManagedObjectEntry {
    pub path: String,
    pub size: u64,
}

/// How deep `ManagedObjectStore::list` walks below the prefix. Explicit because cloud backends
/// (OpenDAL) list only immediate children by default; a caller that must see every nested object
/// (e.g. deleting a notebook's whole prefix) has to ask for `Recursive`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ManagedObjectListDepth {
    /// Files directly under the prefix; nested directories are not descended into.
    ImmediateChildren,
    /// Every file at any depth under the prefix.
    Recursive,
}

pub trait ManagedObjectStore {
    /// Files (never directories) under `prefix`, walked to `depth`.
    fn list(
        &self,
        prefix: &str,
        depth: ManagedObjectListDepth,
    ) -> CoreResult<Vec<ManagedObjectEntry>>;
    fn get(&self, path: &str) -> CoreResult<Vec<u8>>;
    fn put(&mut self, path: &str, bytes: &[u8]) -> CoreResult<()>;
    fn delete(&mut self, path: &str) -> CoreResult<()>;
}

#[derive(Debug, Default, Clone)]
pub struct MemoryManagedObjectStore {
    objects: BTreeMap<String, Vec<u8>>,
}

impl MemoryManagedObjectStore {
    pub fn objects(&self) -> &BTreeMap<String, Vec<u8>> {
        &self.objects
    }
}

impl ManagedObjectStore for MemoryManagedObjectStore {
    /// Mirrors OpenDAL semantics: `ImmediateChildren` hides anything below a further `/`.
    fn list(
        &self,
        prefix: &str,
        depth: ManagedObjectListDepth,
    ) -> CoreResult<Vec<ManagedObjectEntry>> {
        Ok(self
            .objects
            .iter()
            .filter(|(path, _)| match path.strip_prefix(prefix) {
                None => false,
                Some(remainder) => {
                    depth == ManagedObjectListDepth::Recursive || !remainder.contains('/')
                }
            })
            .map(|(path, bytes)| ManagedObjectEntry {
                path: path.clone(),
                size: bytes.len() as u64,
            })
            .collect())
    }

    fn get(&self, path: &str) -> CoreResult<Vec<u8>> {
        self.objects
            .get(path)
            .cloned()
            .ok_or_else(|| CoreError::Sync(format!("cloud object not found: {path}")))
    }

    fn put(&mut self, path: &str, bytes: &[u8]) -> CoreResult<()> {
        self.objects.insert(path.to_string(), bytes.to_vec());
        Ok(())
    }

    fn delete(&mut self, path: &str) -> CoreResult<()> {
        self.objects.remove(path);
        Ok(())
    }
}
