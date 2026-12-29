#!/usr/bin/env python3
"""Reproducible ARM32/ARM64 application stability test runner for MAI / Waydroid.

Runs a 12-row x 2-ABI (armeabi-v7a, arm64-v8a) verification matrix against a
live Waydroid/Android container via adb or native `waydroid shell --` transport
(or preconditions-only mode).

Safety invariants:
- NEVER clears app data (`pm clear`, `rm -rf`).
- NEVER resets Waydroid (`waydroid init -f`) or deletes container images.
- Container restart row (`container_restart_persistence`) is SKIPPED unless
  `--allow-container-restart` is explicitly provided, and NEVER blocks
  synchronously on foreground `waydroid session start`.
- Every subprocess invocation uses a finite timeout and argument list (no shell).
- Distinguishes PASS, FAIL, CRASH, ANR, TIMEOUT, INFRASTRUCTURE_FAILURE,
  BRIDGE_UNAVAILABLE, and SKIPPED honestly, and attaches structured root-cause
  classification across 7 prioritized failure categories.
"""

from __future__ import annotations

import argparse
import dataclasses
import datetime as dt
import json
import re
import shlex
import shutil
import subprocess
import sys
import time
from pathlib import Path
from typing import Callable, Dict, List, Optional, Sequence, Tuple

ABIS: Tuple[str, ...] = ("armeabi-v7a", "arm64-v8a")

VALID_TRANSPORTS: Tuple[str, ...] = ("auto", "adb", "waydroid-shell")

MATRIX_ROWS: Tuple[Tuple[str, str], ...] = (
    ("cold_launch", "Cold launch target activity and confirm process startup"),
    ("activity_render", "Verify focused window / surface stays alive after launch"),
    ("background_foreground", "Send app to background and resume foreground"),
    ("repeated_launch_5x", "Run 5 stop/relaunch cycles without crash or ANR"),
    ("memory_stability", "Sample PSS memory before/after soak for OOM or runaway growth"),
    ("cpu_stability", "Sample CPU usage to detect runaway spin or freeze"),
    ("anr_check", "Inspect logcat for ANR traces matching target package"),
    ("native_crash_check", "Inspect logcat for SIGSEGV/SIGABRT/SIGILL/SIGBUS/SIGFPE/SIGSYS/SIGTRAP"),
    ("native_bridge_load_check", "Inspect logcat for libndk_translation / bionic linker / UnsatisfiedLinkError errors"),
    ("java_exception_check", "Inspect logcat for FATAL EXCEPTION / AndroidRuntime crashes"),
    ("network_in_app", "Verify non-destructive Android egress route and DNS reachability"),
    ("container_restart_persistence", "Restart container and confirm app stays installed (opt-in)"),
)

VALID_STATUSES = frozenset({
    "PASS",
    "FAIL",
    "CRASH",
    "ANR",
    "TIMEOUT",
    "INFRASTRUCTURE_FAILURE",
    "BRIDGE_UNAVAILABLE",
    "SKIPPED",
})

ROOT_CAUSE_CATEGORIES: Tuple[str, ...] = (
    "no_bridge",
    "bridge_failed_to_load",
    "abi_unsupported",
    "missing_native_lib_dep",
    "linker_error",
    "bridge_crash_during_translation",
    "app_specific_crash",
)

REQUIRED_BRIDGE_CPU_FLAGS: Tuple[str, ...] = ("ssse3", "sse4_1", "sse4_2", "popcnt")
REQUIRED_LIBNDK_ARM32_CPU_FLAGS: Tuple[str, ...] = ("movbe",)
OPTIONAL_BRIDGE_CPU_FLAGS: Tuple[str, ...] = (
    "avx",
    "avx2",
    "fma",
    "f16c",
    "bmi1",
    "bmi2",
    "aes",
    "pclmulqdq",
    "sha_ni",
    "abm",
    "lzcnt",
)

MAX_EVIDENCE_CHARS = 2000
MAX_PSS_GROWTH_KB = 150 * 1024  # 150 MiB spike threshold during soak
MAX_CPU_PERCENT = 190.0
MAX_SOAK_SECONDS = 3600.0

CommandResult = Tuple[int, str, str, bool]  # (returncode, stdout, stderr, timed_out)
CommandRunner = Callable[[Sequence[str], float], CommandResult]
BackgroundStarter = Callable[[Sequence[str]], Tuple[bool, str]]

_LOGCAT_TS_RE = re.compile(r"^\d{2}-\d{2}\s+\d{2}:\d{2}:\d{2}(?:\.\d+)?$")
_THREADTIME_PID_RE = re.compile(r"^\d{2}-\d{2}\s+\d{2}:\d{2}:\d{2}\.\d+\s+(\d+)\s+(\d+)\s+([VDIWEFA])\s+([^:]+?)\s*:")
_DEBUG_LINE_RE = re.compile(r"(?:^|\s)[FEWDI]/DEBUG\b|(?:^|\s)[FEWDI]\s+DEBUG\s*:")
_ANDROID_RUNTIME_LINE_RE = re.compile(r"(?:E\s+AndroidRuntime:|E/AndroidRuntime\b|FATAL EXCEPTION)")
_PKG_TOKEN_RE = r"[A-Za-z][A-Za-z0-9_]*(?:\.[A-Za-z][A-Za-z0-9_]*)+"

_NATIVE_CRASH_RE = re.compile(
    r"(Fatal signal \d+\s*\((?:SIGSEGV|SIGABRT|SIGILL|SIGBUS|SIGFPE|SIGSYS|SIGTRAP)\)|"
    r"signal \d+\s*\((?:SIGSEGV|SIGABRT|SIGILL|SIGBUS|SIGFPE|SIGSYS|SIGTRAP)\)|"
    r"\b(?:SIGSEGV|SIGABRT|SIGILL|SIGBUS|SIGFPE|SIGSYS|SIGTRAP)\b|"
    r"Abort message:|"
    r"Tombstone written to:)",
    re.IGNORECASE,
)

_NATIVE_BRIDGE_ERROR_RE = re.compile(
    r"(UnsatisfiedLinkError|"
    r"dlopen failed|"
    r"libndk_translation.*(?:fail|error|crash|abort|missing|unsupported|denied)|"
    r"houdini.*(?:fail|error|crash|abort|missing|unsupported|denied)|"
    r"libberberis[^\s]*.*(?:fail|error|crash|abort|missing|unsupported|denied)|"
    r"couldn't find\s+\"lib[^\"]+\.so\"|"
    r"is 32-bit instead of 64-bit|"
    r"is 64-bit instead of 32-bit|"
    r"wrong ELF class|ELFCLASS(?:32|64)|"
    r"bad ELF magic|"
    r"EM_ARM.*not supported|"
    r"EM_AARCH64.*not supported|"
    r"has unexpected e_machine:\s*40\s*\(EM_ARM\)|"
    r"has unexpected e_machine:\s*183\s*\(EM_AARCH64\)|"
    r"has unexpected e_machine:\s*\d+|"
    r"Failed to load native bridge implementation|"
    r"Unsupported native bridge API|"
    r"native bridge is not initialized|"
    r"Failed to get system namespace for loading|"
    r"cannot locate symbol|"
    r"is not accessible for the namespace|"
    r"not permitted for the namespace|"
    r"cannot find [^\n]* in namespace|"
    r"invalid DT_NEEDED|"
    r"cannot link executable|"
    r"RegisterNatives\s+failed|"
    r"Failed to register native|"
    r"No implementation found for|"
    r"nbpoke\s*:\s*(?:error|fatal|failed?|abort(?:ed|ing)?|crash(?:ed|ing)?|unsupported|panic|segfault|sigsegv|sigill|sigabrt|could not)\b|"
    r"NativeBridgeGetTrampolineForFunctionPointer|"
    r"(?:^|\s)[EF]\s+(?:ndk_translation|berberis|nbpoke):|"
    r"(?:^|\s)[EF]/(?:ndk_translation|berberis|nbpoke)\b|"
    r"berberis\s*:\s*(?:error|fatal|failed?|abort(?:ed|ing)?|crash(?:ed|ing)?|unsupported|panic|segfault|sigsegv|sigill|sigabrt|could not)\b|"
    r"\bHeavyOptimizeRegion\b|"
    r"INSTALL_FAILED_NO_MATCHING_ABIS)",
    re.IGNORECASE,
)

_JNI_ERROR_RE = re.compile(
    r"(JNI DETECTED ERROR IN APPLICATION|"
    r"CheckJNI\s*:.*(?:error|abort|fatal|invalid|bad|attempt|warning)|"
    r"(?:^|\s)[EF][/ ]+(?:art|CheckJNI)\b.*CheckJNI|"
    r"PendingException:|"
    r"JNI called with pending exception|"
    r"with pending exception\b|"
    r"RegisterNatives\s+failed|"
    r"Failed to register native|"
    r"No implementation found for|"
    r"nbpoke\s*:\s*(?:error|fatal|failed?|abort(?:ed|ing)?|crash(?:ed|ing)?|could not)\b)",
    re.IGNORECASE,
)

_JNI_FATAL_ONLY_RE = re.compile(
    r"(JNI DETECTED ERROR IN APPLICATION|"
    r"CheckJNI\s*:.*(?:error|abort|fatal|invalid|bad|attempt|warning)|"
    r"(?:^|\s)[EF][/ ]+(?:art|CheckJNI)\b.*CheckJNI|"
    r"PendingException:|"
    r"JNI called with pending exception|"
    r"with pending exception\b)",
    re.IGNORECASE,
)

_GLOBAL_BRIDGE_ERROR_RE = re.compile(
    r"(Failed to load native bridge implementation|"
    r"Unsupported native bridge API|"
    r"native bridge is not initialized|"
    r"Failed to get system namespace for loading|"
    r"(?:^|\s)[EF]\s+(?:ndk_translation|berberis|nbpoke):|"
    r"(?:^|\s)[EF]/(?:ndk_translation|berberis|nbpoke)\b|"
    r"(?:berberis|nbpoke)\s*:\s*(?:error|fatal|failed?|abort(?:ed|ing)?|crash(?:ed|ing)?|unsupported|panic|segfault|sigsegv|sigill|sigabrt|could not)\b|"
    r"INSTALL_FAILED_NO_MATCHING_ABIS)",
    re.IGNORECASE,
)

# Root-cause classifier patterns (strict priority order 2..6; 1 is health, 7 is fallback crash)
_RC_BRIDGE_LOAD_FAIL_RE = re.compile(
    r"(Failed to load native bridge implementation|"
    r"Unsupported native bridge API|"
    r"native bridge is not initialized|"
    r"Failed to get system namespace for loading|"
    r"Unable to open native bridge|"
    r"NativeBridgeGetTrampolineForFunctionPointer|"
    r"nbpoke\s*:\s*(?:error|fail(?:ed)?|abort(?:ed|ing)?|could not)\b[^\n]*(?:init|shim|JNI table|failed to locate|unable to load|cannot load|dlopen|hook install)|"
    r"dlopen failed[^\n]*(?:libndk_translation|libhoudini|libberberis)|"
    r"(?:libndk_translation|libhoudini|libberberis(?:_arm64(?:_real)?)?)[^\n]*(?:fail(?:ed)?\s+to\s+load|unable\s+to\s+load|cannot\s+load|missing|unsupported|init(?:ializ\w*)?\s+fail))",
    re.IGNORECASE,
)

_RC_ABI_UNSUPPORTED_RE = re.compile(
    r"(has unexpected e_machine:\s*40\s*\(EM_ARM\)|"
    r"has unexpected e_machine:\s*183\s*\(EM_AARCH64\)|"
    r"has unexpected e_machine:\s*\d+|"
    r"invalid e_machine|"
    r"EM_ARM.*not supported|"
    r"EM_AARCH64.*not supported|"
    r"is 32-bit instead of 64-bit|"
    r"is 64-bit instead of 32-bit|"
    r"wrong ELF class|ELFCLASS(?:32|64)|wrong architecture|"
    r"bad ELF magic|"
    r"INSTALL_FAILED_NO_MATCHING_ABIS)",
    re.IGNORECASE,
)

_RC_MISSING_NATIVE_LIB_RE = re.compile(
    r"(dlopen failed:\s*library\s+\"[^\"]+\"\s+not found|"
    r"needed or dlopened by|"
    r"couldn't find\s+\"lib[^\"]+\.so\"|"
    r"UnsatisfiedLinkError:[^\n]*(?:couldn't find|not found|No such file)|"
    r"cannot open shared object file:\s*No such file)",
    re.IGNORECASE,
)

_RC_LINKER_ERROR_RE = re.compile(
    r"(cannot locate symbol|"
    r"is not accessible for the namespace|"
    r"not permitted for the namespace|"
    r"cannot find [^\n]* in namespace|"
    r"linker_namespace|"
    r"invalid DT_NEEDED|"
    r"symbol lookup error|"
    r"cannot link executable|"
    r"undefined symbol|"
    r"text relocations|"
    r"relocation[^\n]*(?:error|failed|unsupported)|"
    r"invalid ELF|corrupt ELF|not a valid ELF|"
    r"RegisterNatives\s+failed|"
    r"Failed to register native|"
    r"No implementation found for|"
    r"dlopen failed|"
    r"UnsatisfiedLinkError)",
    re.IGNORECASE,
)

_RC_BRIDGE_TRANSLATION_CRASH_RE = re.compile(
    r"((?:^|\s)[EF]\s+(?:ndk_translation|berberis|nbpoke):|"
    r"(?:^|\s)[EF]/(?:ndk_translation|berberis|nbpoke)\b|"
    r"(?:berberis|nbpoke)\s*:\s*(?:error|fatal|failed?|abort(?:ed|ing)?|crash(?:ed|ing)?|unsupported|panic|segfault|sigsegv|sigill|sigabrt|could not)\b|"
    r"\bHeavyOptimizeRegion\b|"
    r"\bSIGSYS\b|"
    r"#\d+\s+pc\s+[0-9a-f]+\s+[^\n]*(?:libndk_translation|libhoudini|libberberis_[^\s]+)\.so|"
    r"(?:libndk_translation|libhoudini|libberberis_[^\s]+)[^\n]*(?:crash|abort|fatal|SIG(?:SEGV|ABRT|ILL|BUS|FPE|SYS|TRAP)))",
    re.IGNORECASE,
)


@dataclasses.dataclass
class RowResult:
    row_id: str
    description: str
    abi: str
    status: str
    duration_ms: int
    reason: str
    evidence: str = ""
    metrics: Dict[str, object] = dataclasses.field(default_factory=dict)
    root_cause: Optional[Dict[str, str]] = None

    def to_dict(self) -> Dict[str, object]:
        return dataclasses.asdict(self)


@dataclasses.dataclass
class RuntimeHealth:
    adb_available: bool
    device_connected: bool
    boot_completed: bool
    abilist: List[str]
    native_bridge_prop: str
    libndk_present: bool
    supports_arm32: bool
    supports_arm64: bool
    errors: List[str]
    transport: str = "adb"
    transport_bin: str = ""
    waydroid_available: bool = False
    libndk_arm32_present: bool = False
    libndk_arm64_present: bool = False
    libhoudini_arm32_present: bool = False
    libhoudini_arm64_present: bool = False
    libberberis_arm64_present: bool = False
    binfmt_misc_entries: Dict[str, bool] = dataclasses.field(default_factory=dict)
    bridge_exec_enabled: Optional[bool] = None
    bridge_exec64_enabled: Optional[bool] = None
    vendor_bridge_exec_enabled: Optional[bool] = None
    vendor_bridge_exec64_enabled: Optional[bool] = None
    isa_arm: str = ""
    isa_arm64: str = ""
    ndk_translation_mode: str = ""
    bridge_ready_arm32: bool = False
    bridge_ready_arm64: bool = False

    def is_runtime_ready(self) -> bool:
        return (
            (self.adb_available or self.waydroid_available)
            and self.device_connected
            and self.boot_completed
            and self.transport in ("adb", "waydroid-shell")
        )

    def is_bridge_ready(self, abi: str) -> bool:
        return self.bridge_ready_arm32 if abi in ("armeabi-v7a", "armeabi") else self.bridge_ready_arm64

    def to_dict(self) -> Dict[str, object]:
        return dataclasses.asdict(self)


def default_runner(argv: Sequence[str], timeout: float) -> CommandResult:
    try:
        proc = subprocess.run(
            list(argv),
            capture_output=True,
            text=True,
            timeout=timeout,
            check=False,
        )
        return (proc.returncode, proc.stdout, proc.stderr, False)
    except subprocess.TimeoutExpired as exc:
        out = exc.stdout.decode("utf-8", "replace") if isinstance(exc.stdout, bytes) else (exc.stdout or "")
        err = exc.stderr.decode("utf-8", "replace") if isinstance(exc.stderr, bytes) else (exc.stderr or "")
        return (124, out, err + "\ncommand timed out", True)
    except OSError as exc:
        return (127, "", str(exc), False)


def default_background_starter(argv: Sequence[str]) -> Tuple[bool, str]:
    """Launch a long-running command detached so it never blocks or times out."""
    try:
        subprocess.Popen(
            list(argv),
            stdin=subprocess.DEVNULL,
            stdout=subprocess.DEVNULL,
            stderr=subprocess.DEVNULL,
            start_new_session=True,
        )
        return (True, "")
    except OSError as exc:
        return (False, str(exc))


def _cap(text: str, limit: int = MAX_EVIDENCE_CHARS) -> str:
    text = text.strip()
    if len(text) <= limit:
        return text
    return text[: limit - 20] + "\n...[truncated]..."


def _now_iso() -> str:
    return dt.datetime.now(dt.timezone.utc).replace(microsecond=0).isoformat().replace("+00:00", "Z")


def _parse_bool_prop(val: str) -> Optional[bool]:
    v = val.strip().lower()
    if v in ("1", "true", "yes"):
        return True
    if v in ("0", "false", "no"):
        return False
    return None


def read_host_cpu_flags(cpuinfo_path: str = "/proc/cpuinfo") -> Optional[List[str]]:
    """Read x86/x86_64 CPU ISA flags from /proc/cpuinfo (None if unreadable)."""
    try:
        text = Path(cpuinfo_path).read_text(encoding="utf-8", errors="replace")
    except OSError:
        return None
    for line in text.splitlines():
        if line.lower().startswith(("flags", "features")) and ":" in line:
            _, rhs = line.split(":", 1)
            return sorted({tok.strip().lower() for tok in rhs.split() if tok.strip()})
    return None


def inspect_host_cpu(cpuinfo_path: str = "/proc/cpuinfo") -> Dict[str, object]:
    """Read structured host CPU metadata & ISA flags from /proc/cpuinfo."""
    try:
        text = Path(cpuinfo_path).read_text(encoding="utf-8", errors="replace")
    except OSError:
        return {"available": False}
    vendor_id = ""
    model_name = ""
    cpu_family: Optional[int] = None
    flags: set[str] = set()
    for line in text.splitlines():
        if ":" not in line:
            continue
        k, v = line.split(":", 1)
        key = k.strip().lower()
        val = v.strip()
        if not vendor_id and key in ("vendor_id", "cpu implementer"):
            vendor_id = val
        elif not model_name and key in ("model name", "hardware"):
            model_name = val
        elif cpu_family is None and key == "cpu family":
            try:
                cpu_family = int(val)
            except ValueError:
                pass
        elif not flags and key in ("flags", "features"):
            flags = {tok.strip().lower() for tok in val.split() if tok.strip()}
        if vendor_id and model_name and cpu_family is not None and flags:
            break

    missing_base = [f for f in REQUIRED_BRIDGE_CPU_FLAGS if f not in flags]
    missing_libndk_arm32 = [
        f for f in (*REQUIRED_BRIDGE_CPU_FLAGS, *REQUIRED_LIBNDK_ARM32_CPU_FLAGS) if f not in flags
    ]
    is_amd = vendor_id == "AuthenticAMD"
    has_bmi2 = "bmi2" in flags
    teto_fast_bmi2 = bool(has_bmi2 and (not is_amd or (cpu_family is not None and cpu_family >= 25)))
    return {
        "available": True,
        "vendor_id": vendor_id or "unknown",
        "model_name": model_name or "unknown",
        "cpu_family": cpu_family,
        "hypervisor": "hypervisor" in flags,
        "ssse3": "ssse3" in flags,
        "sse4_1": "sse4_1" in flags,
        "sse4_2": "sse4_2" in flags,
        "popcnt": "popcnt" in flags,
        "movbe": "movbe" in flags,
        **{f: (f in flags) for f in OPTIONAL_BRIDGE_CPU_FLAGS},
        "teto_fast_bmi2": teto_fast_bmi2,
        "arm_bridge_isa_ready": len(missing_base) == 0,
        "libndk_arm32_isa_ready": len(missing_libndk_arm32) == 0,
        "missing_arm_bridge_flags": missing_base,
        "missing_libndk_arm32_flags": missing_libndk_arm32,
    }


def validate_package_name(package: str) -> str:
    if not re.fullmatch(r"[A-Za-z][A-Za-z0-9_]*(\.[A-Za-z][A-Za-z0-9_]*)+", package):
        raise ValueError(f"invalid Android package name: {package!r}")
    return package


def validate_component(component: str) -> str:
    if not re.fullmatch(r"[A-Za-z0-9_.$]+/[A-Za-z0-9_.$]+", component):
        raise ValueError(f"invalid Android component name: {component!r}")
    return component


def _package_matches(text: str, package: str) -> bool:
    """Match an Android package name without partial prefix collisions (e.g. app vs app2)."""
    return bool(
        re.search(
            r"(?<![A-Za-z0-9_.])" + re.escape(package) + r"(?=$|[/:,\s)\]}\"']|\.[A-Z])",
            text,
        )
    )


def _extract_named_packages(text: str) -> List[str]:
    """Extract explicit process/package ownership names from Android crash/ANR lines."""
    pkgs: List[str] = []
    for pat in (
        r">>>\s*(" + _PKG_TOKEN_RE + r"(?::[A-Za-z0-9_.-]+)?)\s*<<<",
        r"\bProcess:\s*(" + _PKG_TOKEN_RE + r"(?::[A-Za-z0-9_.-]+)?)",
        r"\bANR in\s+(" + _PKG_TOKEN_RE + r"(?::[A-Za-z0-9_.-]+)?)",
        r"\bpid\s+\d+\s*\((" + _PKG_TOKEN_RE + r"(?::[A-Za-z0-9_.-]+)?)\)",
        r"\btid\s+\d+\s*\((" + _PKG_TOKEN_RE + r"(?::[A-Za-z0-9_.-]+)?)\)",
    ):
        for m in re.finditer(pat, text):
            pkgs.append(m.group(1).split(":", 1)[0])
    return pkgs


def _extract_pids_from_line(line: str) -> Tuple[Optional[str], List[str]]:
    """Return (explicit_pid, all_pid_tid_tokens) extracted from a logcat line."""
    explicit_pid: Optional[str] = None
    tokens: List[str] = []

    m_tt = _THREADTIME_PID_RE.match(line)
    if m_tt:
        explicit_pid = m_tt.group(1)
        tokens.extend([m_tt.group(1), m_tt.group(2)])

    for m in re.finditer(r"\bpid[:\s]+(\d+)\b", line, re.IGNORECASE):
        if explicit_pid is None:
            explicit_pid = m.group(1)
        tokens.append(m.group(1))

    for m in re.finditer(r"\btid[:\s]+(\d+)\b", line, re.IGNORECASE):
        tokens.append(m.group(1))

    return (explicit_pid, tokens)


def _pid_matches(text: str, pids: Sequence[str]) -> bool:
    if not pids:
        return False
    pid_set = {str(p).strip() for p in pids if str(p).strip()}
    if not pid_set:
        return False
    for line in text.splitlines():
        _, tokens = _extract_pids_from_line(line)
        if any(tok in pid_set for tok in tokens):
            return True
    return False


def _contiguous_block(lines: List[str], idx: int, kind: str) -> str:
    """Extract contiguous crash block lines belonging to the same event as `idx`."""
    n = len(lines)
    start = idx
    end = idx + 1
    if kind == "debug":
        while start > 0 and _DEBUG_LINE_RE.search(lines[start - 1]):
            if "*** *** ***" in lines[start]:
                break
            start -= 1
        while end < n and _DEBUG_LINE_RE.search(lines[end]):
            if "*** *** ***" in lines[end]:
                break
            end += 1
    elif kind == "runtime":
        while start > 0 and _ANDROID_RUNTIME_LINE_RE.search(lines[start - 1]):
            if "FATAL EXCEPTION" in lines[start]:
                break
            start -= 1
        while end < n and _ANDROID_RUNTIME_LINE_RE.search(lines[end]):
            if "FATAL EXCEPTION" in lines[end]:
                break
            end += 1
    else:
        start = max(0, idx - 2)
        end = min(n, idx + 3)
    return "\n".join(lines[start:end])


def _line_matches_scope(
    lines: List[str],
    idx: int,
    package: Optional[str],
    pids: Optional[Sequence[str]],
    *,
    allow_unattributed: bool,
) -> bool:
    """Determine whether logcat line `idx` belongs to the target package/PIDs."""
    if package is None and not pids:
        return True

    line = lines[idx]
    pid_set = {str(p).strip() for p in (pids or ()) if str(p).strip()}

    # 1. Direct match on the line itself
    if package and _package_matches(line, package):
        return True
    if pid_set and _pid_matches(line, pid_set):
        return True

    # 2. Check if the line itself explicitly names a different package
    line_pkgs = _extract_named_packages(line)
    if package and line_pkgs and not any(p == package for p in line_pkgs):
        return False

    # 3. Inspect same-block context (DEBUG / AndroidRuntime / neighboring crash lines)
    if _DEBUG_LINE_RE.search(line):
        block = _contiguous_block(lines, idx, "debug")
    elif _ANDROID_RUNTIME_LINE_RE.search(line):
        block = _contiguous_block(lines, idx, "runtime")
    else:
        block = _contiguous_block(lines, idx, "local")

    # For non-block lines, only check block attribution on related crash/runtime lines
    block_pkgs = _extract_named_packages(block)
    if package:
        if any(p == package for p in block_pkgs):
            return True
        if block_pkgs and not any(p == package for p in block_pkgs):
            return False
        if _DEBUG_LINE_RE.search(line) or _ANDROID_RUNTIME_LINE_RE.search(line):
            if _package_matches(block, package):
                return True

    if pid_set:
        if _DEBUG_LINE_RE.search(line) or _ANDROID_RUNTIME_LINE_RE.search(line):
            if _pid_matches(block, pid_set):
                return True
        explicit_pid, all_tokens = _extract_pids_from_line(line)
        # If line carries an explicit PID/TID (and isn't a crash_dump DEBUG line), reject mismatches
        if explicit_pid and explicit_pid not in pid_set and not _DEBUG_LINE_RE.search(line):
            return False
        if not explicit_pid and all_tokens and not any(t in pid_set for t in all_tokens):
            return False
        # In DEBUG blocks, check pid: <N>
        if _DEBUG_LINE_RE.search(line):
            m_dbg_pid = re.search(r"\bpid:\s*(\d+)\b", block)
            if m_dbg_pid and m_dbg_pid.group(1) not in pid_set:
                return False

    return allow_unattributed


def detect_anr(logcat: str, package: Optional[str] = None) -> List[str]:
    lines = logcat.splitlines()
    hits: List[str] = []
    for idx, line in enumerate(lines):
        has_anr_in = "ANR in " in line
        has_anr_text = "Application Not Responding" in line
        if not (has_anr_in or has_anr_text):
            continue
        if package is None:
            hits.append(line.strip())
            continue
        if has_anr_in:
            m = re.search(r"ANR in\s+(" + _PKG_TOKEN_RE + r"(?::[A-Za-z0-9_.-]+)?)", line)
            if m:
                anr_pkg = m.group(1).split(":", 1)[0]
                if anr_pkg == package:
                    hits.append(line.strip())
                continue
        if _package_matches(line, package):
            hits.append(line.strip())
            continue
        # Within 2 lines before or after, unless another package explicitly owns the ANR
        window = "\n".join(lines[max(0, idx - 2) : idx + 3])
        named = _extract_named_packages(window)
        if named and not any(p == package for p in named):
            continue
        if _package_matches(window, package):
            hits.append(line.strip())
    return hits


def detect_native_crashes(
    logcat: str,
    package: Optional[str] = None,
    pids: Optional[Sequence[str]] = None,
) -> List[str]:
    lines = logcat.splitlines()
    hits: List[str] = []
    for idx, line in enumerate(lines):
        if not _NATIVE_CRASH_RE.search(line):
            continue
        if _line_matches_scope(lines, idx, package, pids, allow_unattributed=True):
            hits.append(line.strip())
    return hits


def detect_native_bridge_errors(
    logcat: str,
    package: Optional[str] = None,
    pids: Optional[Sequence[str]] = None,
) -> List[str]:
    lines = logcat.splitlines()
    hits: List[str] = []
    for idx, line in enumerate(lines):
        if not _NATIVE_BRIDGE_ERROR_RE.search(line):
            continue
        if _GLOBAL_BRIDGE_ERROR_RE.search(line):
            # Global bridge/install errors still respect explicit foreign package ownership
            named = _extract_named_packages(line)
            if package and named and not any(p == package for p in named):
                continue
            hits.append(line.strip())
            continue
        if _line_matches_scope(lines, idx, package, pids, allow_unattributed=True):
            hits.append(line.strip())
    return hits


def detect_jni_errors(
    logcat: str,
    package: Optional[str] = None,
    pids: Optional[Sequence[str]] = None,
) -> List[str]:
    """Detect JNI CheckJNI / PendingException / RegisterNatives crash lines scoped to target."""
    lines = logcat.splitlines()
    hits: List[str] = []
    for idx, line in enumerate(lines):
        if not _JNI_ERROR_RE.search(line):
            continue
        if _line_matches_scope(lines, idx, package, pids, allow_unattributed=True):
            hits.append(line.strip())
    return hits


def detect_java_exceptions(logcat: str, package: Optional[str] = None) -> List[str]:
    lines = logcat.splitlines()
    hits: List[str] = []
    for idx, line in enumerate(lines):
        if "FATAL EXCEPTION" not in line and "E AndroidRuntime:" not in line and "E/AndroidRuntime" not in line:
            continue
        if package is None:
            hits.append(line.strip())
            continue
        block = _contiguous_block(lines, idx, "runtime")
        named = _extract_named_packages(block)
        if named:
            if any(p == package for p in named):
                hits.append(line.strip())
            continue
        if _package_matches(block, package):
            hits.append(line.strip())
    return hits


def parse_pss_kb(meminfo: str) -> Optional[int]:
    m = re.search(r"TOTAL(?:\s+PSS)?:\s*(\d+)", meminfo)
    if m:
        return int(m.group(1))
    m2 = re.search(r"TOTAL\s+(\d+)", meminfo)
    if m2:
        return int(m2.group(1))
    return None


def parse_cpu_percent(top_output: str, package: str, pid: Optional[str] = None) -> Optional[float]:
    pid_clean = pid.strip() if pid else None
    for line in top_output.splitlines():
        pid_match = bool(pid_clean and re.match(r"^\s*" + re.escape(pid_clean) + r"\b", line))
        pkg_match = package in line
        dumpsys_pid_match = bool(pid_clean and re.search(r"%\s+" + re.escape(pid_clean) + r"/", line))
        if not (pid_match or pkg_match or dumpsys_pid_match):
            continue
        # Match typical Android toybox `top -b -n 1` columns: PID USER PR NI VIRT RES SHR S %CPU %MEM TIME+ ARGS
        m = re.search(r"\b[SRDZT]\s+(\d+(?:\.\d+)?)\s+\d+(?:\.\d+)?\s+", line)
        if m:
            return float(m.group(1))
        # Fallback for `dumpsys cpuinfo` style: `12% 1234/com.example.app:`
        if pid_clean:
            m_dp = re.search(r"(\d+(?:\.\d+)?)%\s+" + re.escape(pid_clean) + r"/", line)
            if m_dp:
                return float(m_dp.group(1))
        m2 = re.search(r"(\d+(?:\.\d+)?)%\s+\d+/" + re.escape(package), line)
        if m2:
            return float(m2.group(1))
    return None


def parse_package_abi(dumpsys_package_output: str) -> Tuple[Optional[str], bool]:
    """Return (primaryCpuAbi_or_None, field_was_seen) from `dumpsys package <pkg>`."""
    m = re.search(r"\bprimaryCpuAbi=([^\s]+)", dumpsys_package_output)
    if not m:
        return (None, False)
    val = m.group(1).strip()
    if val.lower() in ("null", "none", ""):
        return (None, True)
    return (val, True)


def _abi_bridge_so_present(
    abi: str,
    native_bridge_prop: str,
    libndk_arm32: bool,
    libndk_arm64: bool,
    libhoudini_arm32: bool,
    libhoudini_arm64: bool,
    libberberis_arm64: bool = False,
) -> bool:
    prop = native_bridge_prop.strip().lower()
    is_arm32 = abi in ("armeabi-v7a", "armeabi")
    if "ndk_translation" in prop:
        return libndk_arm32 if is_arm32 else libndk_arm64
    if "houdini" in prop:
        return libhoudini_arm32 if is_arm32 else libhoudini_arm64
    if "berberis" in prop:
        return False if is_arm32 else libberberis_arm64
    return (libndk_arm32 or libhoudini_arm32) if is_arm32 else (libndk_arm64 or libhoudini_arm64 or libberberis_arm64)


def _abi_exec_enabled(
    abi: str,
    bridge_exec: Optional[bool],
    vendor_exec: Optional[bool],
    vendor_exec64: Optional[bool],
    bridge_exec64: Optional[bool] = None,
    native_bridge_prop: str = "",
) -> bool:
    is_arm32 = abi in ("armeabi-v7a", "armeabi")
    if "berberis" in native_bridge_prop.strip().lower():
        # Teto/Berberis is ARM64-only and uses ART RegisterNatives hook with exec/exec64=0.
        return not is_arm32
    if is_arm32:
        if bridge_exec is False or vendor_exec is False:
            return False
        return (bridge_exec is True) or (vendor_exec is True)
    # ARM64 (arm64-v8a): prefer dedicated 64-bit properties so 32-bit exec never conflates with 64-bit.
    if bridge_exec64 is False or vendor_exec64 is False:
        return False
    if bridge_exec64 is True or vendor_exec64 is True:
        return True
    if bridge_exec64 is None and vendor_exec64 is None:
        return bridge_exec is True
    return False


def _is_x86_host_abilist(abilist: Sequence[str]) -> bool:
    return any(a in ("x86", "x86_64") for a in abilist)


def _describe_bridge_missing_reason(abi: str, health: RuntimeHealth) -> str:
    reasons: List[str] = []
    abi_supported = health.supports_arm32 if abi in ("armeabi-v7a", "armeabi") else health.supports_arm64
    if not abi_supported:
        reasons.append(f"ABI {abi} not advertised in ro.product.cpu.abilist ({health.abilist})")
    if not health.native_bridge_prop or health.native_bridge_prop.strip() == "0":
        reasons.append("ro.dalvik.vm.native.bridge is unset/disabled")
    if not _abi_exec_enabled(
        abi,
        health.bridge_exec_enabled,
        health.vendor_bridge_exec_enabled,
        health.vendor_bridge_exec64_enabled,
        health.bridge_exec64_enabled,
        health.native_bridge_prop,
    ):
        reasons.append(
            f"native bridge exec disabled for {abi} "
            f"(exec={health.bridge_exec_enabled}, exec64={health.bridge_exec64_enabled}, "
            f"vendor_exec={health.vendor_bridge_exec_enabled}, "
            f"vendor_exec64={health.vendor_bridge_exec64_enabled})"
        )
    if not _abi_bridge_so_present(
        abi,
        health.native_bridge_prop,
        health.libndk_arm32_present,
        health.libndk_arm64_present,
        health.libhoudini_arm32_present,
        health.libhoudini_arm64_present,
        health.libberberis_arm64_present,
    ):
        lib_dir = "/system/lib" if abi in ("armeabi-v7a", "armeabi") else "/system/lib64"
        lib_name = health.native_bridge_prop or "libndk_translation.so"
        reasons.append(f"bridge library {lib_dir}/{lib_name} absent")
    return "; ".join(reasons) or f"Native bridge unavailable for {abi}"


def _missing_cpu_flags(
    host_cpu_flags: Optional[Sequence[str]],
    *,
    abi: Optional[str] = None,
    native_bridge_prop: str = "",
) -> List[str]:
    if host_cpu_flags is None:
        return []
    flag_set = {f.strip().lower() for f in host_cpu_flags if f and f.strip()}
    required: List[str] = list(REQUIRED_BRIDGE_CPU_FLAGS)
    prop_low = native_bridge_prop.strip().lower()
    if abi in ("armeabi-v7a", "armeabi") and (not prop_low or "ndk_translation" in prop_low):
        required.extend(REQUIRED_LIBNDK_ARM32_CPU_FLAGS)
    return [f for f in required if f not in flag_set]


def classify_crash_root_cause(
    abi: str,
    health: Optional[RuntimeHealth],
    logcat: str,
    package: Optional[str] = None,
    package_abi: Optional[str] = None,
    host_cpu_flags: Optional[Sequence[str]] = None,
    pids: Optional[Sequence[str]] = None,
) -> Optional[Dict[str, str]]:
    """Classify a crash or bridge unavailability into 1 of 7 strict-priority categories.

    Priority order:
      1. no_bridge
      2. bridge_failed_to_load
      3. abi_unsupported
      4. missing_native_lib_dep
      5. linker_error
      6. bridge_crash_during_translation
      7. app_specific_crash
    Returns None when bridge is ready and no crash/error signatures are present.
    """
    lines = logcat.splitlines() if logcat else []
    missing_flags = _missing_cpu_flags(
        host_cpu_flags,
        abi=abi,
        native_bridge_prop=health.native_bridge_prop if health is not None else "",
    )

    def _matching_lines(pattern: re.Pattern[str], scoped: bool = True) -> List[str]:
        out: List[str] = []
        for idx, line in enumerate(lines):
            if not pattern.search(line):
                continue
            if not scoped or _GLOBAL_BRIDGE_ERROR_RE.search(line):
                named = _extract_named_packages(line)
                if package and named and not any(p == package for p in named):
                    continue
                out.append(line.strip())
            elif _line_matches_scope(lines, idx, package, pids, allow_unattributed=True):
                out.append(line.strip())
        return out

    # Priority 1: no_bridge
    if health is not None and (_is_x86_host_abilist(health.abilist) or not health.abilist):
        nb_prop_ok = bool(health.native_bridge_prop and health.native_bridge_prop.strip() != "0")
        exec_ok = _abi_exec_enabled(
            abi,
            health.bridge_exec_enabled,
            health.vendor_bridge_exec_enabled,
            health.vendor_bridge_exec64_enabled,
            health.bridge_exec64_enabled,
            health.native_bridge_prop,
        )
        so_ok = _abi_bridge_so_present(
            abi,
            health.native_bridge_prop,
            health.libndk_arm32_present,
            health.libndk_arm64_present,
            health.libhoudini_arm32_present,
            health.libhoudini_arm64_present,
            health.libberberis_arm64_present,
        )
        if not nb_prop_ok or not exec_ok or not so_ok:
            reasons: List[str] = []
            if not nb_prop_ok:
                reasons.append("ro.dalvik.vm.native.bridge is not configured")
            if not so_ok:
                lib_dir = "/system/lib" if abi in ("armeabi-v7a", "armeabi") else "/system/lib64"
                lib_name = health.native_bridge_prop or "libndk_translation.so"
                reasons.append(f"{lib_dir}/{lib_name} is missing")
            if not exec_ok:
                reasons.append(f"native bridge exec property is disabled for {abi}")
            return {
                "category": "no_bridge",
                "reason": "; ".join(reasons),
                "evidence": _cap(
                    f"abi={abi} native_bridge={health.native_bridge_prop!r} "
                    f"libndk_arm32={health.libndk_arm32_present} libndk_arm64={health.libndk_arm64_present} "
                    f"libberberis_arm64={health.libberberis_arm64_present} "
                    f"exec={health.bridge_exec_enabled} exec64={health.bridge_exec64_enabled} "
                    f"vendor_exec={health.vendor_bridge_exec_enabled} "
                    f"vendor_exec64={health.vendor_bridge_exec64_enabled}"
                ),
            }

    # Priority 2: bridge_failed_to_load
    bridge_load_hits = _matching_lines(_RC_BRIDGE_LOAD_FAIL_RE, scoped=True)
    if bridge_load_hits:
        reason = "Native bridge library is configured but failed to initialize/load in Android runtime"
        if missing_flags:
            reason += f" (host CPU missing ISA flags: {', '.join(missing_flags)})"
        return {
            "category": "bridge_failed_to_load",
            "reason": reason,
            "evidence": _cap("\n".join(bridge_load_hits[:8])),
        }

    # Priority 3: abi_unsupported
    abi_hits = _matching_lines(_RC_ABI_UNSUPPORTED_RE, scoped=True)
    if abi_hits:
        return {
            "category": "abi_unsupported",
            "reason": f"ELF architecture / ABI mismatch or unsupported ABI for {abi}",
            "evidence": _cap("\n".join(abi_hits[:8])),
        }
    if health is not None:
        abi_supported = health.supports_arm32 if abi in ("armeabi-v7a", "armeabi") else health.supports_arm64
        if not abi_supported:
            return {
                "category": "abi_unsupported",
                "reason": f"ABI {abi} is not advertised in ro.product.cpu.abilist ({health.abilist})",
                "evidence": _cap(f"abilist={health.abilist}"),
            }
        if package_abi and health.abilist and package_abi not in health.abilist:
            return {
                "category": "abi_unsupported",
                "reason": f"Package primaryCpuAbi={package_abi!r} is not supported by container abilist ({health.abilist})",
                "evidence": _cap(f"package_abi={package_abi} abilist={health.abilist}"),
            }

    # Priority 4: missing_native_lib_dep
    missing_dep_hits = _matching_lines(_RC_MISSING_NATIVE_LIB_RE, scoped=True)
    if missing_dep_hits:
        return {
            "category": "missing_native_lib_dep",
            "reason": "Application failed to load a required native shared library dependency",
            "evidence": _cap("\n".join(missing_dep_hits[:8])),
        }

    # Priority 5: linker_error
    linker_hits = _matching_lines(_RC_LINKER_ERROR_RE, scoped=True)
    if linker_hits:
        return {
            "category": "linker_error",
            "reason": "Android bionic linker failed (missing symbol, namespace restriction, or ELF link error)",
            "evidence": _cap("\n".join(linker_hits[:8])),
        }

    # Priority 6: bridge_crash_during_translation
    bridge_crash_hits = _matching_lines(_RC_BRIDGE_TRANSLATION_CRASH_RE, scoped=True)
    native_crashes = detect_native_crashes(logcat, package=package, pids=pids)
    jni_hits = detect_jni_errors(logcat, package=package, pids=pids)
    sigill_with_missing_isa = bool(
        missing_flags
        and any(re.search(r"\bSIGILL\b", ln, re.IGNORECASE) for ln in native_crashes)
    )
    if bridge_crash_hits or sigill_with_missing_isa:
        evidence_lines = bridge_crash_hits if bridge_crash_hits else native_crashes
        reason = "Native bridge crashed during ARM instruction/syscall translation"
        if missing_flags:
            reason += f" (host CPU missing ISA flags: {', '.join(missing_flags)})"
        return {
            "category": "bridge_crash_during_translation",
            "reason": reason,
            "evidence": _cap("\n".join(evidence_lines[:8])),
        }

    # Priority 7: app_specific_crash
    java_hits = detect_java_exceptions(logcat, package)
    anr_hits = detect_anr(logcat, package)
    app_hits = native_crashes + jni_hits + java_hits + anr_hits
    if app_hits:
        if native_crashes:
            reason = "Application crashed in app/native code with no native bridge fault signature"
        elif jni_hits:
            reason = "Application aborted due to JNI error (CheckJNI / PendingException / RegisterNatives)"
        elif java_hits:
            reason = "Application threw an uncaught Java/Kotlin exception"
        else:
            reason = "Application became unresponsive (ANR)"
        return {
            "category": "app_specific_crash",
            "reason": reason,
            "evidence": _cap("\n".join(app_hits[:8])),
        }

    return None


def _adb_cmd(adb_bin: str, serial: Optional[str], *args: str) -> List[str]:
    cmd = [adb_bin]
    if serial:
        cmd.extend(["-s", serial])
    cmd.extend(args)
    return cmd


def _transport_shell_cmd(
    transport: str,
    transport_bin: str,
    serial: Optional[str],
    *args: str,
) -> List[str]:
    if transport == "waydroid-shell":
        return [transport_bin, "shell", "--", *args]
    # `adb shell` joins arguments into `/system/bin/sh -c`, so quote tokens like `Main$Inner`.
    quoted_args = [shlex.quote(arg) for arg in args]
    return _adb_cmd(transport_bin, serial, "shell", *quoted_args)


def _transport_shell_expr_cmd(
    transport: str,
    transport_bin: str,
    serial: Optional[str],
    expr: str,
) -> List[str]:
    if transport == "waydroid-shell":
        return [transport_bin, "shell", "--", "sh", "-c", expr]
    return _adb_cmd(transport_bin, serial, "shell", expr)


def _transport_logcat_cmd(
    transport: str,
    transport_bin: str,
    serial: Optional[str],
    *args: str,
) -> List[str]:
    if transport == "waydroid-shell":
        return [transport_bin, "shell", "--", "logcat", *args]
    return _adb_cmd(transport_bin, serial, "logcat", *args)


def check_runtime_health(
    runner: CommandRunner,
    adb_bin: str = "adb",
    serial: Optional[str] = None,
    timeout: float = 10.0,
    adb_path_resolver: Callable[[str], Optional[str]] = shutil.which,
    transport: str = "auto",
    waydroid_bin: str = "waydroid",
    waydroid_path_resolver: Optional[Callable[[str], Optional[str]]] = None,
) -> RuntimeHealth:
    if transport not in VALID_TRANSPORTS:
        raise ValueError(f"invalid transport {transport!r}; expected one of {VALID_TRANSPORTS}")

    errors: List[str] = []
    wd_resolver = waydroid_path_resolver if waydroid_path_resolver is not None else adb_path_resolver

    resolved_adb: Optional[str] = None
    resolved_wd: Optional[str] = None
    adb_available = False
    waydroid_available = False
    active_transport = "none"
    active_bin = ""

    # Step 1: Probe ADB if allowed
    if transport in ("auto", "adb"):
        resolved_adb = adb_path_resolver(adb_bin)
        if resolved_adb:
            adb_available = True
            prefix = _adb_cmd(resolved_adb, serial)
            rc, out, err, timed_out = runner(prefix + ["get-state"], timeout)
            if not timed_out and rc == 0 and "device" in out.strip().splitlines():
                active_transport = "adb"
                active_bin = resolved_adb
            else:
                errors.append(_cap(f"adb device unavailable (rc={rc}, timed_out={timed_out}): {err or out}"))
        else:
            errors.append(f"{adb_bin} binary not found in PATH")

    # Step 2: Probe waydroid-shell if requested or if auto fell back
    if active_transport == "none" and transport in ("auto", "waydroid-shell"):
        resolved_wd = wd_resolver(waydroid_bin)
        if resolved_wd:
            waydroid_available = True
            rc_st, out_st, err_st, to_st = runner([resolved_wd, "status"], timeout)
            running = (
                not to_st
                and rc_st == 0
                and bool(re.search(r"\bRUNNING\b", out_st, re.IGNORECASE))
            )
            if running:
                active_transport = "waydroid-shell"
                active_bin = resolved_wd
                # Clear non-fatal adb fallback errors once waydroid-shell connects
                errors.clear()
            else:
                errors.append(
                    _cap(f"waydroid container/session not running (rc={rc_st}, timed_out={to_st}): {err_st or out_st}")
                )
        else:
            errors.append(f"{waydroid_bin} binary not found in PATH")
    elif active_transport == "adb":
        if waydroid_path_resolver is not None:
            waydroid_available = bool(waydroid_path_resolver(waydroid_bin))
        elif adb_path_resolver is shutil.which:
            waydroid_available = bool(shutil.which(waydroid_bin))

    if active_transport == "none":
        return RuntimeHealth(
            adb_available=adb_available,
            device_connected=False,
            boot_completed=False,
            abilist=[],
            native_bridge_prop="",
            libndk_present=False,
            supports_arm32=False,
            supports_arm64=False,
            errors=errors,
            transport="none",
            transport_bin="",
            waydroid_available=waydroid_available,
        )

    def getprop(name: str) -> str:
        r, o, _, to = runner(_transport_shell_cmd(active_transport, active_bin, serial, "getprop", name), timeout)
        return "" if (to or r != 0) else o.strip()

    def file_present(path: str) -> bool:
        r, o, _, to = runner(
            _transport_shell_expr_cmd(
                active_transport,
                active_bin,
                serial,
                f"test -e {path} && echo PRESENT || echo ABSENT",
            ),
            timeout,
        )
        return (not to and r == 0 and "PRESENT" in o and "ABSENT" not in o)

    boot = getprop("sys.boot_completed") == "1"
    abilist_raw = getprop("ro.product.cpu.abilist")
    abilist = [a.strip() for a in abilist_raw.split(",") if a.strip()]
    nb_prop = getprop("ro.dalvik.vm.native.bridge")
    bridge_exec_enabled = _parse_bool_prop(getprop("ro.enable.native.bridge.exec"))
    bridge_exec64_enabled = _parse_bool_prop(getprop("ro.enable.native.bridge.exec64"))
    vendor_bridge_exec_enabled = _parse_bool_prop(getprop("ro.vendor.enable.native.bridge.exec"))
    vendor_bridge_exec64_enabled = _parse_bool_prop(getprop("ro.vendor.enable.native.bridge.exec64"))
    isa_arm = getprop("ro.dalvik.vm.isa.arm")
    isa_arm64 = getprop("ro.dalvik.vm.isa.arm64")
    ndk_translation_mode = getprop("ndk_translation.mode")

    libndk_arm32_present = file_present("/system/lib/libndk_translation.so")
    libndk_arm64_present = file_present("/system/lib64/libndk_translation.so")
    libhoudini_arm32_present = file_present("/system/lib/libhoudini.so")
    libhoudini_arm64_present = file_present("/system/lib64/libhoudini.so")
    libberberis_arm64_present = file_present("/system/lib64/libberberis_arm64.so")
    libndk_present = libndk_arm32_present or libndk_arm64_present

    binfmt_misc_entries: Dict[str, bool] = {
        "arm_exe": False,
        "arm_dyn": False,
        "arm64_exe": False,
        "arm64_dyn": False,
    }
    rc_bf, out_bf, _, to_bf = runner(
        _transport_shell_expr_cmd(
            active_transport,
            active_bin,
            serial,
            "for e in arm_exe arm_dyn arm64_exe arm64_dyn; do "
            'test -e "/proc/sys/fs/binfmt_misc/$e" && echo "$e=1" || echo "$e=0"; '
            "done",
        ),
        timeout,
    )
    if not to_bf and rc_bf == 0:
        for line in out_bf.splitlines():
            if "=" in line:
                k, v = line.strip().split("=", 1)
                if k in binfmt_misc_entries:
                    binfmt_misc_entries[k] = v.strip() == "1"

    supports_arm32 = any(a in abilist for a in ("armeabi-v7a", "armeabi"))
    supports_arm64 = "arm64-v8a" in abilist

    if _is_x86_host_abilist(abilist) or not abilist:
        nb_prop_ok = bool(nb_prop and nb_prop.strip() != "0")
        bridge_ready_arm32 = (
            supports_arm32
            and nb_prop_ok
            and _abi_exec_enabled(
                "armeabi-v7a",
                bridge_exec_enabled,
                vendor_bridge_exec_enabled,
                vendor_bridge_exec64_enabled,
                bridge_exec64_enabled,
                nb_prop,
            )
            and _abi_bridge_so_present(
                "armeabi-v7a",
                nb_prop,
                libndk_arm32_present,
                libndk_arm64_present,
                libhoudini_arm32_present,
                libhoudini_arm64_present,
                libberberis_arm64_present,
            )
        )
        bridge_ready_arm64 = (
            supports_arm64
            and nb_prop_ok
            and _abi_exec_enabled(
                "arm64-v8a",
                bridge_exec_enabled,
                vendor_bridge_exec_enabled,
                vendor_bridge_exec64_enabled,
                bridge_exec64_enabled,
                nb_prop,
            )
            and _abi_bridge_so_present(
                "arm64-v8a",
                nb_prop,
                libndk_arm32_present,
                libndk_arm64_present,
                libhoudini_arm32_present,
                libhoudini_arm64_present,
                libberberis_arm64_present,
            )
        )
    else:
        # Native ARM container (no x86/x86_64 host ISA)
        bridge_ready_arm32 = supports_arm32
        bridge_ready_arm64 = supports_arm64

    if not boot:
        errors.append("Android sys.boot_completed != 1")

    return RuntimeHealth(
        adb_available=adb_available,
        device_connected=True,
        boot_completed=boot,
        abilist=abilist,
        native_bridge_prop=nb_prop,
        libndk_present=libndk_present,
        supports_arm32=supports_arm32,
        supports_arm64=supports_arm64,
        errors=errors,
        transport=active_transport,
        transport_bin=active_bin,
        waydroid_available=waydroid_available,
        libndk_arm32_present=libndk_arm32_present,
        libndk_arm64_present=libndk_arm64_present,
        libhoudini_arm32_present=libhoudini_arm32_present,
        libhoudini_arm64_present=libhoudini_arm64_present,
        libberberis_arm64_present=libberberis_arm64_present,
        binfmt_misc_entries=binfmt_misc_entries,
        bridge_exec_enabled=bridge_exec_enabled,
        bridge_exec64_enabled=bridge_exec64_enabled,
        vendor_bridge_exec_enabled=vendor_bridge_exec_enabled,
        vendor_bridge_exec64_enabled=vendor_bridge_exec64_enabled,
        isa_arm=isa_arm,
        isa_arm64=isa_arm64,
        ndk_translation_mode=ndk_translation_mode,
        bridge_ready_arm32=bridge_ready_arm32,
        bridge_ready_arm64=bridge_ready_arm64,
    )


def _make_skipped_matrix(
    abi: str,
    status: str,
    reason: str,
    root_cause: Optional[Dict[str, str]] = None,
) -> List[RowResult]:
    return [
        RowResult(
            row_id=row_id,
            description=desc,
            abi=abi,
            status=status,
            duration_ms=0,
            reason=reason,
            root_cause=dict(root_cause) if root_cause else None,
        )
        for row_id, desc in MATRIX_ROWS
    ]


def collect_crash_diagnostics(
    *,
    runner: CommandRunner,
    transport: str,
    transport_bin: str,
    serial: Optional[str],
    timeout: float,
    package: Optional[str] = None,
    pids: Optional[Sequence[str]] = None,
) -> Dict[str, object]:
    """Read-only tombstone & dmesg seccomp diagnostic collector (graceful on permission denied)."""
    diag: Dict[str, object] = {
        "tombstones_found": [],
        "matched_tombstone": None,
        "tombstone_tail": "",
        "tombstone_status": "not_checked",
        "seccomp_dmesg": [],
        "seccomp_dmesg_status": "not_checked",
    }

    # 1. List recent tombstones read-only (`ls -1t /data/tombstones`).
    rc_ls, out_ls, err_ls, to_ls = runner(
        _transport_shell_cmd(transport, transport_bin, serial, "ls", "-1t", "/data/tombstones"),
        timeout,
    )
    if to_ls:
        diag["tombstone_status"] = "timeout"
    elif rc_ls != 0:
        combined = (out_ls + "\n" + err_ls).lower()
        if "permission denied" in combined:
            diag["tombstone_status"] = "permission_denied"
        else:
            diag["tombstone_status"] = "unavailable"
    else:
        names = [
            line.strip()
            for line in out_ls.splitlines()
            if line.strip() and re.fullmatch(r"[A-Za-z0-9_.-]+", line.strip())
        ][:10]
        diag["tombstones_found"] = names
        text_candidates = [n for n in names if not n.endswith(".pb")]
        if not text_candidates:
            diag["tombstone_status"] = "empty" if not names else "binary_only"
        else:
            diag["tombstone_status"] = "no_match"
            pid_set = {str(p).strip() for p in (pids or ()) if str(p).strip()}
            for fname in text_candidates[:5]:
                rc_t, out_t, err_t, to_t = runner(
                    _transport_shell_cmd(
                        transport, transport_bin, serial, "tail", "-n", "120", f"/data/tombstones/{fname}"
                    ),
                    timeout,
                )
                if to_t:
                    diag["tombstone_status"] = "timeout"
                    break
                if rc_t != 0:
                    if "permission denied" in (out_t + err_t).lower():
                        diag["tombstone_status"] = "permission_denied"
                        break
                    continue
                pkg_ok = bool(package and _package_matches(out_t, package))
                pid_ok = bool(
                    pid_set
                    and (
                        _pid_matches(out_t, list(pid_set))
                        or any(re.search(rf"\bpid:\s*{re.escape(p)}\b", out_t) for p in pid_set)
                    )
                )
                if pkg_ok or pid_ok or (not package and not pid_set):
                    diag["matched_tombstone"] = fname
                    diag["tombstone_tail"] = _cap(out_t)
                    diag["tombstone_status"] = "matched"
                    break

    # 2. Read-only dmesg seccomp probe (`dmesg | grep -i seccomp`), graceful on EPERM.
    rc_dm, out_dm, err_dm, to_dm = runner(
        _transport_shell_expr_cmd(
            transport,
            transport_bin,
            serial,
            'out=$(dmesg 2>&1); rc=$?; if [ $rc -ne 0 ]; then echo "__DMESG_ERR__:$rc:$out"; '
            'else printf "%s\\n" "$out" | grep -i seccomp | tail -n 20; fi',
        ),
        timeout,
    )
    if to_dm:
        diag["seccomp_dmesg_status"] = "timeout"
    else:
        combined_dm = (out_dm + "\n" + err_dm).strip()
        lower_dm = combined_dm.lower()
        if combined_dm.startswith("__DMESG_ERR__:") or rc_dm not in (0, 1):
            if any(tok in lower_dm for tok in ("permission denied", "operation not permitted", "read kernel buffer failed")):
                diag["seccomp_dmesg_status"] = "permission_denied"
            else:
                diag["seccomp_dmesg_status"] = "unavailable"
        elif any(tok in lower_dm for tok in ("permission denied", "operation not permitted", "read kernel buffer failed")):
            diag["seccomp_dmesg_status"] = "permission_denied"
        else:
            seccomp_lines = [
                ln.strip()
                for ln in out_dm.splitlines()
                if ln.strip() and "seccomp" in ln.lower()
            ][:20]
            diag["seccomp_dmesg"] = seccomp_lines
            diag["seccomp_dmesg_status"] = "ok"

    return diag


def _run_abi_matrix(
    *,
    abi: str,
    package: Optional[str],
    component: Optional[str],
    health: RuntimeHealth,
    runner: CommandRunner,
    adb_bin: str,
    serial: Optional[str],
    timeout: float,
    allow_container_restart: bool,
    soak_seconds: float,
    waydroid_bin: str = "waydroid",
    settle_seconds: float = 0.0,
    host_cpu_flags: Optional[Sequence[str]] = None,
    background_starter: Optional[BackgroundStarter] = None,
    collect_crash_artifacts: Optional[bool] = None,
) -> Tuple[List[RowResult], Optional[Dict[str, object]]]:
    if not health.is_runtime_ready():
        reason = "; ".join(health.errors) or "Android runtime unavailable"
        return _make_skipped_matrix(abi, "INFRASTRUCTURE_FAILURE", reason), None

    if not health.is_bridge_ready(abi):
        rc_obj = classify_crash_root_cause(
            abi=abi,
            health=health,
            logcat="",
            package=package,
            host_cpu_flags=host_cpu_flags,
        )
        return (
            _make_skipped_matrix(
                abi,
                "BRIDGE_UNAVAILABLE",
                _describe_bridge_missing_reason(abi, health),
                root_cause=rc_obj,
            ),
            None,
        )

    if not package:
        return _make_skipped_matrix(abi, "SKIPPED", f"No target package provided for {abi}"), None

    validate_package_name(package)
    if component:
        validate_component(component)

    active_transport = health.transport
    active_bin = health.transport_bin or (waydroid_bin if active_transport == "waydroid-shell" else adb_bin)

    results: List[RowResult] = []
    desc_map = dict(MATRIX_ROWS)
    captured_pids: List[str] = []
    latest_pid: Optional[str] = None

    def record_pid(pid_val: Optional[str]) -> None:
        nonlocal latest_pid
        if pid_val:
            latest_pid = pid_val
            if pid_val not in captured_pids:
                captured_pids.append(pid_val)

    def shell(*args: str, row_timeout: Optional[float] = None) -> CommandResult:
        return runner(
            _transport_shell_cmd(active_transport, active_bin, serial, *args),
            row_timeout if row_timeout is not None else timeout,
        )

    def shell_expr(expr: str, row_timeout: Optional[float] = None) -> CommandResult:
        return runner(
            _transport_shell_expr_cmd(active_transport, active_bin, serial, expr),
            row_timeout if row_timeout is not None else timeout,
        )

    def logcat_cmd(*args: str, row_timeout: Optional[float] = None) -> CommandResult:
        return runner(
            _transport_logcat_cmd(active_transport, active_bin, serial, *args),
            row_timeout if row_timeout is not None else timeout,
        )

    def getprop(name: str) -> str:
        rc_g, out_g, _, to_g = shell("getprop", name)
        return "" if (to_g or rc_g != 0) else out_g.strip()

    # Record Android device timestamp before running this ABI matrix to isolate logcat
    logcat_since: Optional[str] = None
    if active_transport == "waydroid-shell":
        rc_ts, out_ts, _, to_ts = shell("date", "+%m-%d %H:%M:%S.000")
    else:
        rc_ts, out_ts, _, to_ts = shell_expr("date '+%m-%d %H:%M:%S.000'")
    if not to_ts and rc_ts == 0:
        candidate_ts = out_ts.strip()
        if _LOGCAT_TS_RE.match(candidate_ts):
            logcat_since = candidate_ts

    # Inspect target package's primaryCpuAbi so we never falsely claim ARM coverage on x86/x86_64
    package_abi: Optional[str] = None
    package_abi_seen = False
    abi_warning: Optional[str] = None
    arm_coverage_verified: Optional[bool] = None
    rc_pkg, out_pkg, _, to_pkg = shell("dumpsys", "package", package)
    if not to_pkg and rc_pkg == 0 and out_pkg:
        package_abi, package_abi_seen = parse_package_abi(out_pkg)
        expected_abis = ("armeabi-v7a", "armeabi") if abi == "armeabi-v7a" else ("arm64-v8a",)
        if package_abi is not None:
            if package_abi in expected_abis:
                arm_coverage_verified = True
            else:
                arm_coverage_verified = False
                abi_warning = (
                    f"Target package {package} has primaryCpuAbi={package_abi!r}, "
                    f"which does not match {abi} (ARM coverage NOT verified)"
                )
        elif package_abi_seen:
            arm_coverage_verified = False
            abi_warning = (
                f"Target package {package} has primaryCpuAbi=null (no native ARM libraries; "
                f"ARM native bridge not exercised)"
            )

    def fetch_logcat() -> Tuple[str, bool, int, str, Optional[str]]:
        if logcat_since:
            rc_l, out_l, err_l, to_l = logcat_cmd("-b", "main,system,crash", "-d", "-T", logcat_since)
            if not to_l and rc_l == 0:
                return (out_l, to_l, rc_l, err_l, logcat_since)
            if to_l:
                return (out_l, to_l, rc_l, err_l, logcat_since)
        rc_l, out_l, err_l, to_l = logcat_cmd("-b", "main,system,crash", "-d", "-t", "500")
        return (out_l, to_l, rc_l, err_l, None)

    def start_app() -> CommandResult:
        if component:
            return shell("am", "start", "-W", "-n", component)
        return shell("monkey", "-p", package, "-c", "android.intent.category.LAUNCHER", "1")

    def pidof() -> Tuple[Optional[str], bool]:
        rc_p, out_p, _, to_p = shell("pidof", package)
        if to_p:
            return (None, True)
        if rc_p == 0 and out_p.strip():
            pid_val = out_p.strip().split()[0]
            record_pid(pid_val)
            return (pid_val, False)
        return (None, False)

    def verify_launched_pid() -> Tuple[Optional[str], bool]:
        """Check process PID, with optional settle delay to avoid async monkey false-CRASH
        and catch immediate post-launch crashes."""
        if settle_seconds > 0:
            pid_early, to_early = pidof()
            if to_early:
                return (None, True)
            _ = pid_early  # already recorded in captured_pids if present
            time.sleep(settle_seconds)
        return pidof()

    # Row 1: cold_launch
    t0 = time.monotonic()
    shell("am", "force-stop", package)
    rc, out, err, to = start_app()
    pid, pid_to = verify_launched_pid() if (not to and rc == 0) else (None, False)
    dur = int((time.monotonic() - t0) * 1000)
    cold_metrics: Dict[str, object] = {}
    if pid:
        cold_metrics["pid"] = pid
    if package_abi is not None or package_abi_seen:
        cold_metrics["package_abi"] = package_abi
        cold_metrics["arm_coverage_verified"] = arm_coverage_verified
    if abi_warning:
        cold_metrics["abi_warning"] = abi_warning

    if to or pid_to:
        results.append(RowResult("cold_launch", desc_map["cold_launch"], abi, "TIMEOUT", dur, "Launch or pidof timed out", _cap(out + err), cold_metrics))
    elif rc != 0:
        results.append(RowResult("cold_launch", desc_map["cold_launch"], abi, "FAIL", dur, f"Launch command returned {rc}", _cap(out + err), cold_metrics))
    elif not pid:
        results.append(RowResult("cold_launch", desc_map["cold_launch"], abi, "CRASH", dur, "Process exited immediately after launch", _cap(out + err), cold_metrics))
    else:
        reason_ok = f"Launched with PID {pid}"
        if abi_warning:
            reason_ok += f" [WARNING: {abi_warning}]"
        results.append(RowResult("cold_launch", desc_map["cold_launch"], abi, "PASS", dur, reason_ok, _cap(out), cold_metrics))

    # Row 2: activity_render
    t0 = time.monotonic()
    rc, out, err, to = shell("dumpsys", "window", "displays")
    dur = int((time.monotonic() - t0) * 1000)
    if to:
        results.append(RowResult("activity_render", desc_map["activity_render"], abi, "TIMEOUT", dur, "dumpsys window timed out"))
    elif rc != 0:
        results.append(RowResult("activity_render", desc_map["activity_render"], abi, "INFRASTRUCTURE_FAILURE", dur, f"dumpsys window failed rc={rc}", _cap(err)))
    else:
        focus_match = bool(re.search(r"(?:mCurrentFocus|mFocusedApp)=[^\n]*" + re.escape(package), out))
        focus_lines = re.findall(r"(?:mCurrentFocus|mFocusedApp)=([^\n]+)", out)
        non_null_other_focus = bool(
            focus_lines
            and any(val.strip().lower() != "null" and package not in val for val in focus_lines)
        )
        if focus_match:
            results.append(RowResult("activity_render", desc_map["activity_render"], abi, "PASS", dur, "Target package focused (mCurrentFocus/mFocusedApp)", "", {"focus_verified": True}))
        elif package in out and not non_null_other_focus:
            results.append(RowResult("activity_render", desc_map["activity_render"], abi, "PASS", dur, "Target package window present in dumpsys window displays", "", {"focus_verified": False}))
        else:
            fail_msg = (
                "Target package not focused (another window holds mCurrentFocus/mFocusedApp)"
                if non_null_other_focus
                else "Target package window not observed in dumpsys window"
            )
            results.append(RowResult("activity_render", desc_map["activity_render"], abi, "FAIL", dur, fail_msg, _cap(out), {"focus_verified": False}))

    # Row 3: background_foreground
    t0 = time.monotonic()
    rc_home, _, err_home, to_home = shell("input", "keyevent", "KEYCODE_HOME")
    rc_res, out_res, err_res, to_res = start_app()
    pid_bg, to_pid = verify_launched_pid() if (not to_res and rc_res == 0) else (None, False)
    dur = int((time.monotonic() - t0) * 1000)
    if to_home or to_res or to_pid:
        results.append(RowResult("background_foreground", desc_map["background_foreground"], abi, "TIMEOUT", dur, "Background/foreground transition timed out"))
    elif rc_home != 0 or rc_res != 0:
        results.append(RowResult("background_foreground", desc_map["background_foreground"], abi, "FAIL", dur, f"Transition failed (home={rc_home}, resume={rc_res})", _cap(err_home + out_res + err_res)))
    elif not pid_bg:
        results.append(RowResult("background_foreground", desc_map["background_foreground"], abi, "CRASH", dur, "Process missing after foreground resume"))
    else:
        results.append(RowResult("background_foreground", desc_map["background_foreground"], abi, "PASS", dur, f"Process alive after resume (PID {pid_bg})", "", {"pid": pid_bg}))

    # Row 4: repeated_launch_5x
    t0 = time.monotonic()
    rep_status = "PASS"
    rep_reason = "5/5 relaunch cycles succeeded"
    rep_evidence = ""
    cycles_ok = 0
    for cycle in range(1, 6):
        shell("am", "force-stop", package)
        rc_c, out_c, err_c, to_c = start_app()
        pid_c, to_pc = verify_launched_pid() if (not to_c and rc_c == 0) else (None, False)
        if to_c or to_pc:
            rep_status = "TIMEOUT"
            rep_reason = f"Cycle {cycle}/5 timed out"
            rep_evidence = _cap(out_c + err_c)
            break
        if rc_c != 0 or not pid_c:
            rep_status = "CRASH" if rc_c == 0 else "FAIL"
            rep_reason = f"Cycle {cycle}/5 failed (rc={rc_c}, pid={pid_c})"
            rep_evidence = _cap(out_c + err_c)
            break
        cycles_ok += 1
    dur = int((time.monotonic() - t0) * 1000)
    results.append(RowResult("repeated_launch_5x", desc_map["repeated_launch_5x"], abi, rep_status, dur, rep_reason, rep_evidence, {"cycles_ok": cycles_ok}))

    # Row 5: memory_stability
    t0 = time.monotonic()
    rc_m1, out_m1, err_m1, to_m1 = shell("dumpsys", "meminfo", package)
    if soak_seconds > 0:
        time.sleep(min(soak_seconds, MAX_SOAK_SECONDS))
    rc_m2, out_m2, err_m2, to_m2 = shell("dumpsys", "meminfo", package)
    dur = int((time.monotonic() - t0) * 1000)
    pss1 = parse_pss_kb(out_m1) if (not to_m1 and rc_m1 == 0) else None
    pss2 = parse_pss_kb(out_m2) if (not to_m2 and rc_m2 == 0) else None
    if to_m1 or to_m2:
        results.append(RowResult("memory_stability", desc_map["memory_stability"], abi, "TIMEOUT", dur, "dumpsys meminfo timed out"))
    elif rc_m1 != 0 or rc_m2 != 0:
        results.append(RowResult("memory_stability", desc_map["memory_stability"], abi, "INFRASTRUCTURE_FAILURE", dur, "dumpsys meminfo failed", _cap(err_m1 + err_m2)))
    elif pss1 is None or pss2 is None:
        results.append(RowResult("memory_stability", desc_map["memory_stability"], abi, "FAIL", dur, "Unable to parse TOTAL PSS from dumpsys meminfo", _cap(out_m2)))
    elif (pss2 - pss1) > MAX_PSS_GROWTH_KB:
        results.append(RowResult("memory_stability", desc_map["memory_stability"], abi, "FAIL", dur, f"PSS grew by {pss2 - pss1} KiB (threshold {MAX_PSS_GROWTH_KB} KiB)", "", {"pss_before_kb": pss1, "pss_after_kb": pss2, "soak_seconds": soak_seconds}))
    else:
        results.append(RowResult("memory_stability", desc_map["memory_stability"], abi, "PASS", dur, f"PSS stable ({pss1} -> {pss2} KiB)", "", {"pss_before_kb": pss1, "pss_after_kb": pss2, "soak_seconds": soak_seconds}))

    # Row 6: cpu_stability (prefer captured PID to avoid 15-char /proc/<pid>/comm truncation)
    t0 = time.monotonic()
    cpu_pid = latest_pid
    if not cpu_pid:
        cpu_pid, _ = pidof()
    cpu_source = "top_pid" if cpu_pid else "top"
    if cpu_pid:
        rc_cpu, out_cpu, err_cpu, to_cpu = shell("top", "-b", "-n", "1", "-p", cpu_pid)
    else:
        rc_cpu, out_cpu, err_cpu, to_cpu = shell("top", "-b", "-n", "1")
    cpu_pct = parse_cpu_percent(out_cpu, package, pid=cpu_pid) if (not to_cpu and rc_cpu == 0) else None

    # Fallback to `dumpsys cpuinfo` if `top` did not report the process (or failed non-timeout)
    if not to_cpu and cpu_pct is None:
        rc_dc, out_dc, err_dc, to_dc = shell("dumpsys", "cpuinfo")
        if to_dc:
            to_cpu = True
        elif rc_dc == 0:
            dc_pct = parse_cpu_percent(out_dc, package, pid=cpu_pid)
            if dc_pct is not None:
                cpu_pct = dc_pct
                rc_cpu = 0
                out_cpu = out_dc
                cpu_source = "dumpsys_cpuinfo"
            elif rc_cpu != 0:
                # Keep original top failure details if dumpsys also had no match
                err_cpu = err_cpu or err_dc

    dur = int((time.monotonic() - t0) * 1000)
    if to_cpu:
        results.append(RowResult("cpu_stability", desc_map["cpu_stability"], abi, "TIMEOUT", dur, "CPU sampling timed out"))
    elif rc_cpu != 0 and cpu_pct is None:
        results.append(RowResult("cpu_stability", desc_map["cpu_stability"], abi, "INFRASTRUCTURE_FAILURE", dur, f"top failed rc={rc_cpu}", _cap(err_cpu)))
    elif cpu_pct is None:
        results.append(RowResult("cpu_stability", desc_map["cpu_stability"], abi, "FAIL", dur, "Target package not visible in top or dumpsys cpuinfo output", _cap(out_cpu)))
    elif cpu_pct > MAX_CPU_PERCENT:
        results.append(RowResult("cpu_stability", desc_map["cpu_stability"], abi, "FAIL", dur, f"Runaway CPU usage detected: {cpu_pct:.1f}%", "", {"cpu_percent": cpu_pct, "source": cpu_source, "pid": cpu_pid}))
    else:
        results.append(RowResult("cpu_stability", desc_map["cpu_stability"], abi, "PASS", dur, f"CPU usage {cpu_pct:.1f}%", "", {"cpu_percent": cpu_pct, "source": cpu_source, "pid": cpu_pid}))

    # Collect scoped logcat once for rows 7-10
    t_log = time.monotonic()
    logcat, log_to, log_rc, log_err, used_since = fetch_logcat()
    log_dur = int((time.monotonic() - t_log) * 1000)

    pids_for_scope: Optional[List[str]] = captured_pids if captured_pids else None
    anr_hits = detect_anr(logcat, package) if (not log_to and log_rc == 0) else []
    raw_native_hits = detect_native_crashes(logcat, package=package, pids=pids_for_scope) if (not log_to and log_rc == 0) else []
    jni_hits = detect_jni_errors(logcat, package=package, pids=pids_for_scope) if (not log_to and log_rc == 0) else []
    jni_fatal_hits = [ln for ln in jni_hits if _JNI_FATAL_ONLY_RE.search(ln)]
    native_crash_hits = list(dict.fromkeys([*raw_native_hits, *jni_fatal_hits]))
    bridge_err_hits = detect_native_bridge_errors(logcat, package=package, pids=pids_for_scope) if (not log_to and log_rc == 0) else []
    java_hits = detect_java_exceptions(logcat, package) if (not log_to and log_rc == 0) else []

    abi_root_cause = (
        classify_crash_root_cause(
            abi=abi,
            health=health,
            logcat=logcat,
            package=package,
            package_abi=package_abi,
            host_cpu_flags=host_cpu_flags,
            pids=pids_for_scope,
        )
        if (not log_to and log_rc == 0)
        else None
    )

    # Backfill root_cause onto any earlier CRASH rows (e.g. cold_launch, background_foreground, repeated_launch_5x)
    for earlier in results:
        if earlier.status == "CRASH" and earlier.root_cause is None:
            earlier.root_cause = dict(abi_root_cause) if abi_root_cause else {
                "category": "app_specific_crash",
                "reason": earlier.reason,
                "evidence": earlier.evidence,
            }

    def log_row(row_id: str, hits: List[str], fail_status: str, ok_msg: str, hit_label: str) -> RowResult:
        base_metrics: Dict[str, object] = {"hit_count": len(hits)}
        if used_since:
            base_metrics["logcat_since"] = used_since
        if log_to:
            return RowResult(row_id, desc_map[row_id], abi, "TIMEOUT", log_dur, "logcat collection timed out", "", base_metrics)
        if log_rc != 0:
            return RowResult(row_id, desc_map[row_id], abi, "INFRASTRUCTURE_FAILURE", log_dur, f"logcat failed rc={log_rc}", _cap(log_err), base_metrics)
        if hits:
            rc_for_row = dict(abi_root_cause) if abi_root_cause else {
                "category": "app_specific_crash",
                "reason": f"{len(hits)} {hit_label} match(es)",
                "evidence": _cap("\n".join(hits[:8])),
            }
            return RowResult(
                row_id,
                desc_map[row_id],
                abi,
                fail_status,
                log_dur,
                f"{len(hits)} {hit_label} match(es)",
                _cap("\n".join(hits[:12])),
                base_metrics,
                root_cause=rc_for_row,
            )
        return RowResult(row_id, desc_map[row_id], abi, "PASS", log_dur, ok_msg, "", base_metrics)

    results.append(log_row("anr_check", anr_hits, "ANR", "No ANR events detected", "ANR"))
    results.append(log_row("native_crash_check", native_crash_hits, "CRASH", "No native crash signatures detected", "native crash"))
    results.append(log_row("native_bridge_load_check", bridge_err_hits, "CRASH", "No native bridge load errors detected", "native bridge error"))
    results.append(log_row("java_exception_check", java_hits, "CRASH", "No FATAL EXCEPTION detected", "Java crash"))

    # Row 11: network_in_app (policy-routing table all default / route get 1.1.1.1 + non-destructive DNS check)
    t0 = time.monotonic()
    rc_net, out_net, err_net, to_net = shell("ip", "-4", "route", "show", "table", "all", "default")
    route_ok = (not to_net and rc_net == 0 and ("default via " in out_net or "default dev " in out_net))
    route_source = "table_all" if route_ok else "none"
    net_evidence_parts: List[str] = []
    if out_net.strip():
        net_evidence_parts.append(out_net.strip())

    if not route_ok and not to_net:
        rc_rg, out_rg, err_rg, to_rg = shell("ip", "-4", "route", "get", "1.1.1.1")
        if to_rg:
            to_net = True
        else:
            if out_rg.strip():
                net_evidence_parts.append(out_rg.strip())
            elif err_rg.strip():
                net_evidence_parts.append(err_rg.strip())
            if rc_rg == 0 and (" via " in out_rg or " dev " in out_rg) and "unreachable" not in out_rg.lower():
                route_ok = True
                route_source = "route_get"
            elif rc_net != 0 and rc_rg == 127:
                err_net = err_net or err_rg

    dns_server = ""
    dns_probe = "unavailable"
    if not to_net:
        dns_server = getprop("net.dns1") or getprop("dhcp.eth0.dns1") or getprop("net.dns2")
        if dns_server:
            rc_ping, out_ping, err_ping, to_ping = shell("ping", "-c", "1", "-W", "2", dns_server, row_timeout=min(timeout, 5.0))
            combined_ping = (out_ping + "\n" + err_ping).lower()
            if to_ping:
                dns_probe = "failed"
                net_evidence_parts.append(f"ping {dns_server} timed out")
            elif rc_ping == 0:
                dns_probe = "ok"
            elif any(tok in combined_ping for tok in ("100% packet loss", "bad address", "unknown host", "unreachable", "temporary failure")):
                dns_probe = "failed"
                net_evidence_parts.append((out_ping or err_ping).strip())
            else:
                # e.g. ping binary absent or lacking CAP_NET_RAW in container
                dns_probe = "unavailable"

    dur = int((time.monotonic() - t0) * 1000)
    net_metrics: Dict[str, object] = {
        "route_ok": route_ok,
        "route_source": route_source,
        "dns_server": dns_server,
        "dns_configured": bool(dns_server),
        "dns_probe": dns_probe,
    }
    net_evidence = _cap("\n".join(p for p in net_evidence_parts if p))

    if to_net:
        results.append(RowResult("network_in_app", desc_map["network_in_app"], abi, "TIMEOUT", dur, "Network route check timed out", net_evidence, net_metrics))
    elif rc_net == 127 and not route_ok:
        results.append(RowResult("network_in_app", desc_map["network_in_app"], abi, "INFRASTRUCTURE_FAILURE", dur, f"ip route failed rc={rc_net}", _cap(err_net), net_metrics))
    elif not route_ok:
        dns_note = f" (net.dns1={dns_server})" if dns_server else " (net.dns1 also unset)"
        results.append(RowResult("network_in_app", desc_map["network_in_app"], abi, "FAIL", dur, f"Android default route missing{dns_note}", net_evidence, net_metrics))
    elif not dns_server:
        results.append(RowResult("network_in_app", desc_map["network_in_app"], abi, "FAIL", dur, "Android default route present, but DNS is unconfigured (net.dns1 empty)", net_evidence, net_metrics))
    elif dns_probe == "failed":
        results.append(RowResult("network_in_app", desc_map["network_in_app"], abi, "FAIL", dur, f"Android default route present, but DNS server {dns_server} unreachable/failed probe", net_evidence, net_metrics))
    else:
        results.append(RowResult("network_in_app", desc_map["network_in_app"], abi, "PASS", dur, f"Android default route present ({route_source}) and DNS configured ({dns_server}, probe={dns_probe})", net_evidence, net_metrics))

    # Row 12: container_restart_persistence (strictly opt-in; never wipes data; NEVER runs session start synchronously)
    if not allow_container_restart:
        results.append(RowResult("container_restart_persistence", desc_map["container_restart_persistence"], abi, "SKIPPED", 0, "Opt-in only (pass --allow-container-restart)"))
    else:
        t0 = time.monotonic()
        wd_cmd_bin = waydroid_bin if active_transport != "waydroid-shell" else active_bin
        rc_r, out_r, err_r, to_r = runner([wd_cmd_bin, "session", "stop"], timeout)
        start_ok = False
        start_err = ""
        start_timed_out = False
        if not to_r and rc_r == 0:
            if background_starter is not None:
                start_ok, start_err = background_starter([wd_cmd_bin, "session", "start"])
            elif runner is default_runner:
                # Production: ALWAYS spawn detached so foreground `waydroid session start` never blocks/times out
                start_ok, start_err = default_background_starter([wd_cmd_bin, "session", "start"])
            else:
                # Injected mock runner without explicit background_starter
                rc_s, out_s, err_s, to_s = runner([wd_cmd_bin, "session", "start"], timeout)
                start_timed_out = to_s
                start_ok = (not to_s and rc_s == 0)
                start_err = err_s or out_s

        # Poll sys.boot_completed=1 within timeout before querying `pm path`
        boot_ready = False
        boot_timed_out = False
        if not to_r and rc_r == 0 and start_ok:
            deadline = time.monotonic() + timeout
            is_real = runner is default_runner
            attempts = 0
            while True:
                attempts += 1
                if getprop("sys.boot_completed") == "1":
                    boot_ready = True
                    break
                if time.monotonic() >= deadline or (not is_real and attempts >= 5):
                    boot_timed_out = True
                    break
                if is_real:
                    time.sleep(min(1.0, max(0.05, deadline - time.monotonic())))

        rc_p, out_p, err_p, to_p = (0, "", "", False)
        if boot_ready:
            rc_p, out_p, err_p, to_p = shell("pm", "path", package)

        dur = int((time.monotonic() - t0) * 1000)
        if to_r or start_timed_out or boot_timed_out or to_p:
            msg = (
                "Timed out waiting for sys.boot_completed=1 after session restart"
                if boot_timed_out
                else "Container restart persistence check timed out"
            )
            results.append(RowResult("container_restart_persistence", desc_map["container_restart_persistence"], abi, "TIMEOUT", dur, msg))
        elif rc_r != 0 or not start_ok:
            results.append(RowResult("container_restart_persistence", desc_map["container_restart_persistence"], abi, "INFRASTRUCTURE_FAILURE", dur, f"Session restart failed (stop={rc_r}, start_ok={start_ok})", _cap(err_r + "\n" + start_err + "\n" + out_r)))
        elif rc_p == 0 and "package:" in out_p:
            results.append(RowResult("container_restart_persistence", desc_map["container_restart_persistence"], abi, "PASS", dur, "Package preserved across session restart", _cap(out_p)))
        else:
            results.append(RowResult("container_restart_persistence", desc_map["container_restart_persistence"], abi, "FAIL", dur, "Package missing after session restart", _cap(out_p + err_p)))

    has_failure_or_crash = any(r.status in ("CRASH", "ANR", "FAIL", "TIMEOUT") for r in results)
    should_collect_diag = (collect_crash_artifacts is True) or (
        collect_crash_artifacts is None and has_failure_or_crash
    )
    crash_diag: Optional[Dict[str, object]] = None
    if should_collect_diag:
        crash_diag = collect_crash_diagnostics(
            runner=runner,
            transport=active_transport,
            transport_bin=active_bin,
            serial=serial,
            timeout=timeout,
            package=package,
            pids=pids_for_scope,
        )

    return results, crash_diag


def _root_cause_rank(rc: Optional[Dict[str, str]]) -> int:
    if not rc:
        return len(ROOT_CAUSE_CATEGORIES) + 1
    cat = rc.get("category", "")
    try:
        return ROOT_CAUSE_CATEGORIES.index(cat)
    except ValueError:
        return len(ROOT_CAUSE_CATEGORIES)


def summarize(rows: Sequence[RowResult]) -> Dict[str, object]:
    by_status: Dict[str, int] = {}
    by_abi: Dict[str, Dict[str, int]] = {}
    root_causes_by_abi: Dict[str, Optional[Dict[str, str]]] = {abi: None for abi in ABIS}
    warnings: List[str] = []
    package_abi_by_slot: Dict[str, Dict[str, object]] = {}

    for row in rows:
        by_status[row.status] = by_status.get(row.status, 0) + 1
        abi_map = by_abi.setdefault(row.abi, {})
        abi_map[row.status] = abi_map.get(row.status, 0) + 1

        if row.root_cause:
            current = root_causes_by_abi.get(row.abi)
            if current is None or _root_cause_rank(row.root_cause) < _root_cause_rank(current):
                root_causes_by_abi[row.abi] = dict(row.root_cause)

        if row.row_id == "cold_launch" and row.metrics:
            if "package_abi" in row.metrics:
                package_abi_by_slot[row.abi] = {
                    "expected": row.abi,
                    "actual": row.metrics.get("package_abi"),
                    "arm_coverage_verified": row.metrics.get("arm_coverage_verified"),
                }
            warn = row.metrics.get("abi_warning")
            if isinstance(warn, str) and warn and warn not in warnings:
                warnings.append(warn)

    return {
        "total_rows": len(rows),
        "expected_rows": len(MATRIX_ROWS) * len(ABIS),
        "by_status": by_status,
        "by_abi": by_abi,
        "root_causes_by_abi": root_causes_by_abi,
        "package_abi_by_slot": package_abi_by_slot,
        "warnings": warnings,
    }


def _abi_overall_status(rows: Sequence[RowResult], summary: Dict[str, object]) -> str:
    by_status = summary["by_status"]
    assert isinstance(by_status, dict)
    non_pass_hard = sum(by_status.get(k, 0) for k in ("FAIL", "CRASH", "ANR", "TIMEOUT"))
    warnings = summary.get("warnings") or []
    if non_pass_hard > 0:
        return "FAIL"
    if len(rows) > 0 and by_status.get("INFRASTRUCTURE_FAILURE", 0) == len(rows):
        return "INFRASTRUCTURE_FAILURE"
    if by_status.get("BRIDGE_UNAVAILABLE", 0) > 0 and by_status.get("PASS", 0) == 0:
        return "BRIDGE_UNAVAILABLE"
    if len(rows) > 0 and by_status.get("PASS", 0) == len(rows) and not warnings:
        return "PASS"
    return "PARTIAL"


def _build_abi_subreport(
    *,
    abi: str,
    package: Optional[str],
    rows: Sequence[RowResult],
    health: RuntimeHealth,
    crash_diagnostics: Optional[Dict[str, object]] = None,
) -> Dict[str, object]:
    sub_summary = summarize(rows)
    root_causes = sub_summary["root_causes_by_abi"]
    package_abis = sub_summary["package_abi_by_slot"]
    assert isinstance(root_causes, dict)
    assert isinstance(package_abis, dict)
    out: Dict[str, object] = {
        "abi": abi,
        "target_package": package,
        "overall_status": _abi_overall_status(rows, sub_summary),
        "bridge_ready": health.is_bridge_ready(abi),
        "by_status": sub_summary["by_status"],
        "root_cause": root_causes.get(abi),
        "package_abi": package_abis.get(abi),
        "warnings": sub_summary["warnings"],
        "results": [r.to_dict() for r in rows],
    }
    if crash_diagnostics is not None:
        out["crash_diagnostics"] = crash_diagnostics
    return out


def format_text_report(report: Dict[str, object]) -> str:
    """Render concise separate ARM32 and ARM64 summary sections for operators."""
    lines = [
        f"MAI ARM Stability Report ({report.get('timestamp_utc', 'unknown')}) overall={report.get('overall_status', 'unknown')}"
    ]
    for key, label in (("arm32_report", "ARM32 (armeabi-v7a)"), ("arm64_report", "ARM64 (arm64-v8a)")):
        sub = report.get(key)
        if not isinstance(sub, dict):
            continue
        lines.append(
            f"\n=== {label}: overall={sub.get('overall_status')} bridge_ready={sub.get('bridge_ready')} pkg={sub.get('target_package') or 'none'} ==="
        )
        rc = sub.get("root_cause")
        if isinstance(rc, dict):
            lines.append(f"  root_cause: [{rc.get('category')}] {rc.get('reason')}")
        for row in sub.get("results") or ():
            if isinstance(row, dict):
                lines.append(
                    f"  - {row.get('row_id')}: {row.get('status')} ({row.get('duration_ms', 0)} ms) — {row.get('reason', '')}"
                )
    return "\n".join(lines) + "\n"


def run_suite(
    *,
    arm32_package: Optional[str] = None,
    arm32_component: Optional[str] = None,
    arm64_package: Optional[str] = None,
    arm64_component: Optional[str] = None,
    adb_bin: str = "adb",
    serial: Optional[str] = None,
    timeout: float = 15.0,
    allow_container_restart: bool = False,
    soak_seconds: float = 0.0,
    preconditions_only: bool = False,
    runner: CommandRunner = default_runner,
    adb_path_resolver: Callable[[str], Optional[str]] = shutil.which,
    transport: str = "auto",
    waydroid_bin: str = "waydroid",
    waydroid_path_resolver: Optional[Callable[[str], Optional[str]]] = None,
    settle_seconds: float = 0.0,
    host_cpu_flags: Optional[Sequence[str]] = None,
    background_starter: Optional[BackgroundStarter] = None,
    collect_crash_artifacts: Optional[bool] = None,
) -> Dict[str, object]:
    if soak_seconds < 0 or soak_seconds > MAX_SOAK_SECONDS:
        raise ValueError(f"soak_seconds must be between 0 and {MAX_SOAK_SECONDS}: {soak_seconds!r}")
    if settle_seconds < 0:
        raise ValueError(f"settle_seconds must be non-negative: {settle_seconds!r}")

    health = check_runtime_health(
        runner=runner,
        adb_bin=adb_bin,
        serial=serial,
        timeout=timeout,
        adb_path_resolver=adb_path_resolver,
        transport=transport,
        waydroid_bin=waydroid_bin,
        waydroid_path_resolver=waydroid_path_resolver,
    )
    rows: List[RowResult] = []
    rows_by_abi: Dict[str, List[RowResult]] = {"armeabi-v7a": [], "arm64-v8a": []}
    diag_by_abi: Dict[str, Optional[Dict[str, object]]] = {"armeabi-v7a": None, "arm64-v8a": None}
    if preconditions_only:
        for abi in ABIS:
            if not health.is_runtime_ready():
                abi_rows = _make_skipped_matrix(abi, "INFRASTRUCTURE_FAILURE", "; ".join(health.errors) or "Android runtime unavailable")
            elif not health.is_bridge_ready(abi):
                rc_obj = classify_crash_root_cause(abi=abi, health=health, logcat="", host_cpu_flags=host_cpu_flags)
                abi_rows = _make_skipped_matrix(abi, "BRIDGE_UNAVAILABLE", _describe_bridge_missing_reason(abi, health), root_cause=rc_obj)
            else:
                abi_rows = _make_skipped_matrix(abi, "SKIPPED", "preconditions-only mode")
            rows_by_abi[abi] = abi_rows
            rows.extend(abi_rows)
    else:
        arm32_rows, arm32_diag = _run_abi_matrix(
            abi="armeabi-v7a",
            package=arm32_package,
            component=arm32_component,
            health=health,
            runner=runner,
            adb_bin=adb_bin,
            serial=serial,
            timeout=timeout,
            allow_container_restart=allow_container_restart,
            soak_seconds=soak_seconds,
            waydroid_bin=waydroid_bin,
            settle_seconds=settle_seconds,
            host_cpu_flags=host_cpu_flags,
            background_starter=background_starter,
            collect_crash_artifacts=collect_crash_artifacts,
        )
        rows_by_abi["armeabi-v7a"] = arm32_rows
        diag_by_abi["armeabi-v7a"] = arm32_diag
        rows.extend(arm32_rows)
        arm64_rows, arm64_diag = _run_abi_matrix(
            abi="arm64-v8a",
            package=arm64_package,
            component=arm64_component,
            health=health,
            runner=runner,
            adb_bin=adb_bin,
            serial=serial,
            timeout=timeout,
            allow_container_restart=allow_container_restart,
            soak_seconds=soak_seconds,
            waydroid_bin=waydroid_bin,
            settle_seconds=settle_seconds,
            host_cpu_flags=host_cpu_flags,
            background_starter=background_starter,
            collect_crash_artifacts=collect_crash_artifacts,
        )
        rows_by_abi["arm64-v8a"] = arm64_rows
        diag_by_abi["arm64-v8a"] = arm64_diag
        rows.extend(arm64_rows)

    summary = summarize(rows)
    overall = _abi_overall_status(rows, summary)
    arm32_report = _build_abi_subreport(
        abi="armeabi-v7a",
        package=arm32_package,
        rows=rows_by_abi["armeabi-v7a"],
        health=health,
        crash_diagnostics=diag_by_abi["armeabi-v7a"],
    )
    arm64_report = _build_abi_subreport(
        abi="arm64-v8a",
        package=arm64_package,
        rows=rows_by_abi["arm64-v8a"],
        health=health,
        crash_diagnostics=diag_by_abi["arm64-v8a"],
    )

    return {
        "schema_version": 1,
        "timestamp_utc": _now_iso(),
        "overall_status": overall,
        "safety": {
            "clears_app_data": False,
            "resets_waydroid": False,
            "allow_container_restart": allow_container_restart,
        },
        "runtime_health": health.to_dict(),
        "summary": summary,
        "arm32_report": arm32_report,
        "arm64_report": arm64_report,
        "results": [r.to_dict() for r in rows],
    }


def build_parser() -> argparse.ArgumentParser:
    p = argparse.ArgumentParser(description="MAI ARM32/ARM64 application stability test runner (12 rows x 2 ABIs)")
    p.add_argument("--arm32-package", help="Installed armeabi-v7a package name")
    p.add_argument("--arm32-component", help="Optional component (pkg/.Activity) for ARM32")
    p.add_argument("--arm64-package", help="Installed arm64-v8a package name")
    p.add_argument("--arm64-component", help="Optional component (pkg/.Activity) for ARM64")
    p.add_argument(
        "--transport",
        choices=VALID_TRANSPORTS,
        default="auto",
        help="Device transport: auto (prefer adb, fallback to waydroid-shell), adb, or waydroid-shell",
    )
    p.add_argument("--adb", default="adb", help="Path to adb binary")
    p.add_argument("--waydroid", default="waydroid", help="Path to waydroid binary")
    p.add_argument("--serial", help="Optional adb device serial")
    p.add_argument("--timeout", type=float, default=15.0, help="Per-command timeout in seconds")
    p.add_argument("--soak-seconds", type=float, default=0.0, help="Memory soak interval in seconds (0 to 3600)")
    p.add_argument("--settle-seconds", type=float, default=0.5, help="Post-launch settle delay in seconds before checking PID")
    p.add_argument("--allow-container-restart", action="store_true", help="Enable opt-in container restart persistence row")
    p.add_argument("--preconditions-only", action="store_true", help="Check runtime health without launching apps")
    p.add_argument(
        "--collect-crash-artifacts",
        action="store_true",
        help="Always collect read-only tombstone and dmesg seccomp diagnostics (otherwise collected automatically on crash/fail)",
    )
    p.add_argument("--json-out", help="Write full JSON report to this path")
    p.add_argument("--text-out", help="Write separate ARM32/ARM64 text summary to this path")
    return p


def main(argv: Optional[Sequence[str]] = None) -> int:
    args = build_parser().parse_args(argv)
    if args.timeout <= 0:
        print("error: --timeout must be positive", file=sys.stderr)
        return 2
    if args.soak_seconds < 0 or args.soak_seconds > MAX_SOAK_SECONDS:
        print(f"error: --soak-seconds must be between 0 and {int(MAX_SOAK_SECONDS)}", file=sys.stderr)
        return 2
    if args.settle_seconds < 0:
        print("error: --settle-seconds must be non-negative", file=sys.stderr)
        return 2
    try:
        report = run_suite(
            arm32_package=args.arm32_package,
            arm32_component=args.arm32_component,
            arm64_package=args.arm64_package,
            arm64_component=args.arm64_component,
            adb_bin=args.adb,
            waydroid_bin=args.waydroid,
            serial=args.serial,
            timeout=args.timeout,
            allow_container_restart=args.allow_container_restart,
            soak_seconds=args.soak_seconds,
            preconditions_only=args.preconditions_only,
            transport=args.transport,
            settle_seconds=args.settle_seconds,
            host_cpu_flags=read_host_cpu_flags(),
            collect_crash_artifacts=True if args.collect_crash_artifacts else None,
        )
    except ValueError as exc:
        print(f"error: {exc}", file=sys.stderr)
        return 2

    rendered = json.dumps(report, indent=2)
    if args.json_out:
        out_path = Path(args.json_out)
        out_path.parent.mkdir(parents=True, exist_ok=True)
        out_path.write_text(rendered + "\n", encoding="utf-8")
    if args.text_out:
        txt_path = Path(args.text_out)
        txt_path.parent.mkdir(parents=True, exist_ok=True)
        txt_path.write_text(format_text_report(report), encoding="utf-8")
    print(rendered)

    status = report["overall_status"]
    if status == "PASS":
        return 0
    if status in ("FAIL",):
        return 1
    return 3  # INFRASTRUCTURE_FAILURE / BRIDGE_UNAVAILABLE / PARTIAL


if __name__ == "__main__":
    raise SystemExit(main())
