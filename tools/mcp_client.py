"""Minimal stdio MCP client for the local VoiceStudio MCP shim.

VoiceStudio exposes a Streamable-HTTP MCP endpoint at http://127.0.0.1:3900/mcp/.
The bundled `backend.mcp_shim` module bridges stdio JSON-RPC to that endpoint, so
we can drive it from any script that can spawn a process.

Usage:
    from mcp_client import VoiceStudioMCP
    with VoiceStudioMCP() as mcp:
        print(mcp.list_tools())
        mcp.call_tool("some_tool", {"text": "..."})
"""

from __future__ import annotations

import json
import os
import queue
import subprocess
import threading
import time
from pathlib import Path
from typing import Any

VOICE_ROOT = Path(
    os.environ.get("VOICESTUDIO_ROOT")
    or (Path(os.environ.get("APPDATA", Path.home() / "AppData" / "Roaming")) / "VoiceStudio")
)
PROJECT_DIR = VOICE_ROOT / "runtime" / "project"
PYTHON = PROJECT_DIR / ".venv" / "Scripts" / "python.exe"
DEFAULT_URL = os.environ.get("OMNIVOICE_URL", "http://127.0.0.1:3900")


class MCPError(RuntimeError):
    pass


class VoiceStudioMCP:
    def __init__(
        self,
        client_id: str = "freebird-hf-game",
        url: str = DEFAULT_URL,
        timeout: float = 300.0,
        python: Path = PYTHON,
    ) -> None:
        env = os.environ.copy()
        env["OMNIVOICE_URL"] = url
        env["OMNIVOICE_CLIENT_ID"] = client_id
        env["PYTHONIOENCODING"] = "utf-8"
        env["PYTHONUTF8"] = "1"
        self.timeout = timeout
        self._next_id = 0
        self._queue: queue.Queue[dict[str, Any]] = queue.Queue()
        self._stderr: list[str] = []
        self.proc = subprocess.Popen(
            [str(python), "-m", "backend.mcp_shim"],
            cwd=str(PROJECT_DIR),
            stdin=subprocess.PIPE,
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
            env=env,
            text=True,
            encoding="utf-8",
            errors="replace",
            bufsize=1,
        )
        threading.Thread(target=self._read_stdout, daemon=True).start()
        threading.Thread(target=self._read_stderr, daemon=True).start()
        self.server_info: dict[str, Any] = {}
        self._init()

    # ------------------------------------------------------------------ io
    def _read_stdout(self) -> None:
        assert self.proc.stdout is not None
        for line in self.proc.stdout:
            line = line.strip()
            if not line:
                continue
            try:
                self._queue.put(json.loads(line))
            except json.JSONDecodeError:
                self._stderr.append(f"non-json stdout: {line[:300]}")

    def _read_stderr(self) -> None:
        assert self.proc.stderr is not None
        for line in self.proc.stderr:
            self._stderr.append(line.rstrip())

    def _send(self, payload: dict[str, Any]) -> None:
        assert self.proc.stdin is not None
        self.proc.stdin.write(json.dumps(payload, ensure_ascii=False) + "\n")
        self.proc.stdin.flush()

    def _wait_for(self, request_id: int) -> dict[str, Any]:
        deadline = time.monotonic() + self.timeout
        while True:
            remaining = deadline - time.monotonic()
            if remaining <= 0:
                raise MCPError(f"timeout waiting for response id={request_id}; stderr={self.stderr_tail()}")
            try:
                msg = self._queue.get(timeout=min(remaining, 1.0))
            except queue.Empty:
                if self.proc.poll() is not None:
                    raise MCPError(f"MCP shim exited ({self.proc.returncode}); stderr={self.stderr_tail()}")
                continue
            if msg.get("id") == request_id:
                if "error" in msg:
                    raise MCPError(json.dumps(msg["error"], ensure_ascii=False))
                return msg.get("result", {})
            # Server-initiated notification or unrelated response: keep for now.

    def request(self, method: str, params: dict[str, Any] | None = None) -> dict[str, Any]:
        self._next_id += 1
        request_id = self._next_id
        payload: dict[str, Any] = {"jsonrpc": "2.0", "id": request_id, "method": method}
        if params is not None:
            payload["params"] = params
        self._send(payload)
        return self._wait_for(request_id)

    def notify(self, method: str, params: dict[str, Any] | None = None) -> None:
        payload: dict[str, Any] = {"jsonrpc": "2.0", "method": method}
        if params is not None:
            payload["params"] = params
        self._send(payload)

    # ------------------------------------------------------------- protocol
    def _init(self) -> None:
        last_error: Exception | None = None
        for version in ("2025-06-18", "2024-11-05"):
            try:
                result = self.request(
                    "initialize",
                    {
                        "protocolVersion": version,
                        "capabilities": {"roots": {"listChanged": False}},
                        "clientInfo": {"name": "freebird-hf-game", "version": "0.1.0"},
                    },
                )
            except MCPError as exc:
                last_error = exc
                continue
            self.server_info = result
            self.notify("notifications/initialized")
            return
        raise MCPError(f"initialize failed: {last_error}")

    def list_tools(self) -> list[dict[str, Any]]:
        result = self.request("tools/list")
        return result.get("tools", [])

    def call_tool(self, name: str, arguments: dict[str, Any] | None = None) -> Any:
        result = self.request("tools/call", {"name": name, "arguments": arguments or {}})
        if result.get("isError"):
            raise MCPError(f"tool {name} failed: {json.dumps(result, ensure_ascii=False)[:800]}")
        return result

    # ---------------------------------------------------------------- utils
    def stderr_tail(self, n: int = 20) -> str:
        return "\n".join(self._stderr[-n:])

    def close(self) -> None:
        try:
            if self.proc.stdin:
                self.proc.stdin.close()
        except Exception:
            pass
        try:
            self.proc.wait(timeout=5)
        except subprocess.TimeoutExpired:
            self.proc.kill()

    def __enter__(self) -> "VoiceStudioMCP":
        return self

    def __exit__(self, *exc: Any) -> None:
        self.close()


def _main() -> None:
    with VoiceStudioMCP() as mcp:
        print("server:", json.dumps(mcp.server_info, ensure_ascii=False))
        for tool in mcp.list_tools():
            print(f"\n=== {tool['name']} ===")
            print((tool.get("description") or "").strip()[:300])
            print(json.dumps(tool.get("inputSchema", {}), ensure_ascii=False)[:1200])


if __name__ == "__main__":
    _main()
