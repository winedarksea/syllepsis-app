//! [`PassageVectors`]: one note's fresh passage vectors packed for the in-memory corpus.
//!
//! A book corpus can hold hundreds of thousands of passages. Storing each as its own heap
//! vector costs an allocation plus header per passage; here a note's passages share one flat
//! `i8` arena (row `i` is `values[i * dimensions..][..dimensions]`) with parallel ranges and
//! scales, so a passage costs `dimensions + 12` bytes. The corpus holds it behind an `Arc`, so
//! the per-note cache refresh, which clones every note's vectors, never copies the arena.

use crate::embeddings::quantized::QuantizedView;

#[derive(Debug, Clone, PartialEq)]
pub struct PassageVectors {
    dimensions: usize,
    /// `(byte_start, byte_end)` in the note body, per passage.
    ranges: Vec<(u32, u32)>,
    scales: Vec<f32>,
    values: Vec<i8>,
}

/// One passage of a [`PassageVectors`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PassageRef<'a> {
    pub byte_start: u32,
    pub byte_end: u32,
    pub vector: QuantizedView<'a>,
}

impl PassageVectors {
    pub fn with_capacity(dimensions: usize, passage_count: usize) -> PassageVectors {
        PassageVectors {
            dimensions,
            ranges: Vec::with_capacity(passage_count),
            scales: Vec::with_capacity(passage_count),
            values: Vec::with_capacity(passage_count * dimensions),
        }
    }

    /// Append a passage. Its vector must be `dimensions` wide (the sidecar decoder and the
    /// passage builder both guarantee it).
    pub fn push(&mut self, byte_start: u32, byte_end: u32, vector: QuantizedView) {
        assert_eq!(
            vector.len(),
            self.dimensions,
            "passage vector width must match the arena"
        );
        self.ranges.push((byte_start, byte_end));
        self.scales.push(vector.scale);
        self.values.extend_from_slice(vector.values);
    }

    pub fn len(&self) -> usize {
        self.ranges.len()
    }

    pub fn is_empty(&self) -> bool {
        self.ranges.is_empty()
    }

    pub fn dimensions(&self) -> usize {
        self.dimensions
    }

    pub fn get(&self, index: usize) -> Option<PassageRef<'_>> {
        let (byte_start, byte_end) = *self.ranges.get(index)?;
        let row = index * self.dimensions;
        Some(PassageRef {
            byte_start,
            byte_end,
            vector: QuantizedView {
                scale: self.scales[index],
                values: &self.values[row..row + self.dimensions],
            },
        })
    }

    pub fn iter(&self) -> impl ExactSizeIterator<Item = PassageRef<'_>> + '_ {
        (0..self.len()).map(|index| self.get(index).expect("index within len"))
    }

    /// Test hook: move a passage's range, e.g. to model a body edited after load.
    #[cfg(test)]
    pub fn set_range(&mut self, index: usize, byte_start: u32, byte_end: u32) {
        self.ranges[index] = (byte_start, byte_end);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::embeddings::quantized::QuantizedEmbedding;
    use crate::embeddings::Embedding;

    #[test]
    fn rows_read_back_from_the_shared_arena() {
        let first = QuantizedEmbedding::quantize(&Embedding::new(vec![1.0, 0.0, 0.0]));
        let second = QuantizedEmbedding::quantize(&Embedding::new(vec![0.0, -0.5, 0.5]));
        let mut passages = PassageVectors::with_capacity(3, 2);
        passages.push(0, 10, first.view());
        passages.push(12, 30, second.view());
        assert_eq!(passages.len(), 2);
        let read: Vec<PassageRef> = passages.iter().collect();
        assert_eq!((read[1].byte_start, read[1].byte_end), (12, 30));
        assert_eq!(read[0].vector, first.view());
        assert_eq!(read[1].vector, second.view());
        assert!(passages.get(2).is_none());
    }
}
