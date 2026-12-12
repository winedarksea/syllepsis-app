//! Recent search-query embeddings, so a filter change, a silent revalidation or a return from the
//! editor does not embed the same query again (up to 2 s on a low-end phone). Entries are user
//! plaintext, so the lane clears them with the model and on lock, close and memory trim.

use std::collections::VecDeque;

use syllepsis_core::embeddings::Embedding;

pub(super) struct QueryEmbeddingCache {
    capacity: usize,
    /// The embedder these entries came from (book root + embedding config): a different one maps
    /// queries into another vector space, so its arrival empties the cache.
    embedder_cache_key: String,
    /// Most recently used first.
    entries: VecDeque<CachedQueryEmbedding>,
}

struct CachedQueryEmbedding {
    query: String,
    embedding: Embedding,
}

impl QueryEmbeddingCache {
    pub(super) fn new(capacity: usize) -> Self {
        QueryEmbeddingCache {
            capacity,
            embedder_cache_key: String::new(),
            entries: VecDeque::with_capacity(capacity),
        }
    }

    pub(super) fn get(&mut self, embedder_cache_key: &str, query: &str) -> Option<Embedding> {
        if self.embedder_cache_key != embedder_cache_key {
            return None;
        }
        let position = self.entries.iter().position(|entry| entry.query == query)?;
        let entry = self.entries.remove(position)?;
        let embedding = entry.embedding.clone();
        self.entries.push_front(entry);
        Some(embedding)
    }

    pub(super) fn insert(&mut self, embedder_cache_key: &str, query: String, embedding: Embedding) {
        if self.capacity == 0 {
            return;
        }
        if self.embedder_cache_key != embedder_cache_key {
            self.clear();
            self.embedder_cache_key = embedder_cache_key.to_string();
        }
        self.entries.retain(|entry| entry.query != query);
        self.entries
            .push_front(CachedQueryEmbedding { query, embedding });
        self.entries.truncate(self.capacity);
    }

    pub(super) fn clear(&mut self) {
        self.entries.clear();
        self.embedder_cache_key.clear();
    }

    #[cfg(test)]
    pub(super) fn len(&self) -> usize {
        self.entries.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn embedding(value: f32) -> Embedding {
        Embedding::new(vec![value, 0.0])
    }

    #[test]
    fn returns_a_cached_query_for_the_same_embedder_only() {
        let mut cache = QueryEmbeddingCache::new(4);
        cache.insert("model-a", "compost".into(), embedding(1.0));
        assert_eq!(cache.get("model-a", "compost"), Some(embedding(1.0)));
        assert_eq!(cache.get("model-b", "compost"), None);
        assert_eq!(cache.get("model-a", "garden"), None);
    }

    #[test]
    fn evicts_the_least_recently_used_query() {
        let mut cache = QueryEmbeddingCache::new(2);
        cache.insert("model", "first".into(), embedding(1.0));
        cache.insert("model", "second".into(), embedding(2.0));
        assert!(cache.get("model", "first").is_some());
        cache.insert("model", "third".into(), embedding(3.0));
        assert!(cache.get("model", "second").is_none());
        assert!(cache.get("model", "first").is_some());
        assert!(cache.get("model", "third").is_some());
    }

    #[test]
    fn a_new_embedder_drops_every_older_entry() {
        let mut cache = QueryEmbeddingCache::new(4);
        cache.insert("model-a", "compost".into(), embedding(1.0));
        cache.insert("model-b", "garden".into(), embedding(2.0));
        assert_eq!(cache.len(), 1);
        assert_eq!(cache.get("model-a", "compost"), None);
    }

    #[test]
    fn clear_forgets_queries_and_zero_capacity_stores_nothing() {
        let mut cache = QueryEmbeddingCache::new(4);
        cache.insert("model", "compost".into(), embedding(1.0));
        cache.clear();
        assert_eq!(cache.len(), 0);
        let mut disabled = QueryEmbeddingCache::new(0);
        disabled.insert("model", "compost".into(), embedding(1.0));
        assert_eq!(disabled.get("model", "compost"), None);
    }
}
