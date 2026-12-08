#!/usr/bin/env python3
"""Run FuXi-2.1 locally (CPU) and export compact forecast fields.

``tpys/fuxi-2.1`` ships a ``torch.export`` archive plus its own
``inference.py``, which is written for CUDA in two places that matter here:
``load_model`` wraps the load in ``with torch.cuda.device(device)``, and the
default ``--device`` is ``cuda``.  Neither works on this host (Intel Arc, no
CUDA), so this runner reimplements the ~90 line loop against the same
``.pt2`` archive and keeps the model's own maths intact:

    state = (1, 2, 85, 721, 1440) normalised
    step/hour/doy conditioning scalars
    out   = module(state, step, hour, doy)   -> (1, 2, 85, 721, 1440)
    next state = out; prediction = out[:, -1]

Three properties of ``torch.export`` modules that the official code does not
have to deal with and this runner does:

* ``.eval()`` raises ``NotImplementedError`` -- an exported graph is already
  inference-only, so calling it is both unnecessary and fatal;
* ``.to(dtype)`` *does* work, which is what makes a CPU run in float32
  possible even though the checkpoint is float16;
* float16 also executes natively on CPU (verified with a tiny exported model),
  which halves the memory of a ~2 B-parameter graph and is the escape hatch
  when float32 does not fit.

Everything else here exists for this project:

* only a dozen of the 85 channels are written per step (a full step is
  353 MB; forty of them would be 14 GB of NetCDF nobody reads);
* the channel ranges are compared against the reference GPU run recorded in
  the repository's own ``infer_log.txt``, which is the only ground truth
  available for the weights.  A CPU run that reproduces the published
  per-channel min/max to three decimals is a real correctness check, not a
  "it printed something" check.
"""

from __future__ import annotations

import argparse
import inspect
import json
import platform
import re
import sys
import time
from pathlib import Path

import numpy as np
import pandas as pd
import torch
import xarray as xr

REPO_ROOT = Path(__file__).resolve().parents[2]
DEFAULT_MODEL_DIR = REPO_ROOT / "local_assets" / "models" / "fuxi-2.1"
CANONICAL_ORDER = ["input", "step", "hour", "doy"]

#: Channels kept for the world slice.  t2m/d2m drive heat and humidity stress,
#: ws10m drives wind damage and turbine output, tp drives flood and harvest
#: risk, msl drives the synoptic pattern, z500/t850/q700 give the vertical
#: structure that makes a forecast explainable rather than a number.
KEEP_CHANNELS = (
    "t2m", "d2m", "msl", "tp", "ws10m", "u10m", "v10m", "tcw", "ssr",
    "z500", "t850", "q700",
)

_REF_LINE = re.compile(r"^\s*(\S+):\s+(-?\d+\.\d+)\s+~\s+(-?\d+\.\d+)\s*$")


def _peak_rss_mb() -> float | None:
    """Peak working set of this process, in MiB (Windows only).

    ``GetProcessMemoryInfo`` rejects the ``GetCurrentProcess()`` pseudo-handle,
    so open a real handle with query rights first.
    """
    if platform.system() != "Windows":
        return None
    import ctypes
    from ctypes import wintypes

    class PMC(ctypes.Structure):
        _fields_ = [
            ("cb", wintypes.DWORD), ("PageFaultCount", wintypes.DWORD),
            ("PeakWorkingSetSize", ctypes.c_size_t), ("WorkingSetSize", ctypes.c_size_t),
            ("QuotaPeakPagedPoolUsage", ctypes.c_size_t), ("QuotaPagedPoolUsage", ctypes.c_size_t),
            ("QuotaPeakNonPagedPoolUsage", ctypes.c_size_t), ("QuotaNonPagedPoolUsage", ctypes.c_size_t),
            ("PagefileUsage", ctypes.c_size_t), ("PeakPagefileUsage", ctypes.c_size_t),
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
        c = PMC()
        c.cb = ctypes.sizeof(c)
        if not psapi.GetProcessMemoryInfo(wintypes.HANDLE(handle), ctypes.byref(c), c.cb):
            return None
        return round(c.PeakWorkingSetSize / (1024 * 1024), 1)
    finally:
        k32.CloseHandle(handle)


def load_reference_ranges(log_path: Path) -> list[dict[str, tuple[float, float]]]:
    """Parse the published per-step channel ranges out of ``infer_log.txt``.

    ``print_dataarray`` writes one ``shape:`` header followed by 85
    ``name: min ~ max`` lines, once per step, in step order.
    """
    blocks: list[dict[str, tuple[float, float]]] = []
    current: dict[str, tuple[float, float]] | None = None
    for line in log_path.read_text(encoding="utf-8", errors="replace").splitlines():
        if line.startswith("shape:"):
            if current:
                blocks.append(current)
            current = {}
            continue
        if current is not None:
            m = _REF_LINE.match(line)
            if m:
                current[m.group(1)] = (float(m.group(2)), float(m.group(3)))
    if current:
        blocks.append(current)
    return blocks


def denorm_channels(
    pred: np.ndarray, idx: list[int], mean: np.ndarray, std: np.ndarray
) -> np.ndarray:
    """Denormalise only the channels we keep, applying FuXi's log1p on ``tp``."""
    sub = pred[:, idx, :, :].astype(np.float32)
    m = mean[idx].astype(np.float32)[None, :, None, None]
    s = std[idx].astype(np.float32)[None, :, None, None]
    sub = sub * s + m
    # Channel 84 (tp) was log1p-normalised in training; expm1 is the inverse.
    if 84 in idx:
        j = idx.index(84)
        ch = sub[:, j]
        np.clip(ch, None, 20.0, out=ch)
        np.expm1(ch, out=ch)
        np.clip(ch, 0.0, None, out=ch)
    return sub


def _force_cpu_pt2_load() -> bool:
    """Make ``torch.export.load`` place a CUDA-stamped archive on the CPU.

    ``fuxi-2.1.pt2`` records ``cuda:0`` in every tensor's metadata, and
    ``load_pt2`` exposes no ``map_location``-style override. On a host without
    CUDA the load therefore dies in ``_build_file_map`` with "Torch not compiled
    with CUDA enabled" before any of our code runs.

    The device shows up in two independent places, so two hooks are needed:
    the payload metadata of the exported program, and the pickle-level
    ``restore_location`` used when unpickling tensor storages.
    """
    installed = 0
    try:
        from torch.export.pt2_archive import _package as pkg

        if not getattr(pkg, "_freebird_cpu_patch", False):
            original_deser = pkg.deserialize_device

            def deserialize_device_cpu_first(device):
                resolved = original_deser(device)
                return torch.device("cpu") if resolved.type == "cuda" else resolved

            pkg.deserialize_device = deserialize_device_cpu_first
            pkg._freebird_cpu_patch = True
        installed += 1
    except Exception:  # noqa: BLE001 - private API may move between releases
        pass

    try:
        import torch.serialization as ser

        if not getattr(ser, "_freebird_cpu_patch", False):
            original_restore = ser.default_restore_location

            def restore_cpu_first(storage, location):
                if isinstance(location, str) and location.startswith("cuda"):
                    location = "cpu"
                return original_restore(storage, location)

            ser.default_restore_location = restore_cpu_first
            ser._freebird_cpu_patch = True
        installed += 1
    except Exception:  # noqa: BLE001
        pass

    return installed > 0


def _rewrite_graph_to_cpu(module) -> tuple[int, int]:
    """Strip CUDA-baked nodes from an exported graph so it can run on CPU.

    ``fuxi-2.1.pt2`` was exported on a GPU, so its graph is not just *stored*
    on cuda -- it contains, for every intermediate, an
    ``aten._assert_tensor_metadata`` node asserting ``device=cuda:0`` plus
    ``aten._to_copy`` nodes that move tensors there. Loading the weights on CPU
    therefore fails later, inside the forward, with
    "Tensor device mismatch! Expected: cuda:0, Got: cpu".

    The rewrite is deliberately narrow: drop the device assertions (they check
    nothing we still care about once the model is re-hosted) and retarget the
    copies. Returns (assertions_removed, devices_rewritten).
    """
    graph = getattr(module, "graph", None)
    if graph is None:
        return 0, 0
    assert_op = torch.ops.aten._assert_tensor_metadata.default
    removed = rewritten = 0
    for node in list(graph.nodes):
        if node.op == "call_function" and node.target is assert_op:
            if not node.users:
                graph.erase_node(node)
                removed += 1
            continue
        if "device" in node.kwargs:
            dev = node.kwargs["device"]
            if isinstance(dev, torch.device) and dev.type == "cuda":
                node.kwargs = {**node.kwargs, "device": torch.device("cpu")}
                rewritten += 1
    if removed or rewritten:
        graph.lint()
        # Graph itself has no recompile(); the owning GraphModule regenerates
        # its Python forward from the edited graph.
        module.recompile()
    return removed, rewritten


def load_module(model_path: Path, device: torch.device, dtype: str) -> tuple:
    print(f"[fuxi] loading {model_path.name} ({model_path.stat().st_size / 1e9:.2f} GB)")
    if device.type == "cpu" and not torch.cuda.is_available():
        if _force_cpu_pt2_load():
            print("[fuxi] archive is CUDA-stamped; redirecting tensor placement to CPU")
    ep = torch.export.load(str(model_path))
    module = ep.module()
    del ep

    if device.type == "cpu" and not torch.cuda.is_available():
        removed, rewritten = _rewrite_graph_to_cpu(module)
        print(f"[fuxi] graph rehosted to CPU: {removed} device assertions dropped, "
              f"{rewritten} copies retargeted")

    sig = inspect.signature(module.forward)
    names = list(sig.parameters.keys())
    if names and names[0].startswith("args_"):
        names = CANONICAL_ORDER[: len(names)]

    model_dtype = torch.float32
    for p in module.parameters():
        model_dtype = p.dtype
        break

    if dtype == "auto":
        dtype = "float32" if device.type == "cpu" else "keep"
    print(f"[fuxi] signature={names} checkpoint dtype={model_dtype} requested={dtype}")

    if dtype == "float32" and model_dtype != torch.float32:
        try:
            module = module.to(torch.float32)
            print("[fuxi] upcast checkpoint to float32 for CPU")
        except Exception as exc:  # noqa: BLE001 - exported graphs refuse most mutation
            print(f"[fuxi] WARNING: cannot upcast ({type(exc).__name__}: {exc}); "
                  f"running in {model_dtype}")
            dtype = "keep"
    elif dtype == "float16":
        module = module.to(torch.float16)

    # An ExportedProgram's module is inference-only and refuses layout/device
    # mutation: both `.eval()` and `.to(device)` raise NotImplementedError. The
    # graph is already in eval mode, so only move it when a move is real.
    try:
        module = module.to(device)
    except NotImplementedError:
        print(f"[fuxi] module refuses .to({device}); running where the graph was exported")
    except Exception as exc:  # noqa: BLE001
        print(f"[fuxi] WARNING: .to({device}) failed ({type(exc).__name__}: {exc})")
    return module, names


def main(argv: list[str] | None = None) -> int:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--model-dir", type=Path, default=DEFAULT_MODEL_DIR)
    ap.add_argument("--input", type=Path, default=None)
    ap.add_argument("--steps", type=int, default=1)
    ap.add_argument("--device", default="cpu")
    ap.add_argument("--dtype", default="auto", choices=["auto", "float32", "float16", "keep"])
    ap.add_argument("--threads", type=int, default=0)
    ap.add_argument("--forecast-time", default=None, help="YYYYMMDDHH; default from README sample")
    ap.add_argument("--out", type=Path, default=REPO_ROOT / "local_assets" / "wx_runs" / "fuxi")
    ap.add_argument("--reference-log", type=Path, default=None,
                    help="infer_log.txt to compare channel ranges against (default: model dir)")
    args = ap.parse_args(list(argv) if argv is not None else None)

    if args.threads:
        torch.set_num_threads(args.threads)

    model_dir = args.model_dir
    pt2 = sorted(model_dir.glob("*.pt2")) + sorted(model_dir.glob("*.pth"))
    if not pt2:
        raise SystemExit(f"no .pt2/.pth in {model_dir}")
    inp = args.input or (model_dir / "input.nc")
    if not inp.exists():
        raise SystemExit(f"input missing: {inp}")

    # The repository's own helper modules (variables.py) are part of the model
    # drop; import them from there so the channel table stays single-sourced.
    # If the directory does not carry it (a re-packaged or reduced drop), fall
    # back to the channels named in input.nc -- that is the ordering the model
    # actually consumes, so the run stays valid.
    sys.path.insert(0, str(model_dir))
    try:
        from variables import C85_CHANNEL_NAMES  # type: ignore
    except ImportError:
        C85_CHANNEL_NAMES = None
        print(f"[fuxi] WARNING: {model_dir.name}/variables.py not found; "
              f"channel table taken from input.nc instead")

    ds = xr.open_dataset(inp)
    state_np = ds["input"].values
    lats = ds["input"].coords["lat"].values
    lons = ds["input"].coords["lon"].values
    channels = [str(c) for c in ds["input"].coords["channel"].values]

    if C85_CHANNEL_NAMES is not None and list(channels) != list(C85_CHANNEL_NAMES):
        raise SystemExit("input channel order does not match variables.py C85 table")
    missing = [c for c in KEEP_CHANNELS if c not in channels]
    if missing:
        print(f"[fuxi] WARNING: input has no channels {missing}; they will be omitted")

    mean = xr.open_dataarray(model_dir / "mean.nc").values
    std = xr.open_dataarray(model_dir / "std.nc").values

    keep_idx = [channels.index(c) for c in KEEP_CHANNELS if c in channels]
    keep_names = [channels[i] for i in keep_idx]

    forecast_time = args.forecast_time or "2024092900"
    f0 = pd.to_datetime(forecast_time, format="%Y%m%d%H%M")
    dt = pd.Timedelta(hours=6)

    device = torch.device(args.device)
    print(f"[fuxi] torch {torch.__version__} device={device} threads={torch.get_num_threads()} "
          f"cuda={torch.cuda.is_available()}")
    print(f"[fuxi] input {inp.name} {state_np.shape} {state_np.dtype} | "
          f"lat {lats[0]:.2f}..{lats[-1]:.2f} lon {lons[0]:.2f}..{lons[-1]:.2f}")
    print(f"[fuxi] init {f0} + {args.steps} x 6h | keeping {len(keep_idx)}/{len(channels)} channels")

    t0 = time.perf_counter()
    module, names = load_module(pt2[0], device, args.dtype)
    load_s = time.perf_counter() - t0
    model_dtype = next(module.parameters()).dtype
    print(f"[fuxi] model ready in {load_s:.1f}s dtype={model_dtype}")

    out_dir = args.out
    out_dir.mkdir(parents=True, exist_ok=True)

    state = torch.from_numpy(state_np[None]).to(device=device, dtype=model_dtype)
    ref = None
    ref_path = args.reference_log or (model_dir / "infer_log.txt")
    if ref_path.exists():
        blocks = load_reference_ranges(ref_path)
        if blocks:
            ref = blocks
            print(f"[fuxi] reference: {len(ref)} steps parsed from {ref_path.name}")

    records: list[dict] = []
    t_run = time.perf_counter()
    with torch.inference_mode():
        for step in range(args.steps):
            valid = f0 + (step + 1) * dt
            tod = (valid.hour * 60 + valid.minute) / 1440.0
            doy = min(365, valid.day_of_year) / 365.0
            feats = {
                "step": torch.tensor([step], dtype=model_dtype, device=device),
                "hour": torch.tensor([tod], dtype=model_dtype, device=device),
                "doy": torch.tensor([doy], dtype=model_dtype, device=device),
            }
            ordered = [state] + [feats[n] for n in CANONICAL_ORDER[1:] if n in names and n in feats]

            ts = time.perf_counter()
            result = module(*ordered)
            infer_s = time.perf_counter() - ts

            pred_np = result[:, -1].float().cpu().numpy()
            sub = denorm_channels(pred_np, keep_idx, mean, std)

            ds_out = xr.Dataset(
                {name: (("lat", "lon"), sub[0, j].astype(np.float32))
                 for j, name in enumerate(keep_names)},
                coords={"lat": ("lat", lats), "lon": ("lon", lons)},
                attrs={
                    "valid_time": str(valid),
                    "init_time": str(f0),
                    "source": "tpys/fuxi-2.1",
                    "device": str(device),
                },
            )
            path = out_dir / f"{step + 1:03d}.nc"
            ds_out.to_netcdf(path)

            stats = {
                name: {
                    "min": float(np.min(sub[0, j])),
                    "max": float(np.max(sub[0, j])),
                    "mean": float(np.mean(sub[0, j])),
                }
                for j, name in enumerate(keep_names)
            }
            rec = {
                "step": step + 1,
                "valid_time": str(valid),
                "infer_s": round(infer_s, 2),
                "elapsed_s": round(time.perf_counter() - t_run, 2),
                "file": path.name,
                "stats": stats,
            }

            if ref and step < len(ref):
                ref_block = ref[step]
                diffs = {}
                for name in keep_names:
                    if name in ref_block:
                        rmin, rmax = ref_block[name]
                        diffs[name] = {
                            "ref_min": rmin, "ref_max": rmax,
                            "d_min": round(stats[name]["min"] - rmin, 4),
                            "d_max": round(stats[name]["max"] - rmax, 4),
                        }
                rec["reference_delta"] = diffs
                worst = max((max(abs(v["d_min"]), abs(v["d_max"])) for v in diffs.values()),
                            default=float("nan"))
                print(f"[fuxi] step {step + 1}/{args.steps} valid={valid} {infer_s:.1f}s "
                      f"| t2m {stats['t2m']['min']:.2f}..{stats['t2m']['max']:.2f} K "
                      f"| max |delta| vs GPU log {worst:.4f}")
            else:
                print(f"[fuxi] step {step + 1}/{args.steps} valid={valid} {infer_s:.1f}s "
                      f"| t2m {stats['t2m']['min']:.2f}..{stats['t2m']['max']:.2f} K")

            records.append(rec)
            state = result

    total = time.perf_counter() - t_run
    manifest = {
        "model": "tpys/fuxi-2.1",
        "checkpoint": pt2[0].name,
        "checkpoint_bytes": pt2[0].stat().st_size,
        "device": str(device),
        "model_dtype": str(model_dtype),
        "torch": torch.__version__,
        "threads": torch.get_num_threads(),
        "cuda_available": torch.cuda.is_available(),
        "input": str(inp),
        "init_time": str(f0),
        "steps": args.steps,
        "channels": keep_names,
        "load_seconds": round(load_s, 2),
        "rollout_seconds": round(total, 2),
        "seconds_per_step": round(total / max(args.steps, 1), 2),
        "peak_rss_mb": _peak_rss_mb(),
        "python": sys.version.split()[0],
        "platform": platform.platform(),
        "reference_log": str(ref_path) if ref else None,
        "records": records,
    }
    (out_dir / "manifest.json").write_text(json.dumps(manifest, indent=2), encoding="utf-8")
    print(f"[fuxi] done: {args.steps} step(s) in {total:.1f}s "
          f"({total / max(args.steps, 1):.1f}s/step), peak RSS {manifest['peak_rss_mb']} MB")
    print(f"[fuxi] wrote {out_dir}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
