#!/usr/bin/env python3
"""Build a local two-operator SSB QSO from TTS lines.

The QSO is an original test script; audio is local-only and gitignored.
Second operator is pitch-shifted from the same TTS voice for a distinct sound.

Usage:
  python tools/build_qso.py
"""

from __future__ import annotations

import argparse
import io
import json
import subprocess
import sys
import urllib.request
import wave
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
OUT_DIR = ROOT / "local_assets" / "audio" / "ssb"
MANIFEST = ROOT / "local_assets" / "content" / "manifest.tsv"
ENDPOINT = "http://127.0.0.1:3900/v1/audio/speech"
TITLE = "BG1ABC × BY4RSA 测试通联（本地 TTS）"

LINES = [
    ("A", "CQ CQ CQ，这里是 BG1ABC，Bravo Golf One Alpha Bravo Charlie，呼叫并等待。"),
    ("B", "BG1ABC，这里是 BY4RSA，Bravo Yankee Four Romeo Sierra Alpha，收到你的信号，五九。"),
    ("A", "收到，五九。我在北京，使用倒 V 天线，功率一百瓦。"),
    ("B", "我在上海，使用偶极天线，功率五十瓦。今天二十米波段传播不错。"),
    ("A", "是的，白天很稳定。我的设备是自制短波电台，接收带宽两万四千赫兹。"),
    ("B", "明白。我这边天气晴朗，温度十二度，风力三级。"),
    ("A", "北京今晚有轻雾，温度五度。请注意保暖。"),
    ("B", "谢谢。时间不早了，我们下次再通联。七十三，BG1ABC。"),
    ("A", "七十三，BY4RSA，再见。"),
]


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


def wav_parts(data: bytes) -> tuple[int, int, bytes]:
    with wave.open(io.BytesIO(data), "rb") as handle:
        return handle.getframerate(), handle.getnchannels(), handle.readframes(handle.getnframes())


def main() -> int:
    if hasattr(sys.stdout, "reconfigure"):
        sys.stdout.reconfigure(encoding="utf-8", errors="replace")
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--voice", default="alloy")
    parser.add_argument("--steps", type=int, default=8)
    parser.add_argument("--title", default=TITLE)
    parser.add_argument("--name", default="qso_bg1abc")
    args = parser.parse_args()
    OUT_DIR.mkdir(parents=True, exist_ok=True)
    work = OUT_DIR / "qso_parts"
    work.mkdir(exist_ok=True)
    print(f"generating {len(LINES)} lines with voice={args.voice}")
    rate = None
    channels = None
    frames: list[bytes] = []
    for index, (speaker, text) in enumerate(LINES, 1):
        chunk = post_tts(text, args.voice, args.steps)
        src_rate, src_channels, pcm = wav_parts(chunk)
        if rate is None:
            rate, channels = src_rate, src_channels
        if (src_rate, src_channels) != (rate, channels):
            print("TTS returned inconsistent formats", file=sys.stderr)
            return 1
        part = work / f"line_{index:02d}.wav"
        with wave.open(str(part), "wb") as handle:
            handle.setnchannels(channels)
            handle.setsampwidth(2)
            handle.setframerate(rate)
            handle.writeframes(pcm)
        if speaker == "B":
            shifted = work / f"line_{index:02d}_b.wav"
            # Lower pitch ~8% and restore timing/rate; local two-op differentiation.
            result = subprocess.run(
                [
                    "ffmpeg",
                    "-hide_banner",
                    "-loglevel",
                    "error",
                    "-y",
                    "-i",
                    str(part),
                    "-af",
                    f"asetrate={rate * 0.92:.0f},aresample={rate},atempo={1 / 0.92:.4f}",
                    str(shifted),
                ],
                capture_output=True,
                text=True,
                check=False,
            )
            if result.returncode != 0:
                print(result.stderr.strip()[:300], file=sys.stderr)
                return 1
            part = shifted
        with wave.open(str(part), "rb") as handle:
            frames.append(handle.readframes(handle.getnframes()))
        print(f"  {index}/{len(LINES)}  {speaker}  {part.name}")
    silence = b"\x00" * int(rate * channels * 2 * 0.45)
    combined = silence.join(frames)
    raw = OUT_DIR / f"{args.name}.wav"
    with wave.open(str(raw), "wb") as handle:
        handle.setnchannels(channels)
        handle.setsampwidth(2)
        handle.setframerate(rate)
        handle.writeframes(combined)
    target = OUT_DIR / f"{args.name}.pcm"
    result = subprocess.run(
        [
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
            "highpass=f=250,lowpass=f=2800,"
            "acompressor=threshold=-20dB:ratio=4:attack=3:release=80,"
            "loudnorm=I=-20:TP=-2",
            "-f",
            "s16le",
            str(target),
        ],
        capture_output=True,
        text=True,
        check=False,
    )
    if result.returncode != 0:
        print(result.stderr.strip()[:300], file=sys.stderr)
        return 1
    target.with_suffix(".title").write_text(args.title + "\n", encoding="utf-8")
    duration = target.stat().st_size / (12_000 * 2)
    print(f"built {target} ({duration:.1f}s)")
    if MANIFEST.parent.exists():
        with MANIFEST.open("a", encoding="utf-8", newline="\n") as handle:
            handle.write(
                f"qso_0001|qso|{args.title}|{duration:.2f}|local_tts|local-only|"
                f"local_assets/audio/ssb/{args.name}.pcm\n"
            )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
