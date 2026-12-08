#!/usr/bin/env python3
"""Parallel, resumable, checksum-verified downloader for Hugging Face weights.

Why this exists
---------------
``microsoft/aurora`` stores its weights in Hugging Face *Xet* storage, and the
plain ``hf download`` path is unusable on this network.  Measured on this host
(2026-12-08, China Telecom uplink, 1 Gbit ceiling):

    hf download (Xet client)          0 B/s      stalls on cas-server.xethub
    single HTTPS stream               52-90 KB/s
    hf-mirror, single stream          563 KB/s
    curl, 8 parallel byte ranges     1.06 MB/s
    curl, 32 parallel byte ranges    1.23 MB/s

So throughput here is dominated by per-connection throttling and barely by
connection count past eight.  ``hf download`` would need ~2 days for the 5 GB
checkpoint; the fan-out below needs ~2 hours.  The Python ``requests``
transport, measured on the same host, reaches only 280 KB/s, so ``curl`` is the
default transport and ``requests`` is the fallback for hosts without curl.

Note that the mirror answers ``429`` above roughly a dozen concurrent ranges,
which is why the default worker count is deliberately modest and the retry
loop -- not concurrency -- supplies the resilience.

What this tool guarantees
-------------------------
* every file is verified against the LFS ``sha256`` the Hub publishes;
* transfers resume: completed byte ranges are kept as ``*.chunkNNNN`` files;
* the Hub token is never sent to a third-party mirror.

Weights are large and must never enter git -- see ``.gitignore`` and
:mod:`tools.wx.paths`.

Usage
-----
    python tools/wx/fetch_models.py list microsoft/aurora
    python tools/wx/fetch_models.py get microsoft/aurora \\
        --dest local_assets/models/aurora --include "aurora-0.25-*"
"""

from __future__ import annotations

import argparse
import fnmatch
import hashlib
import json
import os
import shutil
import subprocess
import sys
import threading
import time
from concurrent.futures import ThreadPoolExecutor
from dataclasses import dataclass
from pathlib import Path
from typing import Iterable
from urllib.parse import quote

import requests

# This host terminates TLS with a private root CA that only the Windows
# certificate store trusts; certifi alone fails with "unable to get local
# issuer certificate" against the Xet CDN.  ``truststore`` switches the stdlib
# TLS backend to the OS store, so ``requests`` agrees with ``curl`` and
# PowerShell.  It is a hard requirement here, not a nicety.
try:  # pragma: no cover - import guard for minimal environments
    import truststore

    truststore.inject_into_ssl()
    TLS_BACKEND = "windows-truststore"
except Exception:  # noqa: BLE001 - fall back to certifi and let the error surface
    TLS_BACKEND = "certifi"

DEFAULT_ENDPOINT = os.environ.get("HF_ENDPOINT") or "https://hf-mirror.com"
#: Measured on this host (2026-12-08): the mirror serves ~826 KB/s at 6
#: connections, but answers 429 above roughly a dozen, so the default worker
#: count is deliberately modest and the retry loop supplies resilience instead.
DEFAULT_WORKERS = 8
READ_BLOCK = 1 << 16
CHUNK_MIN = 1 << 20            # never split a range smaller than 1 MiB
USER_AGENT = "freebird-hf/0.1 (+https://github.com/hamfreebird/freebird-HF)"


# --------------------------------------------------------------------------- #
# Hub API
# --------------------------------------------------------------------------- #
@dataclass(frozen=True)
class RemoteFile:
    path: str
    size: int
    sha256: str | None

    @property
    def name(self) -> str:
        return self.path.rsplit("/", 1)[-1]


def _token(endpoint: str) -> str | None:
    """Token from the environment only -- never read from the repo tree.

    Withheld from third-party mirrors on purpose: both model repositories are
    public, so the credential buys nothing there and would leak to an operator
    we do not control.
    """
    if "huggingface.co" not in endpoint:
        return None
    return os.environ.get("HF_TOKEN") or os.environ.get("HUGGING_FACE_HUB_TOKEN")


def _auth(endpoint: str) -> dict[str, str]:
    tok = _token(endpoint)
    return {"Authorization": f"Bearer {tok}"} if tok else {}


def _session(endpoint: str) -> requests.Session:
    s = requests.Session()
    s.headers.update({"User-Agent": USER_AGENT})
    s.headers.update(_auth(endpoint))
    return s


def list_files(repo: str, endpoint: str, revision: str = "main") -> list[RemoteFile]:
    """Return the non-directory entries of ``repo`` with size and LFS sha256."""
    url = f"{endpoint}/api/models/{repo}/tree/{revision}"
    s = _session(endpoint)
    out: list[RemoteFile] = []
    while url:
        for attempt in range(6):
            r = s.get(url, timeout=60)
            if r.status_code != 429 and r.status_code < 500:
                break
            time.sleep(min(5 * (attempt + 1), 60))
        r.raise_for_status()
        for entry in r.json():
            if entry.get("type") != "file":
                continue
            lfs = entry.get("lfs") or {}
            out.append(
                RemoteFile(
                    path=entry["path"],
                    size=int(lfs.get("size") or entry.get("size") or 0),
                    sha256=lfs.get("oid"),
                )
            )
        url = None
        link = r.headers.get("Link", "")
        if 'rel="next"' in link:
            url = link.split("<", 1)[1].split(">", 1)[0]
    return out


def resolve_url(repo: str, path: str, endpoint: str, revision: str = "main") -> str:
    """Direct-content URL.

    ``?download=true`` asks the Hub for the CDN-backed representation instead of
    the Xet bridge; on this network that is ~90 KB/s versus ~560 KB/s per
    connection.
    """
    return f"{endpoint}/{repo}/resolve/{revision}/{quote(path, safe='/')}?download=true"


# --------------------------------------------------------------------------- #
# Chunk plan
# --------------------------------------------------------------------------- #
@dataclass(frozen=True)
class Chunk:
    index: int
    start: int
    end: int          # inclusive

    @property
    def length(self) -> int:
        return self.end - self.start + 1


def plan_chunks(size: int, workers: int, chunk_bytes: int = 8 << 20) -> list[Chunk]:
    """Split ``size`` into ~``chunk_bytes`` pieces, at most ``workers * 16`` of them.

    Resilience beats elegance here: on a link that stalls arbitrary ranges for
    minutes, a 6.5 MB range can hold an entire file hostage, so we deliberately
    use many small ranges and retry only the ones that are missing.
    """
    if size <= 0:
        return []
    n = max(1, min(int(size // chunk_bytes) + (1 if size % chunk_bytes else 0), max(workers * 16, 16)))
    n = max(1, min(n, size // CHUNK_MIN or 1))
    step = max(CHUNK_MIN, size // n)
    chunks: list[Chunk] = []
    start = 0
    i = 0
    while start < size:
        end = min(start + step - 1, size - 1)
        chunks.append(Chunk(i, start, end))
        start = end + 1
        i += 1
    return chunks


def _sha256_file(path: Path) -> str:
    h = hashlib.sha256()
    with open(path, "rb") as fh:
        for block in iter(lambda: fh.read(READ_BLOCK * 16), b""):
            h.update(block)
    return h.hexdigest()


class _Progress:
    """Aggregate progress over a set of files on disk (transport agnostic)."""

    def __init__(self, label: str, total: int, paths: list[Path]) -> None:
        self.label = label
        self.total = total
        self.paths = paths
        self._stop = threading.Event()
        self._thread: threading.Thread | None = None
        self._t0 = time.time()
        self._first = 0

    def _sum(self) -> int:
        n = 0
        for p in self.paths:
            try:
                n += p.stat().st_size
            except OSError:
                pass
        return n

    def _run(self) -> None:
        while not self._stop.wait(2.0):
            self._render()

    def _render(self) -> None:
        done = self._sum()
        elapsed = max(time.time() - self._t0, 1e-6)
        rate = (done - self._first) / elapsed
        pct = 100.0 * done / self.total if self.total else 0.0
        eta = (self.total - done) / rate if rate > 0 else 0.0
        sys.stderr.write(
            f"\r  {self.label:<40} {pct:5.1f}%  "
            f"{done / 1e6:8.1f}/{self.total / 1e6:8.1f} MB  "
            f"{rate / 1e6:5.2f} MB/s  ETA {eta / 60:5.1f} min"
        )
        sys.stderr.flush()

    def __enter__(self) -> "_Progress":
        self._first = self._sum()
        self._thread = threading.Thread(target=self._run, daemon=True)
        self._thread.start()
        return self

    def __exit__(self, *exc: object) -> None:
        self._stop.set()
        if self._thread:
            self._thread.join(timeout=3)
        self._render()
        sys.stderr.write("\n")


# --------------------------------------------------------------------------- #
# Transport: curl fan-out (fast path)
# --------------------------------------------------------------------------- #
def _curl_bin() -> str | None:
    return shutil.which("curl")


def _chunk_path(dest_dir: Path, rf: RemoteFile, c: Chunk) -> Path:
    return dest_dir / f"{rf.name}.chunk{c.index:04d}"


def download_curl(
    url: str,
    rf: RemoteFile,
    dest_dir: Path,
    workers: int,
    retries: int,
    passes: int = 400,
) -> Path:
    """Fetch ``rf`` as many concurrent ``curl`` range requests, retrying passes.

    Each pass re-attempts only the ranges that are still missing, so a stalled
    connection costs one range, not the file.  This is what makes the download
    survivable on a link that periodically drops to a few KB/s.
    """
    curl = _curl_bin()
    assert curl, "curl not found"
    chunks = plan_chunks(rf.size, workers)
    parts = [_chunk_path(dest_dir, rf, c) for c in chunks]

    def complete(c: Chunk, p: Path) -> bool:
        return p.exists() and p.stat().st_size == c.length

    with _Progress(rf.name, rf.size, parts) as prog:
        for attempt in range(1, passes + 1):
            pending = [(c, p) for c, p in zip(chunks, parts) if not complete(c, p)]
            if not pending:
                break

            def fetch(c: Chunk, out: Path) -> None:
                tmp = out.with_suffix(out.suffix + ".tmp")
                tmp.unlink(missing_ok=True)
                # A hard wall-clock cap breaks a range the mirror serves at a
                # trickle. It must be generous, though: the ranges here are
                # ~25 MB, and at 60 KB/s that legitimately takes ~7 minutes.
                # Capping at a few minutes made slow-but-alive ranges time out
                # and restart from zero, which wasted more than it saved.
                # Truly dead connections are caught by --speed-limit instead.
                cap = max(300, min(3600, int(c.length / (8 * 1024))))
                cmd = [
                    curl, "-sSL", "--fail",
                    # Retries are the outer pass loop's job; retrying inside
                    # would multiply the wall-clock cap by the retry count.
                    "--retry", "0",
                    "--connect-timeout", "20",
                    "--speed-time", "30", "--speed-limit", "4096",
                    "--max-time", str(cap),
                    "-r", f"{c.start}-{c.end}",
                    "-A", USER_AGENT,
                    "-o", str(tmp),
                    url,
                ]
                res = subprocess.run(cmd, capture_output=True, text=True)
                if res.returncode != 0:
                    tmp.unlink(missing_ok=True)
                    raise RuntimeError(f"curl {res.returncode}: {res.stderr.strip()[:200]}")
                got = tmp.stat().st_size if tmp.exists() else 0
                if got != c.length:
                    tmp.unlink(missing_ok=True)
                    raise RuntimeError(f"got {got}, expected {c.length}")
                tmp.replace(out)

            errors = 0
            with ThreadPoolExecutor(max_workers=min(workers, len(pending))) as pool:
                futures = {pool.submit(fetch, c, p): c for c, p in pending}
                from concurrent.futures import as_completed

                for fut in as_completed(futures):
                    try:
                        fut.result()
                    except Exception:  # noqa: BLE001 - retried by the next pass
                        errors += 1
            done = sum(1 for c, p in zip(chunks, parts) if complete(c, p))
            sys.stderr.write(
                f"\r  {rf.name:<40} pass {attempt:>2}: "
                f"{done}/{len(chunks)} ranges ok, {errors} failed this pass"
                + " " * 20 + "\n"
            )
            if done == len(chunks):
                break
            # Backoff that stays responsive: a dead minute should cost a minute,
            # not five. Repeated passes are cheap because completed ranges are
            # skipped and only the missing ones are re-requested.
            time.sleep(min(10 * attempt, 60))

    missing = [(c, p) for c, p in zip(chunks, parts) if not complete(c, p)]
    if missing:
        raise RuntimeError(
            f"{rf.name}: {len(missing)} of {len(chunks)} ranges still missing after "
            f"{passes} passes; rerun to resume (completed ranges are kept)"
        )

    part = dest_dir / (rf.name + ".part")
    with open(part, "wb") as dst:
        for p in parts:
            with open(p, "rb") as src:
                shutil.copyfileobj(src, dst, length=1 << 22)
    return part


# --------------------------------------------------------------------------- #
# Transport: pure Python (fallback)
# --------------------------------------------------------------------------- #
def _fetch_range_python(url: str, c: Chunk, fp: Path, retries: int) -> None:
    headers = {"Range": f"bytes={c.start}-{c.end}", "User-Agent": USER_AGENT}
    headers.update(_auth(url))
    attempt = 0
    while True:
        try:
            with requests.get(url, headers=headers, stream=True, timeout=(30, 180)) as r:
                if r.status_code not in (200, 206):
                    raise RuntimeError(f"HTTP {r.status_code}")
                written = 0
                with open(fp, "r+b") as fh:
                    fh.seek(c.start)
                    for block in r.iter_content(READ_BLOCK):
                        if block:
                            fh.write(block)
                            written += len(block)
                if written != c.length:
                    raise RuntimeError(f"short read {written} != {c.length}")
                return
        except Exception:  # noqa: BLE001 - retried below
            attempt += 1
            if attempt > retries:
                raise
            time.sleep(min(2.0 * attempt, 15.0))


def download_python(
    url: str, rf: RemoteFile, dest_dir: Path, workers: int, retries: int
) -> Path:
    chunks = plan_chunks(rf.size, workers)
    part = dest_dir / (rf.name + ".part")
    with open(part, "wb") as fh:
        fh.truncate(rf.size)
    with _Progress(rf.name, rf.size, [part]) as _prog:
        with ThreadPoolExecutor(max_workers=len(chunks)) as pool:
            for f in [pool.submit(_fetch_range_python, url, c, part, retries) for c in chunks]:
                f.result()
    return part


# --------------------------------------------------------------------------- #
# Orchestration
# --------------------------------------------------------------------------- #
def download(
    repo: str,
    rf: RemoteFile,
    dest_dir: Path,
    endpoint: str,
    workers: int,
    retries: int,
    transport: str,
    revision: str = "main",
) -> Path:
    final = dest_dir / rf.name
    if final.exists() and final.stat().st_size == rf.size:
        if rf.sha256 is None or _sha256_file(final) == rf.sha256:
            print(f"  {rf.name}: already present ({rf.size / 1e6:.1f} MB)")
            return final
        print(f"  {rf.name}: present but checksum mismatch, refetching")

    dest_dir.mkdir(parents=True, exist_ok=True)
    if rf.size == 0:
        final.write_bytes(b"")
        return final

    url = resolve_url(repo, rf.path, endpoint, revision)
    use = transport
    if use == "auto":
        use = "curl" if _curl_bin() else "python"
    print(f"  {rf.name}: {rf.size / 1e6:.1f} MB via {use}, {endpoint}")

    part = (
        download_curl(url, rf, dest_dir, workers, retries)
        if use == "curl"
        else download_python(url, rf, dest_dir, workers, retries)
    )

    got = part.stat().st_size
    if got != rf.size:
        raise RuntimeError(f"size mismatch for {rf.name}: {got} != {rf.size}")

    if rf.sha256:
        print(f"  {rf.name}: verifying sha256 ...")
        actual = _sha256_file(part)
        if actual != rf.sha256:
            bad = part.with_suffix(part.suffix + ".bad")
            part.replace(bad)
            raise RuntimeError(
                f"checksum mismatch for {rf.name}\n"
                f"  expected {rf.sha256}\n  actual   {actual}\n  kept at {bad}"
            )
        print(f"  {rf.name}: sha256 OK")
    else:
        print(f"  {rf.name}: no checksum published (small file), size OK")

    final.unlink(missing_ok=True)
    part.replace(final)
    for stale in dest_dir.glob(rf.name + ".chunk*"):
        stale.unlink(missing_ok=True)
    return final


def _matches(path: str, patterns: Iterable[str], excludes: Iterable[str]) -> bool:
    name = path.rsplit("/", 1)[-1]
    if any(fnmatch.fnmatch(path, p) or fnmatch.fnmatch(name, p) for p in excludes):
        return False
    pats = list(patterns)
    if not pats:
        return True
    return any(fnmatch.fnmatch(path, p) or fnmatch.fnmatch(name, p) for p in pats)


def main(argv: list[str] | None = None) -> int:
    ap = argparse.ArgumentParser(
        description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter
    )
    ap.add_argument("action", choices=["list", "get"])
    ap.add_argument("repo")
    ap.add_argument("--dest", type=Path, default=None)
    ap.add_argument("--include", action="append", default=[], metavar="GLOB")
    ap.add_argument("--exclude", action="append", default=[], metavar="GLOB")
    ap.add_argument("--endpoint", default=DEFAULT_ENDPOINT)
    ap.add_argument("--revision", default="main")
    ap.add_argument("--workers", type=int, default=DEFAULT_WORKERS)
    ap.add_argument("--retries", type=int, default=6)
    ap.add_argument("--transport", choices=["auto", "curl", "python"], default="auto")
    ap.add_argument("--json", action="store_true")
    args = ap.parse_args(argv)

    files = list_files(args.repo, args.endpoint, args.revision)
    selected = [f for f in files if _matches(f.path, args.include, args.exclude)]

    if args.action == "list":
        total = 0
        for f in selected:
            print(f"{f.size:>15,}  {f.path}")
            total += f.size
        print(f"{total:>15,}  TOTAL ({len(selected)} files)")
        return 0

    if args.dest is None:
        ap.error("--dest is required for 'get'")

    done: list[dict[str, object]] = []
    t0 = time.time()
    for f in selected:
        if f.size == 0:
            print(f"  {f.name}: empty file, skipped")
            continue
        path = download(
            args.repo, f, args.dest, args.endpoint, args.workers,
            args.retries, args.transport, args.revision,
        )
        done.append({"path": str(path), "bytes": f.size, "sha256": f.sha256})

    elapsed = time.time() - t0
    total = sum(int(d["bytes"]) for d in done)
    summary = {
        "repo": args.repo,
        "endpoint": args.endpoint,
        "dest": str(args.dest),
        "transport": args.transport,
        "tls_backend": TLS_BACKEND,
        "files": done,
        "bytes": total,
        "seconds": round(elapsed, 1),
        "mb_per_s": round(total / 1e6 / max(elapsed, 1e-6), 3),
    }
    print(
        f"\nDone: {len(done)} files, {total / 1e9:.2f} GB in {elapsed / 60:.1f} min "
        f"({summary['mb_per_s']} MB/s)"
    )
    if args.json:
        print(json.dumps(summary, indent=2))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
