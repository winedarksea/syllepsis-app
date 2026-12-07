"""Golden fixtures and measurements for the EmbeddingGemma 2 migration (WU0 spike).

Produces `crates/syllepsis-core/tests/fixtures/embeddinggemma2/` from two references:

* **transformers** (PyTorch, fp32, `google/embeddinggemma-2`) — the model authors' processor and
  forward pass. It pins the token layout (BOS/EOS, image placeholders), the image resize and
  patch layout, and gives the "true" vectors.
* **ORT-only** — the same processor tensors fed to the pinned `onnx-community` export in
  onnxruntime, at fp32 / q8 / q4. Rust live tests compare against the vectors for the
  quantization the manifest ships, so a mismatch isolates *our* preprocessing, not quantization.

It also prints the quantization-fidelity (S6) table. `--measure` instead runs the padding-leak
(S4), latency (S5), wide fidelity (S6) and modality-gap (S7) probes recorded in
`docs/llm-ai-features.md`; `--time-one` runs a single latency case so `/usr/bin/time -l` can read
its peak RSS.

Run with an isolated interpreter (inputs are downloaded files):

    python -I scripts/model-reference/embeddinggemma2_reference.py \
        --models <dir with onnx/ + tokenizer.json> --hf-home <cache dir> --out <fixture dir>

Requires: torch, torchvision, transformers>=5.26, onnxruntime, pillow, numpy, resvg_py.
"""

import argparse
import hashlib
import io
import json
import os
import random
import sys

TEXT_REVISION = "f9972ac22e696a105c482202646979e33e4b5a1e"  # google/embeddinggemma-2
BUDGETS = [70, 140, 280, 560, 1120]
MATRYOSHKA_DIMS = 256
QUANTS = {"fp32": "", "q8": "_quantized", "q4": "_q4"}
# The quantization the manifest ships (S6: q4 fell below 0.99 worst-case cosine to fp32). Only its
# ORT vectors are written to the fixture; the others are measured and printed.
SHIPPED_QUANT = "q8"
# Long documents keep only text + count in the fixture; their ids are what Rust must re-derive.
MAX_FIXTURE_TOKEN_IDS = 4096

WORDS = (
    "river stone garden lamp window orchard copper meadow lantern harbor violin cedar "
    "compass thunder pebble quill ember glacier saffron canyon velvet beacon walnut tide "
    "maple falcon prism harvest marble ivory cobalt willow summit hollow ribbon anchor"
).split()


def long_document(seed: int, words: int) -> str:
    rng = random.Random(seed)
    sentences = []
    while sum(len(s.split()) for s in sentences) < words:
        n = rng.randint(6, 14)
        sentence = " ".join(rng.choice(WORDS) for _ in range(n))
        sentences.append(sentence.capitalize() + f" ({rng.randint(1, 999)}).")
    return " ".join(sentences)


TEXT_CASES = [
    ("query", "task: search result | query: Which planet is known as the Red Planet?"),
    ("doc_titled", "title: Mars | text: Mars, known for its reddish appearance, is often referred to as the Red Planet."),
    ("doc_untitled", "title: none | text: Venus is often called Earth's twin because of its similar size and proximity."),
    ("doc_empty_body", "title: Groceries | text: "),
    ("doc_3k", "title: none | text: " + long_document(3, 2_000)),
    ("doc_9k", "title: none | text: " + long_document(9, 6_500)),
]

SAMPLE_EXCALIDRAW_SVG = """<svg version="1.1" xmlns="http://www.w3.org/2000/svg" viewBox="0 0 400 300" width="400" height="300">
<!-- svg-source:excalidraw -->
<rect x="0" y="0" width="400" height="300" fill="#ffffff"></rect>
<g stroke-linecap="round"><path d="M40 60 L180 60 L180 160 L40 160 Z" stroke="#1e1e1e" stroke-width="2" fill="#a5d8ff"></path></g>
<g stroke-linecap="round"><ellipse cx="290" cy="110" rx="70" ry="50" stroke="#1e1e1e" stroke-width="2" fill="#ffc9c9"></ellipse></g>
<g stroke-linecap="round"><path d="M180 110 C200 108, 210 112, 220 110" stroke="#1e1e1e" stroke-width="2" fill="none"></path>
<path d="M210 103 L220 110 L210 117" stroke="#1e1e1e" stroke-width="2" fill="none"></path></g>
<g stroke-linecap="round"><path d="M60 230 Q200 190 340 240" stroke="#2f9e44" stroke-width="4" fill="none"></path></g>
</svg>"""


def synthetic_images():
    from PIL import Image, ImageDraw

    red_disc = Image.new("RGB", (640, 480), (255, 255, 255))
    ImageDraw.Draw(red_disc).ellipse((170, 90, 470, 390), fill=(220, 20, 20))

    stripes = Image.new("RGB", (300, 1200), (255, 255, 255))
    draw = ImageDraw.Draw(stripes)
    for x in range(0, 300, 40):
        draw.rectangle((x, 0, x + 19, 1199), fill=(20, 60, 200))

    tiny = Image.new("RGB", (20, 20), (0, 0, 0))
    draw = ImageDraw.Draw(tiny)
    for y in range(0, 20, 5):
        for x in range(0, 20, 5):
            if (x + y) // 5 % 2 == 0:
                draw.rectangle((x, y, x + 4, y + 4), fill=(250, 220, 0))

    rgba = Image.new("RGBA", (200, 150), (0, 0, 0, 0))
    ImageDraw.Draw(rgba).polygon([(100, 10), (190, 140), (10, 140)], fill=(30, 160, 60, 160))

    return [
        ("red_disc_640x480", red_disc, "png"),
        ("blue_stripes_300x1200", stripes, "png"),
        ("checker_20x20", tiny, "png"),
        ("green_triangle_rgba_200x150", rgba, "png"),
    ]


def png_bytes(image) -> bytes:
    buffer = io.BytesIO()
    image.save(buffer, format="PNG")
    return buffer.getvalue()


def composite_on_white(image):
    """What the Rust decoder does with alpha (and what the processor's RGB conversion would
    otherwise do with black): composite onto white, then drop alpha."""
    from PIL import Image

    if image.mode in ("RGBA", "LA") or (image.mode == "P" and "transparency" in image.info):
        rgba = image.convert("RGBA")
        white = Image.new("RGBA", rgba.size, (255, 255, 255, 255))
        return Image.alpha_composite(white, rgba).convert("RGB")
    return image.convert("RGB")


def normalize(vector):
    import numpy as np

    vector = np.asarray(vector, dtype=np.float64)
    return vector / max(np.linalg.norm(vector), 1e-12)


def matryoshka(vector, dims=MATRYOSHKA_DIMS):
    return normalize(vector[:dims])


def cosine(a, b) -> float:
    import numpy as np

    return float(np.dot(normalize(a), normalize(b)))


class OrtReference:
    def __init__(self, models_dir: str, quant: str):
        import onnxruntime as ort

        suffix = QUANTS[quant]
        options = ort.SessionOptions()
        self.text = ort.InferenceSession(
            os.path.join(models_dir, "onnx", f"model{suffix}.onnx"), options, providers=["CPUExecutionProvider"]
        )
        self.vision = ort.InferenceSession(
            os.path.join(models_dir, "onnx", f"vision_encoder{suffix}.onnx"),
            options,
            providers=["CPUExecutionProvider"],
        )

    def embed_ids(self, ids, image_features=None):
        import numpy as np

        empty = np.zeros((0, 512), dtype=np.float32)
        ids = np.asarray([ids], dtype=np.int64)
        out = self.text.run(
            ["sentence_embedding"],
            {
                "input_ids": ids,
                "attention_mask": np.ones_like(ids),
                "image_features": empty if image_features is None else image_features,
                "video_features": empty,
                "audio_features": empty,
            },
        )
        return out[0][0]

    def image_features(self, pixel_values, position_ids):
        return self.vision.run(
            ["image_features"],
            {"pixel_values": pixel_values.astype("float32"), "pixel_position_ids": position_ids.astype("int64")},
        )[0]


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--models", required=True)
    parser.add_argument("--hf-home", required=True)
    parser.add_argument("--out", required=True)
    args = parser.parse_args()
    os.environ["HF_HOME"] = args.hf_home

    import numpy as np
    import resvg_py
    import torch
    from PIL import Image
    from transformers import AutoModel, AutoProcessor

    processor = AutoProcessor.from_pretrained("google/embeddinggemma-2", revision=TEXT_REVISION)
    model = AutoModel.from_pretrained("google/embeddinggemma-2", revision=TEXT_REVISION, dtype=torch.float32).eval()
    ort_refs = {quant: OrtReference(args.models, quant) for quant in QUANTS}
    os.makedirs(os.path.join(args.out, "images"), exist_ok=True)

    def torch_embed(encoded):
        inputs = {k: v for k, v in encoded.items() if k != "num_soft_tokens_per_image"}
        with torch.no_grad():
            hidden = model(**inputs).last_hidden_state[0]
        mask = encoded["attention_mask"][0].unsqueeze(-1).float()
        return normalize(((hidden * mask).sum(0) / mask.sum()).numpy())

    fixtures = {"model_revision": TEXT_REVISION, "matryoshka_dims": MATRYOSHKA_DIMS, "text": [], "images": []}

    # ---- Text ----
    for name, text in TEXT_CASES:
        encoded = processor(text=[text], return_tensors="pt")
        ids = encoded["input_ids"][0].tolist()
        case = {"name": name, "text": text, "token_ids": ids, "token_count": len(ids)}
        if len(ids) <= 8192:
            reference = torch_embed(encoded)
            case["transformers_768"] = reference.tolist()
        for quant, ort_ref in ort_refs.items():
            vector = ort_ref.embed_ids(ids)
            case[f"ort_{quant}_768"] = np.asarray(vector, dtype=np.float64).tolist()
            case[f"ort_{quant}_256"] = matryoshka(vector).tolist()
        fixtures["text"].append(case)
        print(f"text {name}: {len(ids)} tokens; ids[:3]={ids[:3]} ids[-2:]={ids[-2:]}")

    # ---- Images ----
    svg_png = resvg_py.svg_to_bytes(svg_string=SAMPLE_EXCALIDRAW_SVG, background="#ffffff", skip_system_fonts=True)
    with open(os.path.join(args.out, "images", "excalidraw_sample.svg"), "w") as f:
        f.write(SAMPLE_EXCALIDRAW_SVG)
    sources = synthetic_images()
    for name, image, _ in sources:
        with open(os.path.join(args.out, "images", f"{name}.png"), "wb") as f:
            f.write(png_bytes(image))

    image_cases = [(name, composite_on_white(image), f"{name}.png", None) for name, image, _ in sources]
    image_cases.append(
        ("excalidraw_sample", Image.open(io.BytesIO(bytes(svg_png))).convert("RGB"), "excalidraw_sample.svg", None)
    )
    for name, rgb, source_file, _ in image_cases:
        processor.image_processor.max_soft_tokens = 280
        encoded = processor(images=[[rgb]], return_tensors="pt")
        pixel_values = encoded["pixel_values"].numpy()
        positions = encoded["image_position_ids"].numpy()
        ids = encoded["input_ids"][0].tolist()
        real = int((positions[0] != -1).all(-1).sum())
        # Patches are row-major (y, x); position ids are (x, y). Recover the resized image.
        xs, ys = positions[0, :real, 0], positions[0, :real, 1]
        grid_w, grid_h = int(xs.max()) + 1, int(ys.max()) + 1
        patches = pixel_values[0, :real].reshape(grid_h, grid_w, 16, 16, 3)
        resized = patches.transpose(0, 2, 1, 3, 4).reshape(grid_h * 16, grid_w * 16, 3)
        resized_u8 = np.rint(resized * 255.0).clip(0, 255).astype(np.uint8)
        resized_file = f"{name}_resized_280.png"
        Image.fromarray(resized_u8).save(os.path.join(args.out, "images", resized_file))
        soft_tokens = real // 9
        case = {
            "name": name,
            "source_file": source_file,
            "source_size": list(rgb.size),
            "budget": 280,
            "target_size": [grid_w * 16, grid_h * 16],
            "num_patches": real,
            "num_soft_tokens": soft_tokens,
            "token_ids_head": ids[:3],
            "token_ids_tail": ids[-2:],
            "token_count": len(ids),
            "position_ids_head": positions[0, :4].tolist(),
            "position_ids_at_real_end": positions[0, real - 1 : real + 1].tolist(),
            "pixel_values_sum": float(pixel_values[0, :real].astype(np.float64).sum()),
            "pixel_values_samples": [float(pixel_values[0, i // 768, i % 768]) for i in (0, 1, 767, 768, real * 768 - 1)],
            "resized_png": resized_file,
            "resized_png_sha256": hashlib.sha256(resized_u8.tobytes()).hexdigest(),
            "transformers_768": torch_embed(encoded).tolist(),
        }
        for quant, ort_ref in ort_refs.items():
            features = ort_ref.image_features(pixel_values, positions)
            assert features.shape == (soft_tokens, 512), features.shape
            vector = ort_ref.embed_ids(ids, features)
            case[f"ort_{quant}_768"] = np.asarray(vector, dtype=np.float64).tolist()
            case[f"ort_{quant}_256"] = matryoshka(vector).tolist()
        fixtures["images"].append(case)
        print(f"image {name}: target {case['target_size']} soft tokens {soft_tokens} ids {ids[:3]}..{ids[-2:]}")

    # ---- Target sizes for every budget (pure arithmetic; no inference) ----
    from transformers.models.embedding_gemma2.processing_embedding_gemma2 import get_aspect_ratio_preserving_size

    size_cases = []
    for h, w in [(480, 640), (1200, 300), (20, 20), (150, 200), (300, 400), (1, 4000), (4000, 30), (3000, 4000)]:
        for budget in BUDGETS:
            try:
                th, tw = get_aspect_ratio_preserving_size(h, w, 16, budget * 9, 3)
                size_cases.append({"height": h, "width": w, "budget": budget, "target": [th, tw]})
            except ValueError as error:
                size_cases.append({"height": h, "width": w, "budget": budget, "error": str(error)[:80]})
    fixtures["target_sizes"] = size_cases

    report_fidelity_and_gap(fixtures)
    with open(os.path.join(args.out, "fixtures.json"), "w") as f:
        json.dump(prune_for_fixture(fixtures), f, indent=1)


def prune_for_fixture(fixtures):
    """Keep only the shipped quantization's vectors and short token-id lists."""
    shipped = (f"ort_{SHIPPED_QUANT}_768", f"ort_{SHIPPED_QUANT}_256")
    for kind in ("text", "images"):
        for case in fixtures[kind]:
            for key in [k for k in case if k.startswith("ort_") and k not in shipped]:
                del case[key]
            if len(case.get("token_ids", [])) > MAX_FIXTURE_TOKEN_IDS:
                del case["token_ids"]
    fixtures["shipped_quantization"] = SHIPPED_QUANT
    return fixtures


def report_fidelity_and_gap(fixtures):
    print("\n== S6 fixture fidelity (cosine vs transformers fp32, 768d) ==")
    for kind in ("text", "images"):
        for case in fixtures[kind]:
            if "transformers_768" not in case:
                continue
            row = [f"{q}={cosine(case['transformers_768'], case[f'ort_{q}_768']):.5f}" for q in QUANTS]
            print(f"  {kind:6} {case['name']:28} " + " ".join(row))


def measure(models_dir: str, quant: str):
    """S4 padding leak, S6 fidelity over ~50 inputs, S7 modality gap (CPU, onnxruntime)."""
    import numpy as np
    from tokenizers import Tokenizer
    from transformers import AutoProcessor

    tokenizer = Tokenizer.from_file(os.path.join(models_dir, "tokenizer.json"))
    refs = {q: OrtReference(models_dir, q) for q in ("fp32", quant, "q4")}
    processor = AutoProcessor.from_pretrained("google/embeddinggemma-2", revision=TEXT_REVISION)

    # S4: does right padding leak into real tokens' pooled vector?
    short = tokenizer.encode("title: none | text: short note").ids
    long = tokenizer.encode("title: none | text: " + long_document(1, 60)).ids
    padded = short + [0] * (len(long) - len(short))
    mask = np.array([[1] * len(short) + [0] * (len(long) - len(short)), [1] * len(long)], dtype=np.int64)
    empty = np.zeros((0, 512), dtype=np.float32)
    batch = refs[quant].text.run(
        ["sentence_embedding"],
        {"input_ids": np.array([padded, long], dtype=np.int64), "attention_mask": mask,
         "image_features": empty, "video_features": empty, "audio_features": empty},
    )[0]
    solo = refs[quant].embed_ids(short)
    print(f"S4 padded-vs-solo cosine {cosine(batch[0], solo):.7f}  max abs diff {np.abs(batch[0] - solo).max():.2e}")

    # S6: ~40 texts + 10 image variants, worst-case cosine of each quantization against fp32.
    texts = [f"title: none | text: {long_document(seed, 20 + seed * 37)}" for seed in range(30)]
    texts += [f"task: search result | query: {long_document(100 + seed, 6)}" for seed in range(10)]
    worst = {"text": {}, "image": {}}
    for text in texts:
        ids = tokenizer.encode(text).ids
        base = refs["fp32"].embed_ids(ids)
        for q in (quant, "q4"):
            worst["text"][q] = min(worst["text"].get(q, 1.0), cosine(base, refs[q].embed_ids(ids)))
    from PIL import ImageFilter

    images = [composite_on_white(image) for _, image, _ in synthetic_images()]
    images += [image.rotate(17, expand=True, fillcolor="white") for image in images[:3]]
    images += [image.filter(ImageFilter.GaussianBlur(3)) for image in images[:3]]
    for image in images:
        for budget in (140, 280):
            processor.image_processor.max_soft_tokens = budget
            enc = processor(images=[[image]], return_tensors="np")
            ids = enc["input_ids"][0].tolist()
            vectors = {}
            for q in ("fp32", quant, "q4"):
                features = refs[q].image_features(enc["pixel_values"], enc["image_position_ids"])
                vectors[q] = refs[q].embed_ids(ids, features)
            for q in (quant, "q4"):
                worst["image"][q] = min(worst["image"].get(q, 1.0), cosine(vectors["fp32"], vectors[q]))
    print(f"S6 worst-case cosine vs fp32 over {len(texts)} texts / {len(images) * 2} image runs: {worst}")

    # S7: modality gap at the app's 256 Matryoshka dims, using the shipped quantization.
    processor.image_processor.max_soft_tokens = 280
    captions = ["a red circle", "blue vertical stripes", "a yellow and black checkerboard",
                "a green triangle", "a diagram with a blue box, a pink ellipse and an arrow"]
    image_vectors = []
    for image in images[:4] + [None]:
        if image is None:
            import resvg_py
            from PIL import Image

            png = resvg_py.svg_to_bytes(svg_string=SAMPLE_EXCALIDRAW_SVG, background="#ffffff", skip_system_fonts=True)
            image = Image.open(io.BytesIO(bytes(png))).convert("RGB")
        enc = processor(images=[[image]], return_tensors="np")
        features = refs[quant].image_features(enc["pixel_values"], enc["image_position_ids"])
        image_vectors.append(matryoshka(refs[quant].embed_ids(enc["input_ids"][0].tolist(), features)))
    query_vectors = [matryoshka(refs[quant].embed_ids(tokenizer.encode(f"task: search result | query: {c}").ids)) for c in captions]
    doc_vectors = [matryoshka(refs[quant].embed_ids(tokenizer.encode(f"title: none | text: {c}").ids)) for c in captions]
    matched = [float(np.dot(query_vectors[i], image_vectors[i])) for i in range(5)]
    unmatched = [float(np.dot(query_vectors[i], image_vectors[j])) for i in range(5) for j in range(5) if i != j]
    doc_image = [float(np.dot(doc_vectors[i], image_vectors[i])) for i in range(5)]
    image_image = [float(np.dot(image_vectors[i], image_vectors[j])) for i in range(5) for j in range(i + 1, 5)]
    text_text = [float(np.dot(doc_vectors[i], doc_vectors[j])) for i in range(5) for j in range(i + 1, 5)]
    ranks_ok = sum(int(np.argmax([np.dot(query_vectors[i], v) for v in image_vectors]) == i) for i in range(5))
    def stats(values):
        return f"min {min(values):.3f} mean {sum(values) / len(values):.3f} max {max(values):.3f}"
    print(f"S7 query->own image   {stats(matched)}  (top-1 correct {ranks_ok}/5)")
    print(f"S7 query->other image {stats(unmatched)}")
    print(f"S7 caption doc->image {stats(doc_image)}")
    print(f"S7 image<->image      {stats(image_image)}")
    print(f"S7 doc<->doc          {stats(text_text)}")


def time_one(models_dir: str, quant: str, provider: str, mode: str, size: int):
    """One latency case in a fresh process (so peak RSS is attributable): `text <tokens>` or
    `vision <budget>`; prints the median of 3 warm runs after one warm-up."""
    import time

    import numpy as np
    import onnxruntime as ort

    providers = ["CoreMLExecutionProvider", "CPUExecutionProvider"] if provider == "coreml" else ["CPUExecutionProvider"]
    suffix = QUANTS[quant]
    empty = np.zeros((0, 512), dtype=np.float32)
    if mode == "text":
        session = ort.InferenceSession(os.path.join(models_dir, "onnx", f"model{suffix}.onnx"), providers=providers)
        rng = np.random.default_rng(0)
        ids = np.array([[2] + rng.integers(1000, 200000, size - 2).tolist() + [1]], dtype=np.int64)
        feeds = {"input_ids": ids, "attention_mask": np.ones_like(ids), "image_features": empty,
                 "video_features": empty, "audio_features": empty}
        run = lambda: session.run(["sentence_embedding"], feeds)
    else:
        session = ort.InferenceSession(os.path.join(models_dir, "onnx", f"vision_encoder{suffix}.onnx"), providers=providers)
        max_patches = size * 9
        side = int((max_patches) ** 0.5) // 3 * 3
        real = side * side
        pixels = np.zeros((1, max_patches, 768), dtype=np.float32)
        pixels[0, :real] = 0.5
        positions = -np.ones((1, max_patches, 2), dtype=np.int64)
        positions[0, :real] = [[x, y] for y in range(side) for x in range(side)]
        feeds = {"pixel_values": pixels, "pixel_position_ids": positions}
        run = lambda: session.run(["image_features"], feeds)
    run()
    timings = []
    for _ in range(3):
        started = time.perf_counter()
        run()
        timings.append(time.perf_counter() - started)
    print(f"S5 {provider} {quant} {mode} {size}: median {sorted(timings)[1] * 1000:.0f} ms")


if __name__ == "__main__":
    if "--measure" in sys.argv:
        measure(sys.argv[sys.argv.index("--models") + 1], sys.argv[sys.argv.index("--quant") + 1])
    elif "--time-one" in sys.argv:
        i = sys.argv.index("--time-one")
        time_one(sys.argv[sys.argv.index("--models") + 1], sys.argv[i + 1], sys.argv[i + 2], sys.argv[i + 3], int(sys.argv[i + 4]))
    else:
        sys.exit(main())
