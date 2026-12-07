//! Print the inputs and outputs of ONNX graphs as the project's own `ort` build sees them.
//!
//! Used when adopting a new export (the EmbeddingGemma 2 spike): Python's `onnx` package shows
//! what the file declares, but only this binary proves our pinned ONNX Runtime can load the graph
//! and which names and dims it reports. Sessions use CPU only, so a failure is attributable to the
//! graph rather than an accelerated provider.
//!
//! `--eg2-smoke <text.onnx> <vision.onnx>` additionally *runs* one 48×48 image through the
//! EmbeddingGemma 2 vision encoder and feeds its features to the text graph — the S1 gate that
//! the pinned runtime can execute (not just load) the contrib ops both graphs use.
//!
//! ```text
//! cargo run -p syllepsis-core --features onnx --example inspect_model_graph -- <graph.onnx>...
//! cargo run -p syllepsis-core --features onnx --example inspect_model_graph -- --eg2-smoke <text.onnx> <vision.onnx>
//! ```

#[cfg(feature = "onnx")]
fn main() -> Result<(), Box<dyn std::error::Error>> {
    use ort::session::Session;

    let graph_paths: Vec<String> = std::env::args().skip(1).collect();
    if graph_paths.first().map(String::as_str) == Some("--eg2-smoke") && graph_paths.len() == 3 {
        return eg2_smoke(&graph_paths[1], &graph_paths[2]);
    }
    if graph_paths.is_empty() {
        eprintln!("usage: inspect_model_graph <graph.onnx>...");
        std::process::exit(2);
    }
    for graph_path in graph_paths {
        let started = std::time::Instant::now();
        let session = Session::builder()?.commit_from_file(&graph_path)?;
        println!("== {graph_path} (loaded in {:?}) ==", started.elapsed());
        for input in session.inputs() {
            println!("  input  {:<32} {:?}", input.name(), input.dtype());
        }
        for output in session.outputs() {
            println!("  output {:<32} {:?}", output.name(), output.dtype());
        }
    }
    Ok(())
}

/// One 3×3-patch image (one soft token) through the vision encoder, then `<bos><boi><image><eoi>`
/// through the text graph with the encoder's features. Token ids are EmbeddingGemma 2's
/// `config.json` values; the image is a flat gray square.
#[cfg(feature = "onnx")]
fn eg2_smoke(text_graph: &str, vision_graph: &str) -> Result<(), Box<dyn std::error::Error>> {
    use ort::session::Session;
    use ort::value::Tensor;

    const PATCHES: usize = 9;
    const PATCH_VALUES: usize = 16 * 16 * 3;
    let mut vision = Session::builder()?.commit_from_file(vision_graph)?;
    let pixel_values = Tensor::from_array((
        vec![1_i64, PATCHES as i64, PATCH_VALUES as i64],
        vec![0.5_f32; PATCHES * PATCH_VALUES],
    ))?;
    let positions: Vec<i64> = (0..3)
        .flat_map(|y| (0..3).flat_map(move |x| [x, y]))
        .collect();
    let position_ids = Tensor::from_array((vec![1_i64, PATCHES as i64, 2], positions))?;
    let vision_out = vision.run(ort::inputs![
        "pixel_values" => pixel_values,
        "pixel_position_ids" => position_ids,
    ])?;
    let (feature_shape, features) = vision_out["image_features"].try_extract_tensor::<f32>()?;
    println!("vision image_features shape {feature_shape:?}");
    let feature_rows = feature_shape[0] as usize;
    let features = features.to_vec();
    drop(vision_out);

    let mut text = Session::builder()?.commit_from_file(text_graph)?;
    let mut ids = vec![2_i64, 255_999];
    ids.extend(std::iter::repeat_n(258_880_i64, feature_rows));
    ids.push(258_882);
    let seq = ids.len() as i64;
    // `ort` rejects zero-length dims from `(shape, Vec)`; the ndarray path accepts them.
    let empty = || Tensor::from_array(ndarray::Array2::<f32>::zeros((0, 512)));
    let text_out = text.run(ort::inputs![
        "input_ids" => Tensor::from_array((vec![1_i64, seq], ids))?,
        "attention_mask" => Tensor::from_array((vec![1_i64, seq], vec![1_i64; seq as usize]))?,
        "image_features" => Tensor::from_array((vec![feature_rows as i64, 512], features))?,
        "video_features" => empty()?,
        "audio_features" => empty()?,
    ])?;
    let (shape, vector) = text_out["sentence_embedding"].try_extract_tensor::<f32>()?;
    let norm = vector.iter().map(|v| v * v).sum::<f32>().sqrt();
    println!("text sentence_embedding shape {shape:?} l2 norm {norm:.6}");
    Ok(())
}

#[cfg(not(feature = "onnx"))]
fn main() {
    eprintln!("inspect_model_graph needs `--features onnx`");
    std::process::exit(2);
}
