#!/usr/bin/env python3
"""Generate the room background through the local FLUX.3 Image Klein service.

The model weights are not part of this repository. Run the local service at
http://127.0.0.1:7860 first (outside this repository), then:

    python tools/generate_room_art.py

The generated image is an Output of the model, not a model derivative. The
project records the generation in assets/ATTRIBUTION.md and uses the output as
an AI-generated room background.
"""

from __future__ import annotations

import argparse
import json
import sys
import time
import urllib.error
import urllib.request
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
DEFAULT_PROMPT = """
Ultra-wide panoramic hand-painted 2D adventure game background, 4:1 aspect
ratio, cozy shortwave radio listening room, eye-level orthographic view.
Warm beige plaster wall with watercolor stains, dark wooden floor, and a long
wooden desk on the left third. On the desk: a vintage shortwave radio with a
glowing green dial, a brass desk lamp, black headphones, a ceramic mug, an
open notebook, and a sleeping tabby cat on a wooden chair. Above the desk, a
completely empty cork pinboard with a bare cork surface and only three small
brass pins, absolutely no paper notes. The right two thirds of the wall is
completely blank plaster, no window, no frame, no glass, no door, just empty
wall space. Muted earthy watercolor palette, fine dark ink outlines, subtle
paper grain, soft flat lighting, no people, no text, no UI.
""".strip()


def request_json(path: str, payload: dict | None = None) -> dict:
    data = None
    headers = {}
    if payload is not None:
        data = json.dumps(payload, ensure_ascii=False).encode("utf-8")
        headers["Content-Type"] = "application/json; charset=utf-8"
    req = urllib.request.Request(
        "http://127.0.0.1:7860" + path, data=data, headers=headers, method="POST" if data else "GET"
    )
    with urllib.request.urlopen(req, timeout=30) as response:
        return json.loads(response.read().decode("utf-8"))


def wait_for_image(timeout_s: int) -> str:
    deadline = time.time() + timeout_s
    while time.time() < deadline:
        status = request_json("/api/status")
        print(
            f"  {status.get('stage')} {status.get('step')}/{status.get('total_steps')}",
            flush=True,
        )
        if status.get("error"):
            raise RuntimeError(status["error"])
        if not status.get("busy") and status.get("image_url"):
            return status["image_url"]
        time.sleep(5)
    raise TimeoutError("generation timed out")


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--out", default=str(ROOT / "assets" / "images" / "room_base.png"))
    parser.add_argument("--width", type=int, default=1536)
    parser.add_argument("--height", type=int, default=384)
    parser.add_argument("--steps", type=int, default=12)
    parser.add_argument("--seed", type=int, default=91)
    parser.add_argument("--prompt", default=DEFAULT_PROMPT)
    parser.add_argument("--timeout", type=int, default=900)
    parser.add_argument("--force", action="store_true", help="overwrite an existing output")
    args = parser.parse_args()

    out = Path(args.out)
    if out.exists() and not args.force:
        print(f"{out} exists; pass --force to overwrite", file=sys.stderr)
        return 2

    request_json(
        "/api/generate",
        {
            "prompt": args.prompt,
            "width": args.width,
            "height": args.height,
            "steps": args.steps,
            "seed": args.seed,
        },
    )
    image_url = wait_for_image(args.timeout)
    out.parent.mkdir(parents=True, exist_ok=True)
    with urllib.request.urlopen("http://127.0.0.1:7860" + image_url, timeout=60) as response:
        out.write_bytes(response.read())
    print(f"wrote {out} ({out.stat().st_size / 1024:.0f} KiB)")
    return 0


if __name__ == "__main__":
    try:
        raise SystemExit(main())
    except (urllib.error.URLError, RuntimeError, TimeoutError) as error:
        print(f"generation failed: {error}", file=sys.stderr)
        raise SystemExit(1) from error

