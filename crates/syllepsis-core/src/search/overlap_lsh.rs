//! Candidate pairs for the whole-book overlap scan without comparing every passage pair.
//!
//! Random-hyperplane LSH over each passage's prefix (the prefilter dimensions): a signature bit
//! says which side of a hyperplane the vector falls on, so two vectors at angle θ agree on a bit
//! with probability 1 − θ/π. Bits are grouped into bands; passages whose band keys agree on any
//! band land in a shared bucket. Only notes sharing a bucket go on to the prefilter and the exact
//! comparison, so a scan costs about (passages × hyperplanes) plus the colliding pairs, instead
//! of passages² prefix dot products.
//!
//! Hyperplanes have ±1 components from a fixed-seed generator, so signatures are deterministic
//! (the same corpus always yields the same candidates) and cost only integer additions.

use std::collections::HashMap;

use crate::search::overlap_context::OverlapContext;
use crate::search::parallel::parallel_map;

/// Fixed seed: signatures must not change between runs, or the scan's candidates would.
const HYPERPLANE_SEED: u64 = 0x5eed_0f1a_7e5c_a9e1;

/// For every corpus note, the notes sharing an LSH bucket with any of its passages whose passage
/// pair also passes the prefilter. Symmetric; each list sorted, without the note itself.
pub fn lsh_partners_by_note(context: &OverlapContext) -> Vec<Vec<usize>> {
    let cfg = context.cfg;
    let dimensions = context.prefilter_dimensions();
    let bands = cfg.lsh_bands.max(1);
    let bits_per_band = cfg.lsh_bits_per_band.clamp(1, 48);
    let hyperplanes = hyperplane_signs(bands * bits_per_band * dimensions);
    let note_indices: Vec<usize> = (0..context.passages.len()).collect();

    let keys_by_note: Vec<Vec<u64>> = parallel_map(&note_indices, |note| {
        let mut keys: Vec<u64> = context.passages[note]
            .iter()
            .flat_map(|passage| {
                band_keys(
                    passage.prefix(dimensions),
                    &hyperplanes,
                    bands,
                    bits_per_band,
                    dimensions,
                )
            })
            .collect();
        keys.sort_unstable();
        keys.dedup();
        keys
    });

    let mut buckets: HashMap<u64, Vec<usize>> = HashMap::new();
    for (note, keys) in keys_by_note.iter().enumerate() {
        for key in keys {
            buckets.entry(*key).or_default().push(note);
        }
    }
    let mut colliding: Vec<Vec<usize>> = vec![Vec::new(); note_indices.len()];
    for members in buckets.values() {
        if members.len() < 2 || members.len() > cfg.lsh_max_bucket_size {
            continue;
        }
        for (position, left) in members.iter().enumerate() {
            for right in &members[position + 1..] {
                colliding[*left].push(*right);
                colliding[*right].push(*left);
            }
        }
    }
    parallel_map(&note_indices, |note| {
        let mut partners = colliding[note].clone();
        partners.sort_unstable();
        partners.dedup();
        partners.retain(|other| context.any_passage_passes_prefilter(note, *other));
        partners
    })
}

/// One key per band: the band index in the high bits, the band's signature bits below.
fn band_keys<'a>(
    prefix: &'a [i8],
    hyperplanes: &'a [i8],
    bands: usize,
    bits_per_band: usize,
    dimensions: usize,
) -> impl Iterator<Item = u64> + 'a {
    (0..bands).map(move |band| {
        let mut key = (band as u64) << 48;
        for bit in 0..bits_per_band {
            let plane_start = (band * bits_per_band + bit) * dimensions;
            let plane = &hyperplanes[plane_start..plane_start + dimensions];
            let side: i32 = prefix
                .iter()
                .zip(plane)
                .map(|(value, sign)| i32::from(*value) * i32::from(*sign))
                .sum();
            if side >= 0 {
                key |= 1 << bit;
            }
        }
        key
    })
}

/// `count` components of ±1 from a xorshift64 generator.
fn hyperplane_signs(count: usize) -> Vec<i8> {
    let mut state = HYPERPLANE_SEED;
    (0..count)
        .map(|_| {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            if state & 1 == 0 {
                1
            } else {
                -1
            }
        })
        .collect()
}
