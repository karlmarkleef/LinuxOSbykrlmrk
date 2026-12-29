"""Pure-Python Wayland clipboard bridge compatible with Waydroid's pyclip API.

Backed strictly by wl-clipboard (`wl-copy` and `wl-paste`), using fixed argv
subprocess calls with zero shell invocation, bounded 1 MiB payload limits, and
3-second timeouts.
"""

from __future__ import annotations

import os
import select
import shutil
import subprocess
import time
from typing import Union

MAX_CLIPBOARD_BYTES = 1024 * 1024
SUBPROCESS_TIMEOUT_SECS = 3.0

__all__ = [
    "ClipboardException",
    "ClipboardSetupException",
    "MAX_CLIPBOARD_BYTES",
    "SUBPROCESS_TIMEOUT_SECS",
    "copy",
    "paste",
    "clear",
]


class ClipboardException(Exception):
    """Raised when a Wayland clipboard operation fails."""


class ClipboardSetupException(ClipboardException):
    """Raised when required wl-clipboard utilities are unavailable."""


def _require_tool(name: str) -> str:
    path = shutil.which(name)
    if not path:
        raise ClipboardSetupException(f"Required Wayland clipboard utility not found in PATH: {name}")
    return path


def copy(data: Union[str, bytes], encoding: str = "utf-8") -> None:
    """Copy UTF-8 text or raw bytes to the Wayland clipboard via wl-copy."""
    wl_copy = _require_tool("wl-copy")
    if isinstance(data, str):
        payload = data.encode(encoding)
    elif isinstance(data, (bytes, bytearray)):
        payload = bytes(data)
    else:
        raise TypeError(f"Expected str or bytes for clipboard copy, got {type(data).__name__}")

    if len(payload) > MAX_CLIPBOARD_BYTES:
        raise ValueError(
            f"Clipboard payload exceeds {MAX_CLIPBOARD_BYTES}-byte limit ({len(payload)} bytes)"
        )

    # wl-copy forks a background selection-serving daemon that inherits stdout/stderr;
    # redirect both to DEVNULL so subprocess.run never blocks waiting on daemon pipes.
    try:
        proc = subprocess.run(
            [wl_copy],
            input=payload,
            shell=False,
            stdout=subprocess.DEVNULL,
            stderr=subprocess.DEVNULL,
            timeout=SUBPROCESS_TIMEOUT_SECS,
            check=False,
        )
    except subprocess.TimeoutExpired as exc:
        raise ClipboardException("wl-copy timed out") from exc
    except OSError as exc:
        raise ClipboardException(f"Failed to execute wl-copy: {exc}") from exc

    if proc.returncode != 0:
        raise ClipboardException(f"wl-copy exited with status {proc.returncode}")


def paste(text: bool | None = None, encoding: str = "utf-8") -> Union[str, bytes]:
    """Read the Wayland clipboard via wl-paste --no-newline.

    Waydroid 1.6.3 calls `pyclip.paste()` with no arguments and passes the
    returned value to gbinder `append_string16()`, so `text=None` and `text=True`
    both return a decoded UTF-8 `str`, while `text=False` returns raw `bytes`.
    """
    wl_paste = _require_tool("wl-paste")
    return_bytes = text is False

    try:
        proc = subprocess.Popen(
            [wl_paste, "--no-newline"],
            shell=False,
            stdin=subprocess.DEVNULL,
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
        )
    except OSError as exc:
        raise ClipboardException(f"Failed to execute wl-paste: {exc}") from exc

    try:
        raw_out = bytearray()
        assert proc.stdout is not None
        assert proc.stderr is not None
        stdout_fd = proc.stdout.fileno()
        deadline = time.monotonic() + SUBPROCESS_TIMEOUT_SECS
        # Read bounded payload up to MAX_CLIPBOARD_BYTES + 1 with monotonic deadline enforcement.
        while len(raw_out) <= MAX_CLIPBOARD_BYTES:
            remaining = deadline - time.monotonic()
            if remaining <= 0:
                raise subprocess.TimeoutExpired(cmd=[wl_paste, "--no-newline"], timeout=SUBPROCESS_TIMEOUT_SECS)
            ready, _, _ = select.select([stdout_fd], [], [], remaining)
            if not ready:
                raise subprocess.TimeoutExpired(cmd=[wl_paste, "--no-newline"], timeout=SUBPROCESS_TIMEOUT_SECS)
            chunk = os.read(stdout_fd, min(65536, MAX_CLIPBOARD_BYTES + 1 - len(raw_out)))
            if not chunk:
                break
            raw_out.extend(chunk)
        oversized = len(raw_out) > MAX_CLIPBOARD_BYTES
        if oversized:
            proc.terminate()
        remaining = max(0.1, deadline - time.monotonic())
        proc.wait(timeout=remaining)
        err_bytes = proc.stderr.read(4096)
    except subprocess.TimeoutExpired as exc:
        proc.kill()
        proc.wait(timeout=1.0)
        raise ClipboardException("wl-paste timed out") from exc
    finally:
        if proc.stdout is not None:
            proc.stdout.close()
        if proc.stderr is not None:
            proc.stderr.close()

    if oversized:
        raise ClipboardException(
            f"Clipboard payload exceeds {MAX_CLIPBOARD_BYTES} byte limit"
        )

    if proc.returncode != 0:
        err_lower = err_bytes.decode("utf-8", errors="replace").lower()
        if (
            not raw_out
            or "nothing is copied" in err_lower
            or "no selection" in err_lower
            or "empty" in err_lower
        ):
            return b"" if return_bytes else ""
        raise ClipboardException(
            f"wl-paste exited with status {proc.returncode}: {err_bytes.decode('utf-8', errors='replace').strip()}"
        )

    data = bytes(raw_out)
    if return_bytes:
        return data
    return data.decode(encoding, errors="replace")


def clear() -> None:
    """Clear the Wayland clipboard via wl-copy --clear."""
    wl_copy = _require_tool("wl-copy")
    try:
        proc = subprocess.run(
            [wl_copy, "--clear"],
            shell=False,
            stdin=subprocess.DEVNULL,
            stdout=subprocess.DEVNULL,
            stderr=subprocess.DEVNULL,
            timeout=SUBPROCESS_TIMEOUT_SECS,
            check=False,
        )
    except subprocess.TimeoutExpired as exc:
        raise ClipboardException("wl-copy --clear timed out") from exc
    except OSError as exc:
        raise ClipboardException(f"Failed to execute wl-copy --clear: {exc}") from exc

    if proc.returncode != 0:
        raise ClipboardException(f"wl-copy --clear exited with status {proc.returncode}")
