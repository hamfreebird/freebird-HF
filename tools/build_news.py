#!/usr/bin/env python3
"""Generate a local test news bulletin with VoiceStudio TTS.

Output is 12 kHz mono PCM under gitignored local_assets/audio/news/.
Public builds contain no TTS audio and use synthesized programme material.

Usage:
  python tools/build_news.py
  python tools/build_news.py --text-file local_assets/content/news/draft.txt
"""

from __future__ import annotations

import argparse
import io
import json
import sys
import urllib.request
import wave
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
OUT_DIR = ROOT / "local_assets" / "audio" / "news"
MANIFEST = ROOT / "local_assets" / "content" / "manifest.tsv"
ENDPOINT = "http://127.0.0.1:3900/v1/audio/speech"

DEFAULT_TEXT = """各位听众，晚上好。这里是自由鸟短波广播，为您播报本时段的测试新闻。
第一条，今天夜间，华北地区天气晴朗，气温逐步下降，短波收听条件总体稳定。
第二条，太阳活动处于中等水平，二十米波段在白天仍有较好的传播机会。
第三条，如果您正在收听本台，请尝试调整天线方向，并适当收窄带宽，以减少邻道干扰。
第四条，本台正在测试新的节目编排系统，稍后将播放音乐节目，请继续锁定。
以上是本次测试新闻，感谢收听，祝您晚安。"""


def post_tts(text: str, voice: str, steps: int) -> bytes:
    body = json.dumps(
        {
            "model": "omnivoice",
            "input": text,
            "voice": voice,
            "response_format": "wav",
            "language": "zh",
            "num_step": steps,
        },
        ensure_ascii=False,
    ).encode("utf-8")
    request = urllib.request.Request(
        ENDPOINT, data=body, headers={"Content-Type": "application/json"}, method="POST"
    )
    with urllib.request.urlopen(request, timeout=900) as response:
        return response.read()


def read_wav(data: bytes) -> tuple[int, int, bytes]:
    with wave.open(io.BytesIO(data), "rb") as handle:
        return handle.getframerate(), handle.getnchannels(), handle.readframes(handle.getnframes())


def main() -> int:
    if hasattr(sys.stdout, "reconfigure"):
        sys.stdout.reconfigure(encoding="utf-8", errors="replace")
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--text-file", type=Path)
    parser.add_argument("--voice", default="alloy")
    parser.add_argument("--steps", type=int, default=8)
    parser.add_argument("--title", default="自由鸟晚间新闻 · 本地测试")
    parser.add_argument("--name", default="bulletin_01")
    args = parser.parse_args()
    text = (
        args.text_file.read_text(encoding="utf-8").strip()
        if args.text_file
        else DEFAULT_TEXT
    )
    if not text:
        print("empty news text", file=sys.stderr)
        return 2

    sentences = [part.strip() for part in text.replace("\n", "").split("。") if part.strip()]
    if not sentences:
        sentences = [text]
    print(f"generating {len(sentences)} sentence(s) with voice={args.voice}")
    rates: set[int] = set()
    channels: set[int] = set()
    frames: list[bytes] = []
    for index, sentence in enumerate(sentences, 1):
        chunk = post_tts(sentence + "。", args.voice, args.steps)
        rate, channel, pcm = read_wav(chunk)
        rates.add(rate)
        channels.add(channel)
        frames.append(pcm)
        print(f"  {index}/{len(sentences)}  {len(pcm) / (rate * channel * 2):.1f}s  {sentence[:28]}")
    if len(rates) != 1 or len(channels) != 1:
        print("TTS returned inconsistent formats", file=sys.stderr)
        return 1
    rate = rates.pop()
    channels = channels.pop()
    silence = b"\x00" * int(rate * channels * 2 * 0.28)
    combined = silence.join(frames)

    OUT_DIR.mkdir(parents=True, exist_ok=True)
    raw = OUT_DIR / f"{args.name}.wav"
    with wave.open(str(raw), "wb") as handle:
        handle.setnchannels(channels)
        handle.setsampwidth(2)
        handle.setframerate(rate)
        handle.writeframes(combined)
    target = OUT_DIR / f"{args.name}.pcm"
    import subprocess

    command = [
        "ffmpeg",
        "-hide_banner",
        "-loglevel",
        "error",
        "-y",
        "-i",
        str(raw),
        "-ac",
        "1",
        "-ar",
        "12000",
        "-af",
        "highpass=f=120,lowpass=f=4200,"
        "acompressor=threshold=-20dB:ratio=4:attack=3:release=80,"
        "loudnorm=I=-20:TP=-2",
        "-f",
        "s16le",
        str(target),
    ]
    result = subprocess.run(command, capture_output=True, text=True, check=False)
    if result.returncode != 0:
        print(result.stderr.strip()[:300], file=sys.stderr)
        return 1
    target.with_suffix(".title").write_text(args.title + "\n", encoding="utf-8")
    duration = target.stat().st_size / (12_000 * 2)
    print(f"built {target} ({duration:.1f}s)")
    if MANIFEST.parent.exists():
        with MANIFEST.open("a", encoding="utf-8", newline="\n") as handle:
            handle.write(
                f"news_0001|news|{args.title}|{duration:.2f}|local_tts|local-only|"
                f"local_assets/audio/news/{args.name}.pcm\n"
            )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
