#!/usr/bin/env python3
"""Regenerate the Android adaptive-icon foreground and monochrome PNGs from icons/icon.png.

Launchers show only the central 72dp of the 108dp adaptive canvas, so the badge art at full
size has its wing tips clipped. This shrinks the art and paints the badge's outer black/orange
rings with the cream fill: on squircle masks (Samsung) the shrunk rings would otherwise peek
into the corners. ic_launcher_background must be the same cream so the canvas edge is seamless.

The monochrome layer (Android 13+ themed icons) uses only alpha as the silhouette, so it is the
bee keyed out of the cream by colour distance. The cream is flat, which makes a colour key
cleaner than an ML background remover and keeps the thin wing veins.

Run from the repo root after `cargo tauri icon` (which overwrites these files):
    python3 scripts/android-launcher-icon.py      # needs Pillow + numpy
Idempotent: always reads the unscaled master, never its own output.
"""
from pathlib import Path

import numpy as np
from PIL import Image

REPO_ROOT = Path(__file__).resolve().parent.parent
MASTER_ICON_PATH = REPO_ROOT / "crates/syllepsis-tauri/icons/icon.png"
ANDROID_RES_DIR = REPO_ROOT / "crates/syllepsis-tauri/gen/android/app/src/main/res"

# Fraction of the 108dp canvas the badge art spans. The wing tips reach 0.824 of the art's
# half-width; the circular mask shows 72/108 = 0.667, so the scale must stay below 0.81.
FOREGROUND_ART_SCALE = 0.78
# Badge-relative radius (1.0 = canvas half-width) where the orange ring's antialiasing begins;
# the bee itself reaches ~0.83.
CREAM_FILL_OUTER_RADIUS_FRACTION = 0.847
# Must match res/values/ic_launcher_background.xml.
BADGE_CREAM_RGBA = (255, 250, 241, 255)
# Colour distance from the cream: the background measures < 4, the bee body mostly > 130. Alpha
# ramps linearly between these so antialiased edges and faint veins stay soft, not jagged.
SILHOUETTE_TRANSPARENT_BELOW_DISTANCE = 8.0
SILHOUETTE_OPAQUE_ABOVE_DISTANCE = 110.0
FOREGROUND_CANVAS_PX_BY_DENSITY = {
    "mdpi": 108, "hdpi": 162, "xhdpi": 216, "xxhdpi": 324, "xxxhdpi": 432,
}


def badge_art_with_rings_painted_cream(master: Image.Image) -> Image.Image:
    pixels = np.array(master.convert("RGBA"))
    size = pixels.shape[0]
    rows, cols = np.mgrid[0:size, 0:size]
    centre = (size - 1) / 2
    radius_fraction = np.hypot(cols - centre, rows - centre) / (size / 2)
    pixels[radius_fraction > CREAM_FILL_OUTER_RADIUS_FRACTION] = BADGE_CREAM_RGBA
    return Image.fromarray(pixels)


def bee_silhouette(cream_badge_art: Image.Image) -> Image.Image:
    pixels = np.array(cream_badge_art.convert("RGBA")).astype(np.float64)
    distance_from_cream = np.linalg.norm(pixels[:, :, :3] - BADGE_CREAM_RGBA[:3], axis=2)
    ramp = (distance_from_cream - SILHOUETTE_TRANSPARENT_BELOW_DISTANCE) / (
        SILHOUETTE_OPAQUE_ABOVE_DISTANCE - SILHOUETTE_TRANSPARENT_BELOW_DISTANCE
    )
    alpha = (np.clip(ramp, 0.0, 1.0) * 255).round().astype(np.uint8)
    silhouette = np.full(pixels.shape, 255, dtype=np.uint8)  # colour is ignored; white for previews
    silhouette[:, :, 3] = alpha
    return Image.fromarray(silhouette)


def write_scaled_layer(art: Image.Image, file_stem: str) -> None:
    for density, canvas_px in FOREGROUND_CANVAS_PX_BY_DENSITY.items():
        art_px = round(canvas_px * FOREGROUND_ART_SCALE)
        canvas = Image.new("RGBA", (canvas_px, canvas_px), (0, 0, 0, 0))
        offset = (canvas_px - art_px) // 2
        canvas.alpha_composite(art.resize((art_px, art_px), Image.LANCZOS), (offset, offset))
        out_path = ANDROID_RES_DIR / f"mipmap-{density}" / f"{file_stem}.png"
        canvas.save(out_path, optimize=True)
        print(f"wrote {out_path.relative_to(REPO_ROOT)} ({canvas_px}px, art {art_px}px)")


def main() -> None:
    art = badge_art_with_rings_painted_cream(Image.open(MASTER_ICON_PATH))
    write_scaled_layer(art, "ic_launcher_foreground")
    write_scaled_layer(bee_silhouette(art), "ic_launcher_monochrome")


if __name__ == "__main__":
    main()
