#!/usr/bin/env python3
"""Run Microsoft Aurora locally and export compact forecast fields.

This is the project-side runner for ``microsoft/aurora`` (the checkpoint repo is
25.8 GB; we fetch only the pieces we need -- see ``tools/wx/fetch_models.py``).

It is deliberately thin: Aurora's own ``rollout`` owns normalisation, the
rollout input clipping and the auto-regressive window, so the only jobs here
are picking the right checkpoint for the hardware we have, printing something
you can check, and writing small NetCDF slices instead of 200 MB/step dumps.

Hardware note
-------------
This host has an Intel Arc A750 and **no CUDA device**.  Aurora's ``forward``
selects ``torch.autocast(device_type=...)`` from CUDA -> XPU -> CPU, so a
CPU run is a supported path, just a slow one.  The 0.25 degree grid is
721x1440 x 13 levels, so a single 6-hour step is a multi-minute CPU job and we
default to one step.  ``--model small`` uses the 451 MB debugging checkpoint,
which is the only sensible way to smoke-test the toolchain; ``--model
finetuned`` is the real 1.3 B-parameter model.

Exactly what was run is written to ``manifest.json`` next to the output so the
docs can quote machine-checked numbers instead of recollection.
"""

from __future__ import annotations

import argparse
import json
import pickle
import platform
import sys
import time
from pathlib import Path
from typing import Iterable

import numpy as np
import torch
import xarray as xr

from aurora import Batch, rollout
from aurora.batch import Metadata
from aurora.model.aurora import Aurora, AuroraPretrained, AuroraSmallPretrained

REPO_ROOT = Path(__file__).resolve().parents[2]
DEFAULT_MODELS = REPO_ROOT / "local_assets" / "models"

#: Aurora's default variable sets, used to classify the names found in a
#: checkpoint.  The debug checkpoint published next to the sample fixture is
#: built for a 400x800 / 7-level / no-static-vars grid, so the model cannot be
#: constructed from class defaults -- it has to match the weights.
KNOWN_SURF = ("2t", "10u", "10v", "msl", "t2m", "u10m", "v10m")
KNOWN_STATIC = ("lsm", "z", "slt")

#: Surface fields worth keeping for a monthly world slice: they drive the
#: game's weather -> society responses (heat stress, wind, sea level pressure).
KEEP_SURF = ("2t", "10u", "10v", "msl")
#: A thin vertical sample: 500 hPa height for synoptic pattern, 850 hPa
#: temperature/humidity for the low-level jet and moisture transport.
KEEP_ATMOS = (("z", 500), ("t", 850), ("q", 850))


def _peak_rss_mb() -> float | None:
    """Peak working set of this process, in MiB (Windows only).

    ``GetProcessMemoryInfo`` rejects the ``GetCurrentProcess()`` pseudo-handle
    (it returns 0), so open a real handle with query rights first.
    """
    if platform.system() != "Windows":
        return None
    import ctypes
    from ctypes import wintypes

    class PROCESS_MEMORY_COUNTERS_EX(ctypes.Structure):
        _fields_ = [
            ("cb", wintypes.DWORD),
            ("PageFaultCount", wintypes.DWORD),
            ("PeakWorkingSetSize", ctypes.c_size_t),
            ("WorkingSetSize", ctypes.c_size_t),
            ("QuotaPeakPagedPoolUsage", ctypes.c_size_t),
            ("QuotaPagedPoolUsage", ctypes.c_size_t),
            ("QuotaPeakNonPagedPoolUsage", ctypes.c_size_t),
            ("QuotaNonPagedPoolUsage", ctypes.c_size_t),
            ("PagefileUsage", ctypes.c_size_t),
            ("PeakPagefileUsage", ctypes.c_size_t),
            ("PrivateUsage", ctypes.c_size_t),
        ]

    PROCESS_QUERY_INFORMATION, PROCESS_VM_READ = 0x0400, 0x0010
    k32 = ctypes.WinDLL("kernel32", use_last_error=True)
    psapi = ctypes.WinDLL("psapi", use_last_error=True)
    handle = k32.OpenProcess(
        PROCESS_QUERY_INFORMATION | PROCESS_VM_READ, False, k32.GetCurrentProcessId()
    )
    if not handle:
        return None
    try:
        counters = PROCESS_MEMORY_COUNTERS_EX()
        counters.cb = ctypes.sizeof(counters)
        if not psapi.GetProcessMemoryInfo(
            wintypes.HANDLE(handle), ctypes.byref(counters), counters.cb
        ):
            return None
        return round(counters.PeakWorkingSetSize / (1024 * 1024), 1)
    finally:
        k32.CloseHandle(handle)


def pick_class(model: str) -> type:
    if model == "small":
        return AuroraSmallPretrained
    if model in ("finetuned", "pretrained"):
        return AuroraPretrained
    raise SystemExit(f"unknown --model {model!r} (use small|finetuned|pretrained)")


def ckpt_path(model: str, models_dir: Path) -> Path:
    name = {
        "small": "aurora-0.25-small-pretrained.ckpt",
        "finetuned": "aurora-0.25-finetuned.ckpt",
        "pretrained": "aurora-0.25-pretrained.ckpt",
    }[model]
    p = models_dir / name
    if not p.exists():
        raise SystemExit(
            f"checkpoint missing: {p}\n"
            f"  fetch it with: python tools/wx/fetch_models.py get microsoft/aurora "
            f'--include "{name}" --dest {models_dir}'
        )
    return p


def load_batch(path: Path) -> Batch:
    """Load an Aurora ``Batch`` from a published sample or a NetCDF file.

    Microsoft ships the sample as a **plain protocol-5 pickle** (``\\x80\\x05``),
    not a ``torch.save`` archive, so ``torch.load`` rejects it with "invalid
    magic number".  We only ever read files this project fetched itself from
    ``microsoft/aurora``; unpickling is still a full-code-execution load, so do
    not point this at a file of unknown origin.
    """
    if path.suffix == ".nc":
        return Batch.from_netcdf(path)
    if path.suffix in (".pickle", ".pkl"):
        with open(path, "rb") as fh:
            obj = pickle.load(fh)
    else:
        obj = torch.load(path, map_location="cpu", weights_only=False)
    # The published samples are plain dicts of numpy arrays, not Batch objects,
    # so rebuild the dataclass rather than rejecting them.
    if isinstance(obj, dict) and "surf_vars" in obj:
        md = obj["metadata"]
        obj = Batch(
            surf_vars={k: torch.as_tensor(v) for k, v in obj["surf_vars"].items()},
            static_vars={k: torch.as_tensor(v) for k, v in obj.get("static_vars", {}).items()},
            atmos_vars={k: torch.as_tensor(v) for k, v in obj["atmos_vars"].items()},
            metadata=Metadata(
                lat=torch.as_tensor(md["lat"]),
                lon=torch.as_tensor(md["lon"]),
                time=tuple(md["time"]),
                atmos_levels=tuple(md["atmos_levels"]),
            ),
        )
    if not isinstance(obj, Batch):
        raise SystemExit(f"{path} does not contain an aurora.Batch (got {type(obj)!r})")
    return obj


def describe(batch: Batch) -> dict:
    surf = next(iter(batch.surf_vars.values()))
    return {
        "spatial_shape": list(batch.spatial_shape),
        "time": [str(t) for t in batch.metadata.time],
        "atmos_levels": [int(l) for l in batch.metadata.atmos_levels],
        "surf_vars": sorted(batch.surf_vars),
        "atmos_vars": sorted(batch.atmos_vars),
        "static_vars": sorted(batch.static_vars),
        "tensor_shape": list(surf.shape),
        "dtype": str(surf.dtype),
    }


def save_fields(pred: Batch, path: Path, init_time: str = "") -> dict:
    """Write a handful of 2-D fields (and their basic statistics) per step."""
    lat = pred.metadata.lat.detach().cpu().numpy()
    lon = pred.metadata.lon.detach().cpu().numpy()
    levels = [int(l) for l in pred.metadata.atmos_levels]
    ds = xr.Dataset(
        coords={"lat": ("lat", lat), "lon": ("lon", lon)},
        attrs={
            "valid_time": str(pred.metadata.time[0]),
            "init_time": init_time,
            "rollout_step": pred.metadata.rollout_step,
            "source": "microsoft/aurora",
        },
    )
    stats: dict[str, dict[str, float]] = {}

    def add(name: str, arr: np.ndarray) -> None:
        ds[name] = (("lat", "lon"), arr.astype(np.float32))
        finite = arr[np.isfinite(arr)]
        if finite.size:
            stats[name] = {
                "min": float(finite.min()),
                "max": float(finite.max()),
                "mean": float(finite.mean()),
            }

    for k in KEEP_SURF:
        if k in pred.surf_vars:
            add(k, pred.surf_vars[k][0, -1].float().cpu().numpy())
    for var, lev in KEEP_ATMOS:
        if var in pred.atmos_vars and lev in levels:
            idx = levels.index(lev)
            add(f"{var}{lev}", pred.atmos_vars[var][0, -1, idx].float().cpu().numpy())

    ds.to_netcdf(path)
    return stats


def infer_vars_from_checkpoint(ckpt: Path) -> dict:
    """Derive the model's variable sets from its token-embedding weights.

    Two checkpoint layouts exist in the wild and both appear here:

    * grouped -- ``encoder.surf_token_embeds.weight`` of shape
      ``(embed, n_vars, n_history, patch, patch)``.  The variable *names* are not
      in the keys at all, so only the counts are recoverable; we then check the
      counts against the class defaults and use the defaults.
    * per-variable -- ``encoder.surf_token_embeds.weights.<name>``, from which the
      names are directly readable.

    Either way this refuses to guess: a count that does not match the defaults
    stops the run with the numbers printed.
    """
    state = torch.load(str(ckpt), map_location="cpu", weights_only=True)
    keys = {k[4:] if k.startswith("net.") else k for k in state}
    # The finetuned checkpoint ships LoRA adapters for every attention block;
    # loading it into a model built without LoRA fails with hundreds of
    # "Unexpected key(s)" lines, so the flag is derived from the weights.
    has_lora = any("lora_" in k for k in keys)
    surf_n = atmos_n = None
    per_var_surf: set[str] = set()
    per_var_atmos: set[str] = set()
    for k in keys:
        if k.startswith("encoder.surf_token_embeds"):
            shape = state[("net." + k) if ("net." + k) in state else k].shape
            if k.endswith(".weight") and len(shape) == 5:
                surf_n = int(shape[1])
            elif ".weights." in k:
                per_var_surf.add(k.rsplit(".", 1)[-1])
        elif k.startswith("encoder.atmos_token_embeds"):
            shape = state[("net." + k) if ("net." + k) in state else k].shape
            if k.endswith(".weight") and len(shape) == 5:
                atmos_n = int(shape[1])
            elif ".weights." in k:
                per_var_atmos.add(k.rsplit(".", 1)[-1])
    del state

    default_surf, default_static, default_atmos = (
        ("2t", "10u", "10v", "msl"), ("lsm", "z", "slt"), ("z", "u", "v", "t", "q"),
    )

    if per_var_surf or per_var_atmos:
        surf = tuple(v for v in KNOWN_SURF if v in per_var_surf)
        static = tuple(v for v in KNOWN_STATIC if v in per_var_surf)
        unknown = per_var_surf - set(surf) - set(static)
        if unknown:
            raise SystemExit(f"checkpoint has surface variables this runner does not know: {unknown}")
        return {"surf_vars": surf, "static_vars": static,
                "atmos_vars": tuple(sorted(per_var_atmos)), "use_lora": has_lora}

    want_surf = len(default_surf) + len(default_static)
    want_atmos = len(default_atmos)
    if surf_n != want_surf or atmos_n != want_atmos:
        raise SystemExit(
            f"checkpoint layout not understood: surf-like channels={surf_n} "
            f"(defaults need {want_surf} = {len(default_surf)} surf + {len(default_static)} static), "
            f"atmos channels={atmos_n} (defaults need {want_atmos})"
        )
    print(f"[aurora] checkpoint layout: grouped, {surf_n} surface+static / {atmos_n} atmos channels "
          f"-> using default variable table")
    return {"surf_vars": default_surf, "static_vars": default_static,
            "atmos_vars": default_atmos, "use_lora": has_lora}


def build_model(cls: type, ckpt: Path) -> Aurora:
    cfg = infer_vars_from_checkpoint(ckpt)
    print(f"[aurora] checkpoint vars: surf={cfg['surf_vars']} static={cfg['static_vars']} "
          f"atmos={cfg['atmos_vars']}")
    return cls(**cfg)


def check_batch_compatible(model: Aurora, batch: Batch) -> None:
    """Fail with a readable message instead of a KeyError deep in the encoder.

    Worth having: the published ``aurora-0.25-small-pretrained-test-input.pickle``
    is a 400x800 / 7-level sample that carries neither ``z`` at pressure levels
    nor any static field, while the published checkpoint expects 5 atmospheric
    variables and 7 surface+static ones.  That mismatch is a property of the
    upstream release, not of this runner, so say so plainly.
    """
    problems = []
    missing_static = [v for v in model.static_vars if v not in batch.static_vars]
    if missing_static:
        problems.append(f"static_vars {missing_static}")
    missing_atmos = [v for v in model.atmos_vars if v not in batch.atmos_vars]
    if missing_atmos:
        problems.append(f"atmos_vars {missing_atmos}")
    missing_surf = [v for v in model.surf_vars if v not in batch.surf_vars]
    if missing_surf:
        problems.append(f"surf_vars {missing_surf}")
    if problems:
        raise SystemExit(
            "[aurora] input batch does not match the checkpoint.\n"
            f"  checkpoint wants surf={model.surf_vars} static={model.static_vars} "
            f"atmos={model.atmos_vars}\n"
            f"  batch has       surf={tuple(sorted(batch.surf_vars))} "
            f"static={tuple(sorted(batch.static_vars))} "
            f"atmos={tuple(sorted(batch.atmos_vars))}\n"
            f"  missing: {'; '.join(problems)}\n"
            "  For real data use tools/wx/build_aurora_batch.py, which translates a "
            "FuXi/ERA5 initial state into a complete Aurora batch."
        )


def main(argv: Iterable[str] | None = None) -> int:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--model", default="small", choices=["small", "finetuned", "pretrained"])
    ap.add_argument("--models-dir", type=Path, default=DEFAULT_MODELS)
    ap.add_argument("--input", type=Path, default=None, help="pickled Batch or NetCDF")
    ap.add_argument("--steps", type=int, default=1)
    ap.add_argument("--out", type=Path, default=REPO_ROOT / "local_assets" / "wx_runs" / "aurora")
    ap.add_argument("--device", default="cpu")
    ap.add_argument("--threads", type=int, default=0, help="0 = torch default")
    ap.add_argument(
        "--regrid",
        type=float,
        default=None,
        help="interpolate the input to this resolution (deg) before the run, e.g. 0.45; "
             "the 1.3 B model at native 0.25 deg needs more RAM than this host may have",
    )
    args = ap.parse_args(list(argv) if argv is not None else None)

    if args.threads:
        torch.set_num_threads(args.threads)

    models_dir = args.models_dir / "aurora" if (args.models_dir / "aurora").is_dir() else args.models_dir
    ckpt = ckpt_path(args.model, models_dir)

    inp = args.input
    if inp is None:
        if args.model == "small":
            inp = models_dir / "aurora-0.25-small-pretrained-test-input.pickle"
        if inp is None or not inp.exists():
            raise SystemExit("no --input given and no default sample found")

    out = args.out
    out.mkdir(parents=True, exist_ok=True)

    print(f"[aurora] torch {torch.__version__} | threads={torch.get_num_threads()} "
          f"| cuda={torch.cuda.is_available()}")
    print(f"[aurora] checkpoint {ckpt.name} ({ckpt.stat().st_size / 1e6:.0f} MB)")

    t0 = time.perf_counter()
    batch = load_batch(inp)
    if args.regrid:
        batch = batch.regrid(args.regrid)
        print(f"[aurora] regridded to {args.regrid} deg")
    info = describe(batch)
    print(f"[aurora] input {inp.name}: {info['tensor_shape']} {info['dtype']} "
          f"grid={info['spatial_shape']} levels={len(info['atmos_levels'])}")
    print(f"[aurora] valid time {info['time']}")

    device = torch.device(args.device)
    cls = pick_class(args.model)
    model = build_model(cls, ckpt)
    model.load_checkpoint_local(str(ckpt))
    check_batch_compatible(model, batch)
    model.eval()
    model.to(device)
    load_s = time.perf_counter() - t0
    n_params = sum(p.numel() for p in model.parameters())
    print(f"[aurora] model ready on {device} in {load_s:.1f}s, {n_params / 1e6:.1f}M params")

    init_time = str(batch.metadata.time[0])
    records: list[dict] = []
    t_run = time.perf_counter()
    with torch.inference_mode():
        for i, pred in enumerate(rollout(model, batch, steps=args.steps), start=1):
            step_t = time.perf_counter()
            stats = save_fields(pred, out / f"{i:03d}.nc", init_time)
            valid = str(pred.metadata.time[0])
            elapsed = time.perf_counter() - t_run
            print(f"[aurora] step {i}/{args.steps} valid={valid} "
                  f"t2m={stats.get('2t', {}).get('mean', float('nan')):.2f} K "
                  f"({elapsed:.1f}s elapsed)")
            records.append(
                {
                    "step": i,
                    "valid_time": valid,
                    "elapsed_s": round(elapsed, 2),
                    "write_s": round(time.perf_counter() - step_t, 2),
                    "stats": stats,
                }
            )
    total = time.perf_counter() - t_run

    manifest = {
        "model": args.model,
        "checkpoint": ckpt.name,
        "checkpoint_bytes": ckpt.stat().st_size,
        "params": n_params,
        "device": str(device),
        "torch": torch.__version__,
        "threads": torch.get_num_threads(),
        "cuda_available": torch.cuda.is_available(),
        "input": str(inp),
        "input_info": info,
        "steps": args.steps,
        "load_seconds": round(load_s, 2),
        "rollout_seconds": round(total, 2),
        "seconds_per_step": round(total / max(args.steps, 1), 2),
        "peak_rss_mb": _peak_rss_mb(),
        "python": sys.version.split()[0],
        "platform": platform.platform(),
        "records": records,
    }
    (out / "manifest.json").write_text(json.dumps(manifest, indent=2), encoding="utf-8")
    print(f"[aurora] done: {args.steps} step(s) in {total:.1f}s "
          f"({total / max(args.steps, 1):.1f}s/step), peak RSS {manifest['peak_rss_mb']} MB")
    print(f"[aurora] wrote {out}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
