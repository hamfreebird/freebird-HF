"""Content-source probe: music inventory + news feed reachability.

Verification artifact for the design phase. Produces docs/content_report.json
and a human-readable summary.

  python tools/probe_content.py
"""

from __future__ import annotations

import concurrent.futures as futures
import json
import re
import subprocess
import sys
import urllib.error
import urllib.request
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
MUSIC = ROOT / "assets" / "musics"
OUT = ROOT / "docs" / "content_report.json"

NEWS_SOURCES = {
    "cnr_yphf_list": "https://china.cnr.cn/news/yphf/",
    "chinanews_scroll": "https://www.chinanews.com.cn/rss/scroll-news.xml",
    "chinanews_china": "https://www.chinanews.com.cn/rss/china.xml",
    "chinanews_world": "https://www.chinanews.com.cn/rss/world.xml",
    "chinanews_finance": "https://www.chinanews.com.cn/rss/finance.xml",
    "chinanews_sports": "https://www.chinanews.com.cn/rss/sports.xml",
    "chinanews_tech": "https://www.chinanews.com.cn/rss/tech.xml",
    "chinanews_ent": "https://www.chinanews.com.cn/rss/entertainment.xml",
    "chinanews_health": "https://www.chinanews.com.cn/rss/health.xml",
    "ithome": "https://www.ithome.com/rss/",
    "36kr": "https://36kr.com/feed",
    "bbc_zhongwen": "https://feeds.bbci.co.uk/zhongwen/simp/rss.xml",
    "zaobao": "https://www.zaobao.com.sg/rss.xml",
    "wttr_beijing": "https://wttr.in/Beijing?format=j1",
}

HEADERS = {
    "User-Agent": "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/126 Safari/537.36",
    "Accept-Language": "zh-CN,zh;q=0.9,en;q=0.6",
}


def decode(raw: bytes, content_type: str) -> str:
    charset = None
    m = re.search(r"charset=([\w-]+)", content_type or "", re.I)
    if m:
        charset = m.group(1)
    if not charset:
        m = re.search(rb'charset=["\']?([\w-]+)', raw[:4000], re.I)
        if m:
            charset = m.group(1).decode("ascii", "ignore")
    for enc in filter(None, [charset, "utf-8", "gb18030"]):
        try:
            return raw.decode(enc, errors="strict")
        except (LookupError, UnicodeDecodeError):
            continue
    return raw.decode("gb18030", errors="replace")


def probe_news(name: str, url: str) -> dict:
    req = urllib.request.Request(url, headers=HEADERS)
    try:
        with urllib.request.urlopen(req, timeout=15) as resp:
            raw = resp.read()
            ct = resp.headers.get("Content-Type", "")
            text = decode(raw, ct)
            status = resp.status
    except Exception as exc:  # noqa: BLE001
        return {"name": name, "url": url, "ok": False, "error": str(exc)[:200]}

    titles = re.findall(r"(?is)<title[^>]*>(.*?)</title>", text)
    titles = [re.sub(r"<!\[CDATA\[|\]\]>", "", t).strip() for t in titles]
    items = re.findall(r"(?is)<item[^>]*>", text)
    links = re.findall(r"(?is)<link[^>]*>(.*?)</link>", text)
    return {
        "name": name,
        "url": url,
        "ok": 200 <= status < 400,
        "status": status,
        "bytes": len(raw),
        "items": len(items),
        "title_sample": titles[:5],
        "link_sample": [l.strip() for l in links[:3]],
    }


def probe_music_file(path: Path) -> dict:
    try:
        out = subprocess.run(
            [
                "ffprobe", "-v", "error", "-select_streams", "a:0",
                "-show_entries", "stream=codec_name,sample_rate,channels",
                "-show_entries", "format=duration,bit_rate,size",
                "-of", "json", str(path),
            ],
            capture_output=True, text=True, timeout=30,
        )
        data = json.loads(out.stdout or "{}")
        stream = (data.get("streams") or [{}])[0]
        fmt = data.get("format") or {}
        return {
            "file": path.name,
            "ok": True,
            "codec": stream.get("codec_name"),
            "sample_rate": int(stream.get("sample_rate") or 0),
            "channels": int(stream.get("channels") or 0),
            "duration": float(fmt.get("duration") or 0),
            "bytes": int(fmt.get("size") or path.stat().st_size),
        }
    except Exception as exc:  # noqa: BLE001
        return {"file": path.name, "ok": False, "error": str(exc)[:200]}


def main() -> int:
    files = sorted([p for p in MUSIC.iterdir() if p.suffix.lower() in (".mp3", ".ogg", ".wav", ".flac", ".m4a")])
    print(f"music files: {len(files)}")
    with futures.ThreadPoolExecutor(max_workers=12) as pool:
        music = list(pool.map(probe_music_file, files))
    good = [m for m in music if m.get("ok")]
    total_dur = sum(m["duration"] for m in good)
    total_bytes = sum(m["bytes"] for m in good)
    print(f"decodable: {len(good)}/{len(music)}  duration: {total_dur/3600:.1f} h  size: {total_bytes/2**30:.2f} GiB")
    rates = sorted({m["sample_rate"] for m in good})
    print(f"sample rates: {rates}")
    print(f"codecs: {sorted({m['codec'] for m in good})}")
    print(f"channels: {sorted({m['channels'] for m in good})}")

    print("\nnews sources:")
    with futures.ThreadPoolExecutor(max_workers=8) as pool:
        news = list(pool.map(lambda kv: probe_news(*kv), NEWS_SOURCES.items()))
    for n in news:
        if n.get("ok"):
            print(f"  OK   {n['name']:<18} items={n.get('items',0):<4} bytes={n.get('bytes',0):<8} title={n['title_sample'][:1]}")
        else:
            print(f"  FAIL {n['name']:<18} {n.get('error','')[:120]}")

    OUT.parent.mkdir(exist_ok=True)
    OUT.write_text(
        json.dumps(
            {
                "music": {"count": len(music), "decodable": len(good), "total_seconds": round(total_dur, 1), "total_bytes": total_bytes, "files": music},
                "news": news,
            },
            ensure_ascii=False,
            indent=1,
        ),
        encoding="utf-8",
    )
    print(f"\nreport -> {OUT}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
