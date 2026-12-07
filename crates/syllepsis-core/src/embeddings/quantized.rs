//! Symmetric int8 quantization for passage vectors.
//!
//! A book can hold tens of thousands of passages, each carried in every sidecar and in the
//! in-memory search corpus. One byte per dimension plus one `f32` scale is a quarter of the
//! `f32` size, and for unit vectors the round-trip error (at most `scale / 2` per component,
//! `scale = max|x| / 127`) moves a cosine by well under 0.01, far below any overlap threshold.

use crate::embeddings::vector::Embedding;

/// The largest magnitude an `i8` component holds symmetrically (`-127..=127`; -128 is unused so
/// negation never overflows).
const INT8_SYMMETRIC_LIMIT: f32 = 127.0;

#[derive(Debug, Clone, PartialEq)]
pub struct QuantizedEmbedding {
    /// Component `i` is `values[i] as f32 * scale`.
    pub scale: f32,
    pub values: Box<[i8]>,
}

impl QuantizedEmbedding {
    pub fn quantize(vector: &Embedding) -> QuantizedEmbedding {
        let largest = vector
            .0
            .iter()
            .fold(0.0_f32, |acc, value| acc.max(value.abs()));
        if !largest.is_finite() || largest <= f32::EPSILON {
            return QuantizedEmbedding {
                scale: 0.0,
                values: vec![0; vector.len()].into_boxed_slice(),
            };
        }
        let scale = largest / INT8_SYMMETRIC_LIMIT;
        let values = vector
            .0
            .iter()
            .map(|value| {
                (value / scale)
                    .round()
                    .clamp(-INT8_SYMMETRIC_LIMIT, INT8_SYMMETRIC_LIMIT) as i8
            })
            .collect();
        QuantizedEmbedding { scale, values }
    }

    pub fn len(&self) -> usize {
        self.values.len()
    }

    pub fn is_empty(&self) -> bool {
        self.values.is_empty()
    }

    pub fn view(&self) -> QuantizedView<'_> {
        QuantizedView {
            scale: self.scale,
            values: &self.values,
        }
    }

    pub fn dequantize(&self) -> Embedding {
        self.view().dequantize()
    }

    /// See [`QuantizedView::dot`].
    pub fn dot(&self, other: &QuantizedEmbedding) -> f32 {
        self.view().dot(&other.view())
    }

    /// See [`QuantizedView::dot_embedding`].
    pub fn dot_embedding(&self, other: &Embedding) -> f32 {
        self.view().dot_embedding(other)
    }
}

/// A borrowed quantized vector, e.g. one row of a note's passage arena.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct QuantizedView<'a> {
    pub scale: f32,
    pub values: &'a [i8],
}

impl QuantizedView<'_> {
    pub fn len(&self) -> usize {
        self.values.len()
    }

    pub fn is_empty(&self) -> bool {
        self.values.is_empty()
    }

    pub fn to_owned_embedding(&self) -> QuantizedEmbedding {
        QuantizedEmbedding {
            scale: self.scale,
            values: self.values.into(),
        }
    }

    pub fn dequantize(&self) -> Embedding {
        Embedding::new(
            self.values
                .iter()
                .map(|value| f32::from(*value) * self.scale)
                .collect(),
        )
    }

    /// Dot product with another quantized vector, accumulated in integers. For quantized unit
    /// vectors this approximates their cosine.
    pub fn dot(&self, other: &QuantizedView) -> f32 {
        let integer_dot: i32 = self
            .values
            .iter()
            .zip(other.values.iter())
            .map(|(left, right)| i32::from(*left) * i32::from(*right))
            .sum();
        integer_dot as f32 * self.scale * other.scale
    }

    /// Dot product with a full-precision vector (a query or a centroid).
    pub fn dot_embedding(&self, other: &Embedding) -> f32 {
        self.values
            .iter()
            .zip(other.0.iter())
            .map(|(value, other)| f32::from(*value) * other)
            .sum::<f32>()
            * self.scale
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn unit(values: Vec<f32>) -> Embedding {
        let mut vector = Embedding::new(values);
        vector.normalize();
        vector
    }

    #[test]
    fn round_trip_keeps_cosine_close() {
        let left = unit((0..256).map(|i| ((i * 37) % 17) as f32 - 8.0).collect());
        let right = unit((0..256).map(|i| ((i * 11) % 13) as f32 - 6.0).collect());
        let exact = left.dot(&right);
        let quantized_left = QuantizedEmbedding::quantize(&left);
        let quantized_right = QuantizedEmbedding::quantize(&right);
        assert!((quantized_left.dot(&quantized_right) - exact).abs() < 0.01);
        assert!((quantized_left.dot_embedding(&right) - exact).abs() < 0.01);
        assert!((quantized_left.dequantize().dot(&left) - 1.0).abs() < 0.01);
    }

    #[test]
    fn zero_vector_quantizes_to_zero_scale() {
        let quantized = QuantizedEmbedding::quantize(&Embedding::zeros(4));
        assert_eq!(quantized.scale, 0.0);
        assert_eq!(quantized.dequantize(), Embedding::zeros(4));
    }
}
