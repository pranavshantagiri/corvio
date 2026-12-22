"""Draw the Corvio icon (a record in the corner of a black tile) at every size
Windows uses. Run it after changing the drawing: python tools/make_icon.py
Small sizes get a thicker rim and no grooves, so they stay readable."""
import pathlib
import numpy as np
from PIL import Image

OUT = pathlib.Path(__file__).resolve().parent.parent / "crates/corvio-app/assets"
SS = 6  # samples per pixel, each way


def draw(size):
    n = size * SS
    y, x = (np.mgrid[0:n, 0:n] + 0.5) / n
    # Fit the tile with a hair of margin so its edge isn't cut.
    m = 0.02
    u, v = (x - m) / (1 - 2 * m), (y - m) / (1 - 2 * m)
    small = size <= 32
    # Rounded tile: distance to its edge, negative inside.
    r = 0.235
    qx, qy = np.abs(u - 0.5) - (0.5 - r), np.abs(v - 0.5) - (0.5 - r)
    edge = np.hypot(np.maximum(qx, 0), np.maximum(qy, 0)) + np.minimum(np.maximum(qx, qy), 0) - r

    grey = 0.035 + 0.035 * np.clip(u * 0.6 + (1 - v) * 0.6, 0, 1)
    img = np.repeat(grey[..., None], 3, axis=2)

    # The record. Every ring shares one centre, which is also the spindle hole.
    cx, cy = 0.105, 0.86
    d = np.hypot(u - cx, v - cy)
    a = np.degrees(np.arctan2(cy - v, u - cx))
    shine = np.exp(-(((a - 57) / 15) ** 2)) + 0.12 * np.exp(-(((a + 10) / 25) ** 2))
    R = 0.615

    def ring(lo, hi, value):
        img[(d >= lo) & (d < hi)] = np.asarray(value)[(d >= lo) & (d < hi)] if np.ndim(value) == 3 else value

    vinyl = np.repeat((0.085 + 0.40 * shine * (0.35 + 0.65 * d / R))[..., None], 3, axis=2)
    rim = np.repeat((0.30 + 0.30 * shine)[..., None], 3, axis=2)
    ring(0, R, 0.012)
    ring(0.275, R - 0.045, vinyl)
    ring(R - (0.045 if small else 0.018), R, rim + (0.12 if small else 0))
    if not small:
        for g in (0.375, 0.473):
            ring(g - 0.0035, g + 0.0035, 0.015)
    label = 0.235 if small else 0.205
    ring(0, label, (0.925, 0.89, 0.865))
    ring(0, 0.045 if small else 0.029, 0.015)

    # A faint light edge, so the tile shows on a black taskbar.
    w = 0.03 if small else 0.007
    img[(edge > -w)] = np.maximum(img[(edge > -w)], 0.21)
    alpha = (edge <= 0).astype(float)[..., None]
    # Average premultiplied, so the outline has no dark fringe.
    pack = lambda z: z.reshape(size, SS, size, SS, -1).mean(axis=(1, 3))
    al = pack(alpha)
    rgb = pack(img * alpha) / np.maximum(al, 1e-6)
    return Image.fromarray((np.concatenate([rgb, al], 2).clip(0, 1) * 255).round().astype("uint8"), "RGBA")


if __name__ == "__main__":
    sizes = [16, 20, 24, 32, 40, 48, 64, 128, 256]
    pics = [draw(s) for s in sizes]
    pics[-1].save(OUT / "icon.ico", sizes=[(s, s) for s in sizes], append_images=pics[:-1])
    pics[-1].save(OUT / "icon.png")
