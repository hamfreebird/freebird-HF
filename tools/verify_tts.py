"""Verify VoiceStudio TTS over MCP: list voices, synthesize a short Chinese line.

Writes the generated clip to assets/test_tts/ and prints metadata (no base64).
"""

from __future__ import annotations

import base64
import json
import re
import sys
import time
from pathlib import Path

sys.path.insert(0, str(Path(__file__).parent))
from mcp_client import VoiceStudioMCP  # noqa: E402

OUT = Path(__file__).resolve().parents[1] / "assets" / "test_tts"
OUT.mkdir(parents=True, exist_ok=True)

LINE = "这里是北京，中央人民广播电台。现在播报新闻：今日华北地区晴，气温三到十二摄氏度。"


def tool_payload(result: dict):
    """Unwrap FastMCP's content/structuredContent envelope."""
    structured = result.get("structuredContent")
    if isinstance(structured, dict):
        if "result" in structured:
            raw = structured["result"]
            if isinstance(raw, str):
                try:
                    return json.loads(raw)
                except json.JSONDecodeError:
                    return raw
            return raw
        return structured
    for item in result.get("content", []):
        if item.get("type") == "text":
            try:
                return json.loads(item["text"])
            except json.JSONDecodeError:
                return item["text"]
    return result


def redact(obj, depth=0):
    if isinstance(obj, dict):
        return {k: (f"<str {len(v)} chars>" if isinstance(v, str) and len(v) > 300 else redact(v, depth + 1)) for k, v in obj.items()}
    if isinstance(obj, list):
        return [redact(v, depth + 1) for v in obj[:8]]
    return obj


def extract_audio(result: dict):
    """Return (bytes, ext) or (None, path/url) if the tool returned a location."""
    payload = result
    # Search for base64 blobs or file paths in the whole envelope.
    found: list[str] = []

    def walk(node):
        if isinstance(node, dict):
            for key, value in node.items():
                if key in ("data", "audio_base64", "audio", "b64") and isinstance(value, str) and len(value) > 200:
                    found.append(value)
                elif key in ("path", "file", "audio_path", "url", "output_path") and isinstance(value, str):
                    found.append(value)
                else:
                    walk(value)
        elif isinstance(node, list):
            for value in node:
                walk(value)

    walk(payload)
    for c in found:
        if c.startswith("data:audio"):
            header, _, b64 = c.partition(",")
            return base64.b64decode(b64), ("wav" if "wav" in header else "mp3")
        if len(c) > 400 and re.fullmatch(r"[A-Za-z0-9+/=\s]+", c[:200]):
            try:
                return base64.b64decode(c), "wav"
            except Exception:
                pass
        if c.startswith("http") or c.lower().endswith((".wav", ".mp3", ".ogg", ".flac")):
            return None, c
    return None, None


def save_payload(result: dict) -> int:
    """The MCP tool returns base64 audio in a text content block."""
    raw = result.get("structuredContent", {}).get("result")
    if raw is None:
        for item in result.get("content", []):
            if item.get("type") == "text":
                raw = item["text"]
                break
    if not isinstance(raw, str):
        print("UNEXPECTED PAYLOAD:", type(raw))
        return 2
    try:
        parsed = json.loads(raw)
        if isinstance(parsed, dict):
            print(
                "PAYLOAD:",
                {k: parsed.get(k) for k in ("audio_id", "generation_time_s", "audio_duration_s", "format", "output_mode")},
            )
        raw = (
            parsed.get("wav_base64")
            or parsed.get("audio_base64")
            or parsed.get("data")
            or parsed.get("audio")
            or raw
        )
    except json.JSONDecodeError:
        pass
    data = base64.b64decode(raw)
    out = OUT / f"tts_mcp_{int(time.time())}.wav"
    out.write_bytes(data)
    print(f"WROTE {out} ({len(data)} bytes)")
    return 0


def main() -> int:
    sys.stdout.reconfigure(encoding="utf-8", errors="replace")
    with VoiceStudioMCP(timeout=900) as mcp:
        health = tool_payload(mcp.call_tool("check_health"))
        print("HEALTH:", json.dumps(health, ensure_ascii=False)[:300])

        voices = tool_payload(mcp.call_tool("list_voices"))
        if isinstance(voices, dict):
            voices = voices.get("voices", [])
        print(f"VOICES: {len(voices)} profiles")
        for v in voices:
            print(f"  - {v.get('id')} {v.get('name')} lang={v.get('language')} kind={v.get('kind')}")

        chinese = [v for v in voices if str(v.get("language", "")).lower() in ("chinese", "zh", "auto") and str(v.get("name", "")).startswith("~")]
        chosen = chinese[0] if chinese else (voices[0] if voices else None)
        print("CHOSEN:", chosen.get("id"), chosen.get("name"))

        args = {"text": LINE, "language": "Chinese", "format": "wav"}
        if chosen:
            args["profile_id"] = chosen["id"]

        started = time.monotonic()
        try:
            result = mcp.call_tool("generate_speech", args)
        except Exception as exc:  # noqa: BLE001
            print("GENERATE FAILED:", str(exc)[:800])
            try:
                errs = tool_payload(mcp.call_tool("check_health"))
                print("HEALTH AFTER:", json.dumps(errs, ensure_ascii=False)[:300])
            except Exception:
                pass
            raise
        elapsed = time.monotonic() - started
        print(f"GENERATE OK in {elapsed:.1f}s")
        print("RESULT:", json.dumps(redact(result), ensure_ascii=False)[:800])

        return save_payload(result)


if __name__ == "__main__":
    raise SystemExit(main())

