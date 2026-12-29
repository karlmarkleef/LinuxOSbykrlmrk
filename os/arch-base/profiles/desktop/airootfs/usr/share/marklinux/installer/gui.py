#!/usr/bin/python
"""Zenity-backed graphical Mark Linux installer front end.

Supports dedicated OS partition installation (existing partition, manual
partition layout, or unallocated GPT space with OS & data separation) as well
as full-disk erase installation. Collects target storage, account, regional and
performance settings, displays a full pre-flight summary, asks for explicit
confirmation (INSTALL for dedicated-partition modes, ERASE for full-disk
erase), then drives the privileged backend through
`pkexec /usr/local/bin/mark-install`.
"""

from __future__ import annotations

import json
import os
import re
import subprocess
import sys
import tempfile
from dataclasses import dataclass
from pathlib import Path
from typing import Any

INSTALLER_TITLE = "Mark Linux Installation"
ERASE_CONFIRMATION = "ERASE"
INSTALL_CONFIRMATION = "INSTALL"
MINIMUM_DISK_BYTES = 20 * 1024**3
DEFAULT_SHRINK_GUIDANCE = (
    "No unallocated space >= 20 GiB was found. Mark Linux does not automatically "
    "shrink existing partitions. Prepare at least 20 GiB of unallocated GPT space "
    "using an appropriate disk-management tool (such as GParted or your existing "
    "OS disk manager), or select an existing dedicated partition."
)

import install as install_backend  # noqa: E402  (staged next to this file)


@dataclass(frozen=True)
class TargetSelection:
    """Validated target storage selection produced by the Zenity UI."""

    mode: str
    disk_path: str
    disk_size_bytes: int
    disk_model: str
    filesystem: str = "ext4"
    root_partition: str | None = None
    root_size_bytes: int = 0
    root_fstype: str = ""
    expected_root_partuuid: str = ""
    efi_partition: str | None = None
    efi_size_bytes: int = 0
    efi_fstype: str = ""
    expected_efi_uuid: str = ""
    home_partition: str | None = None
    home_size_bytes: int = 0
    home_fstype: str = ""
    free_start_sector: int | None = None
    free_end_sector: int | None = None
    free_size_bytes: int = 0
    windows_detected: bool = False
    windows_esp_uuid: str = ""
    root_os_hint: str = ""
    root_contains_data: bool = False
    untouched_partitions: tuple[str, ...] = ()


def _escape_markup(text: str) -> str:
    """Escape characters that Pango markup interprets in Zenity --text dialogs."""
    return text.replace("&", "&amp;").replace("<", "&lt;").replace(">", "&gt;")


def zenity(*arguments: str, capture: bool = False) -> str | None:
    result = subprocess.run(
        ["zenity", *arguments],
        check=False,
        text=True,
        capture_output=capture,
    )
    if result.returncode != 0:
        return None
    return result.stdout.strip() if capture else ""


_PROGRESS_LINE_RE = re.compile(r"^(\d{1,3})%\s*(.*)$")


def parse_progress_line(line: str) -> list[str]:
    """Parse a backend progress line into Zenity --progress stdin lines.

    Converts ``"45% Copying system files..."`` into ``["45", "# Copying system files..."]``,
    while preserving legacy ``"# message"`` and bare integer percentage lines.
    """
    stripped = line.strip()
    if not stripped:
        return []
    match = _PROGRESS_LINE_RE.match(stripped)
    if match:
        pct = min(100, max(0, int(match.group(1))))
        message = match.group(2).strip()
        output = [str(pct)]
        if message:
            output.append(f"# {message}")
        return output
    if stripped.startswith("#"):
        return [stripped]
    if stripped.isdigit():
        pct = min(100, max(0, int(stripped)))
        return [str(pct)]
    return []


def eligible_disks() -> list[dict[str, object]]:
    """Read whole-disk sysfs metadata through lsblk; never read disk contents."""
    result = subprocess.run(
        ["lsblk", "--json", "--bytes", "--nodeps", "--output", "PATH,SIZE,MODEL,TYPE,RO"],
        check=True,
        text=True,
        capture_output=True,
    )

    try:
        live_disks = set(install_backend.detect_live_medium_disks())
    except Exception:
        live_disks = set()

    document = json.loads(result.stdout)
    disks = []
    for item in document.get("blockdevices", []):
        path = item.get("path")
        size = item.get("size")
        if (
            item.get("type") == "disk"
            and item.get("ro") in (False, 0, "0")
            and isinstance(path, str)
            and path not in live_disks
            and isinstance(size, int)
            and size >= MINIMUM_DISK_BYTES
        ):
            disks.append({"path": path, "size": size, "model": item.get("model") or "Unknown model"})
    return sorted(disks, key=lambda disk: str(disk["path"]))


def inspect_storage_topology() -> dict[str, Any]:
    """Discover disks, partitions, free space, boot loaders, and ESPs read-only.

    Invokes sibling ``install.py --inspect-storage`` first and falls back to
    ``partition.inspect_live_storage_topology().to_dict()`` directly.
    """
    install_script = Path(__file__).resolve().with_name("install.py")
    if install_script.is_file():
        try:
            result = subprocess.run(
                [sys.executable, str(install_script), "--inspect-storage"],
                check=False,
                text=True,
                capture_output=True,
                timeout=15,
            )
            if result.returncode == 0 and result.stdout.strip():
                parsed = json.loads(result.stdout)
                if isinstance(parsed, dict) and isinstance(parsed.get("disks"), list):
                    return parsed
        except (OSError, subprocess.SubprocessError, ValueError):
            pass

    import partition as partition_backend  # noqa: E402  (staged next to this file)

    return partition_backend.inspect_live_storage_topology().to_dict()


def human_size(size: int) -> str:
    return f"{size / 1024**3:.1f} GiB"


def _format_used_free(part: dict[str, Any]) -> str:
    """Format used/free filesystem capacity when lsblk reports byte counts."""
    used = part.get("fsused_bytes")
    avail = part.get("fsavail_bytes")
    used_int = used if isinstance(used, int) and not isinstance(used, bool) else None
    avail_int = avail if isinstance(avail, int) and not isinstance(avail, bool) else None
    if used_int is not None and avail_int is not None:
        return f"{human_size(used_int)} used / {human_size(avail_int)} free"
    if used_int is not None:
        return f"{human_size(used_int)} used"
    if avail_int is not None:
        return f"{human_size(avail_int)} free"
    return "n/a"


def _format_os_data_hint(part: dict[str, Any]) -> str:
    """Return an OS-neutral description of a partition's detected OS/data role."""
    hint = str(part.get("existing_os_hint") or "").strip()
    if not hint:
        role = str(part.get("os_role") or "other").strip().lower()
        role_labels = {
            "efi": "EFI Boot Files",
            "msr": "System Reserved Partition",
            "windows_recovery": "Recovery Partition",
            "windows": "Existing OS Partition",
            "data": "Existing Data Partition",
            "linux": "Existing Linux Partition",
            "swap": "Swap Partition",
            "unformatted": "Unformatted",
            "other": "Existing Partition",
        }
        hint = role_labels.get(role, role)
    label = str(part.get("label") or part.get("partlabel") or "").strip()
    if label and label.lower() not in hint.lower():
        hint = f"{hint} ({label})"
    return hint


def _format_mount_status(part: dict[str, Any]) -> str:
    """Format mount status for Zenity partition tables."""
    mountpoints = [str(m) for m in (part.get("mountpoints") or []) if m]
    if mountpoints:
        return f"Mounted ({', '.join(mountpoints)})"
    if bool(part.get("is_mounted")):
        return "Mounted"
    return "Unmounted"


def _format_disk_label(disk: dict[str, Any]) -> str:
    """Format physical disk path and model for Zenity partition hierarchy columns."""
    path = str(disk.get("path") or "")
    model = str(disk.get("model") or "Unknown model").strip()
    size_bytes = int(disk.get("size_bytes") or 0)
    if size_bytes > 0:
        return f"{path} ({human_size(size_bytes)}, {model})"
    return f"{path} ({model})"


def _collect_untouched_partitions(
    topology: dict[str, Any],
    *,
    modified_paths: set[str],
    erased_disk_path: str | None = None,
) -> tuple[str, ...]:
    """Build human-readable descriptions of all partitions that remain untouched."""
    untouched: list[str] = []
    for disk in _writable_non_live_disks(topology):
        disk_path = str(disk.get("path") or "")
        if erased_disk_path and disk_path == erased_disk_path:
            continue
        for part in disk.get("partitions", []):
            if not isinstance(part, dict):
                continue
            path = str(part.get("path") or "")
            if not path or path in modified_paths:
                continue
            size_str = human_size(int(part.get("size_bytes") or 0))
            fstype = str(part.get("fstype") or "unformatted")
            hint = _format_os_data_hint(part)
            mount_status = _format_mount_status(part)
            untouched.append(
                f"{path} on {disk_path} ({size_str}, {fstype}, {hint}, {mount_status})"
            )
    return tuple(untouched)


def _live_disk_set(topology: dict[str, Any]) -> set[str]:
    live_disks: set[str] = set()
    primary = str(topology.get("live_medium_disk") or "").strip()
    if primary:
        live_disks.add(primary)
    for item in topology.get("live_medium_disks") or ():
        if isinstance(item, str) and item.strip():
            live_disks.add(item.strip())
    return live_disks


def _is_live_disk(disk: dict[str, Any], live_medium_disks: str | set[str]) -> bool:
    if bool(disk.get("is_live_medium")):
        return True
    disk_path = str(disk.get("path") or "")
    if isinstance(live_medium_disks, str):
        return bool(live_medium_disks and disk_path == live_medium_disks)
    return disk_path in live_medium_disks


def _writable_non_live_disks(topology: dict[str, Any]) -> list[dict[str, Any]]:
    live_disks = _live_disk_set(topology)
    result: list[dict[str, Any]] = []
    for disk in topology.get("disks", []):
        if not isinstance(disk, dict):
            continue
        if _is_live_disk(disk, live_disks) or bool(disk.get("is_read_only")):
            continue
        result.append(disk)
    return sorted(result, key=lambda d: str(d.get("path") or ""))


def _valid_efi_partitions(topology: dict[str, Any]) -> list[dict[str, Any]]:
    live_disks = _live_disk_set(topology)
    esps: list[dict[str, Any]] = []
    seen: set[str] = set()
    for disk in _writable_non_live_disks(topology):
        if str(disk.get("pttype") or "").lower() != "gpt":
            continue
        for part in disk.get("partitions", []):
            if not isinstance(part, dict):
                continue
            path = str(part.get("path") or "")
            if (
                path
                and path not in seen
                and str(part.get("os_role") or "").lower() == "efi"
                and str(part.get("fstype") or "").lower() == "vfat"
            ):
                seen.add(path)
                esps.append(part)
    if not esps:
        for part in topology.get("efi_partitions", []):
            if not isinstance(part, dict):
                continue
            path = str(part.get("path") or "")
            parent = str(part.get("parent_disk") or "")
            if (
                path
                and path not in seen
                and parent not in live_disks
                and str(part.get("fstype") or "").lower() == "vfat"
            ):
                seen.add(path)
                esps.append(part)
    return sorted(esps, key=lambda p: str(p.get("path") or ""))


def _usable_free_regions(topology: dict[str, Any]) -> list[tuple[dict[str, Any], dict[str, Any]]]:
    regions: list[tuple[dict[str, Any], dict[str, Any]]] = []
    for disk in _writable_non_live_disks(topology):
        if str(disk.get("pttype") or "").lower() != "gpt":
            continue
        for region in disk.get("free_regions", []):
            if not isinstance(region, dict):
                continue
            size_bytes = int(region.get("size_bytes") or 0)
            if bool(region.get("usable_for_install")) or size_bytes >= MINIMUM_DISK_BYTES:
                regions.append((disk, region))
    return regions


def _eligible_root_partitions(topology: dict[str, Any]) -> list[tuple[dict[str, Any], dict[str, Any]]]:
    protected_roles = {"windows", "msr", "windows_recovery", "efi"}
    eligible: list[tuple[dict[str, Any], dict[str, Any]]] = []
    for disk in _writable_non_live_disks(topology):
        if str(disk.get("pttype") or "").lower() != "gpt":
            continue
        for part in disk.get("partitions", []):
            if not isinstance(part, dict):
                continue
            if bool(part.get("is_protected")):
                continue
            if str(part.get("os_role") or "").lower() in protected_roles:
                continue
            if bool(part.get("is_mounted")) or bool(part.get("mountpoints")):
                continue
            if int(part.get("size_bytes") or 0) < MINIMUM_DISK_BYTES:
                continue
            eligible.append((disk, part))
    return eligible


def _eligible_home_partitions(
    topology: dict[str, Any],
    excluded_paths: set[str],
) -> list[tuple[dict[str, Any], dict[str, Any]]]:
    protected_roles = {"windows", "msr", "windows_recovery", "efi"}
    eligible: list[tuple[dict[str, Any], dict[str, Any]]] = []
    for disk in _writable_non_live_disks(topology):
        if str(disk.get("pttype") or "").lower() != "gpt":
            continue
        for part in disk.get("partitions", []):
            if not isinstance(part, dict):
                continue
            path = str(part.get("path") or "")
            if not path or path in excluded_paths:
                continue
            if bool(part.get("is_protected")):
                continue
            if str(part.get("os_role") or "").lower() in protected_roles:
                continue
            if bool(part.get("is_mounted")) or bool(part.get("mountpoints")):
                continue
            fstype = str(part.get("fstype") or "").strip().lower()
            if not fstype or fstype == "swap":
                continue
            eligible.append((disk, part))
    return eligible


def _windows_esp_uuid(topology: dict[str, Any]) -> str:
    windows_boot = topology.get("windows_boot")
    if isinstance(windows_boot, dict):
        return str(windows_boot.get("esp_uuid") or "")
    return ""


def should_offer_mode_picker(topology: dict[str, Any]) -> bool:
    """Return True when existing partitions or usable unallocated space exist."""
    if bool(topology.get("windows_detected")):
        return True
    if _eligible_root_partitions(topology):
        return True
    if _usable_free_regions(topology):
        return True
    for disk in _writable_non_live_disks(topology):
        if disk.get("partitions"):
            return True
    return False


def choose_install_mode(topology: dict[str, Any]) -> str | None:
    """Present the Zenity installation mode picker with OS-neutral dedicated-partition options."""
    usable_free = _usable_free_regions(topology)
    eligible_roots = _eligible_root_partitions(topology)

    existing_desc = (
        f"Format one existing dedicated partition ({len(eligible_roots)} eligible, >= 20 GiB) + preserve EFI & other partitions"
        if eligible_roots
        else "Select an existing non-protected, unmounted partition (>= 20 GiB)"
    )

    if usable_free:
        largest = max(int(r.get("size_bytes") or 0) for _, r in usable_free)
        unallocated_desc = (
            f"Create a new Mark Linux partition in unallocated GPT space ({human_size(largest)} available)"
        )
    else:
        unallocated_desc = "Requires >= 20 GiB unallocated GPT space (shows OS-neutral shrink guidance)"

    header = (
        "Existing partitions or unallocated space detected. Choose how Mark Linux should be installed "
        "(dedicated OS partition modes preserve existing OS, data, and EFI partitions):"
    )

    rows = [
        "existing_partition",
        "Use an existing dedicated partition",
        existing_desc,
        "manual",
        "Manual partition layout",
        "Assign root (/), preserved EFI (/boot/efi), and optional preserved /home",
        "unallocated",
        "Create partition from unallocated space",
        unallocated_desc,
        "erase_disk",
        "Erase entire physical disk",
        "DESTRUCTIVE: wipe an entire non-live physical disk and install Mark Linux",
    ]
    selected = zenity(
        "--list",
        "--title", INSTALLER_TITLE,
        "--text", header,
        "--column", "Mode",
        "--column", "Option",
        "--column", "Details",
        "--hide-column", "1",
        "--print-column", "1",
        "--width", "880",
        "--height", "440",
        *rows,
        capture=True,
    )
    if selected in {"existing_partition", "manual", "unallocated", "alongside", "erase_disk"}:
        return selected
    return None


def _require_uefi_and_esps(topology: dict[str, Any]) -> list[dict[str, Any]] | None:
    firmware = str(topology.get("firmware_mode") or "bios").lower()
    if firmware != "uefi":
        zenity(
            "--error",
            "--title", INSTALLER_TITLE,
            "--text", (
                f"Dedicated-partition installation requires UEFI firmware mode (detected: {_escape_markup(firmware)}). "
                "Boot the installer in UEFI mode or choose Erase entire physical disk."
            ),
            "--width", "620",
        )
        return None
    esps = _valid_efi_partitions(topology)
    if not esps:
        zenity(
            "--error",
            "--title", INSTALLER_TITLE,
            "--text", (
                "No valid FAT32 EFI System Partition was found on any non-live GPT disk. "
                "Dedicated-partition installation requires an existing FAT32 EFI System Partition."
            ),
            "--width", "620",
        )
        return None
    return esps


def choose_efi_partition(
    esps: list[dict[str, Any]],
    *,
    auto_if_single: bool = False,
) -> dict[str, Any] | None:
    if not esps:
        return None
    if auto_if_single and len(esps) == 1:
        return esps[0]

    rows: list[str] = []
    for esp in esps:
        boot_hint = _format_os_data_hint(esp)
        if bool(esp.get("has_windows_boot_manager")) and "boot manager" not in boot_hint.lower():
            boot_hint = f"{boot_hint} (existing OS boot manager)"
        rows.extend((
            str(esp.get("path") or ""),
            str(esp.get("parent_disk") or ""),
            human_size(int(esp.get("size_bytes") or 0)),
            _format_used_free(esp),
            str(esp.get("fstype") or "vfat"),
            boot_hint,
            _format_mount_status(esp),
        ))
    selected = zenity(
        "--list",
        "--title", INSTALLER_TITLE,
        "--text", (
            "Select the existing FAT32 EFI System Partition to mount at /boot/efi.\n"
            "It will be PRESERVED and NEVER formatted."
        ),
        "--column", "Partition",
        "--column", "Physical Disk",
        "--column", "Size",
        "--column", "Used / Free",
        "--column", "Existing FS",
        "--column", "OS / Boot Hint",
        "--column", "Mount Status",
        "--print-column", "1",
        "--width", "940",
        "--height", "380",
        *rows,
        capture=True,
    )
    return next((esp for esp in esps if str(esp.get("path") or "") == selected), None)


def select_unallocated_target(topology: dict[str, Any]) -> TargetSelection | None:
    esps = _require_uefi_and_esps(topology)
    if esps is None:
        return None

    usable = _usable_free_regions(topology)
    if not usable:
        guidance = str(topology.get("shrink_guidance") or DEFAULT_SHRINK_GUIDANCE)
        zenity(
            "--warning",
            "--title", f"{INSTALLER_TITLE} - Unallocated Space Required",
            "--text", (
                "No contiguous unallocated space of at least 20 GiB was found on a non-live GPT disk.\n\n"
                f"{_escape_markup(guidance)}\n\n"
                "No changes were made."
            ),
            "--width", "680",
        )
        return None

    rows: list[str] = []
    region_keys: dict[str, tuple[dict[str, Any], dict[str, Any]]] = {}
    for disk, region in usable:
        disk_path = str(disk.get("path") or "")
        start_sector = int(region.get("start_sector") or 0)
        end_sector = int(region.get("end_sector") or 0)
        size_bytes = int(region.get("size_bytes") or 0)
        key = f"{disk_path}:{start_sector}"
        region_keys[key] = (disk, region)
        rows.extend((
            key,
            _format_disk_label(disk),
            human_size(size_bytes),
            f"{start_sector}..{end_sector}",
            str(disk.get("pttype") or "gpt").upper(),
        ))

    selected_key = zenity(
        "--list",
        "--title", INSTALLER_TITLE,
        "--text", (
            "Select the unallocated GPT free space region where Mark Linux will create "
            "its new root (/) partition. All existing OS, data, and system partitions will remain untouched."
        ),
        "--column", "Key",
        "--column", "Physical Disk",
        "--column", "Unallocated Size",
        "--column", "Sectors",
        "--column", "Table",
        "--hide-column", "1",
        "--print-column", "1",
        "--width", "860",
        "--height", "380",
        *rows,
        capture=True,
    )
    if not selected_key or selected_key not in region_keys:
        return None
    disk, region = region_keys[selected_key]

    efi = choose_efi_partition(esps, auto_if_single=True)
    if efi is None:
        return None

    return TargetSelection(
        mode="unallocated",
        disk_path=str(disk["path"]),
        disk_size_bytes=int(disk["size_bytes"]),
        disk_model=str(disk.get("model") or "Unknown model"),
        efi_partition=str(efi["path"]),
        efi_size_bytes=int(efi.get("size_bytes") or 0),
        efi_fstype=str(efi.get("fstype") or "vfat"),
        expected_efi_uuid=str(efi.get("uuid") or ""),
        free_start_sector=int(region["start_sector"]),
        free_end_sector=int(region["end_sector"]),
        free_size_bytes=int(region["size_bytes"]),
        windows_detected=bool(topology.get("windows_detected")),
        windows_esp_uuid=_windows_esp_uuid(topology),
        untouched_partitions=_collect_untouched_partitions(topology, modified_paths=set()),
    )


# Backward-compatible alias for earlier callers/tests.
select_alongside_target = select_unallocated_target


def _choose_root_partition(
    eligible: list[tuple[dict[str, Any], dict[str, Any]]],
) -> tuple[dict[str, Any], dict[str, Any]] | None:
    rows: list[str] = []
    by_path: dict[str, tuple[dict[str, Any], dict[str, Any]]] = {}
    for disk, part in eligible:
        path = str(part.get("path") or "")
        by_path[path] = (disk, part)
        rows.extend((
            path,
            _format_disk_label(disk),
            human_size(int(part.get("size_bytes") or 0)),
            _format_used_free(part),
            str(part.get("fstype") or "unformatted"),
            _format_os_data_hint(part),
            _format_mount_status(part),
        ))

    selected = zenity(
        "--list",
        "--title", INSTALLER_TITLE,
        "--text", (
            "Select the dedicated unmounted, non-protected partition (at least 20 GiB) "
            "to format as ext4 for Mark Linux root (/).\n"
            "Protected system, EFI, mounted, and undersized partitions are excluded. "
            "Partitions showing existing data will be erased ONLY if you select them here."
        ),
        "--column", "Partition",
        "--column", "Physical Disk",
        "--column", "Size",
        "--column", "Used / Free",
        "--column", "Existing FS",
        "--column", "OS / Data Hint",
        "--column", "Mount Status",
        "--print-column", "1",
        "--width", "980",
        "--height", "420",
        *rows,
        capture=True,
    )
    if not selected or selected not in by_path:
        return None
    return by_path[selected]


def select_existing_partition_target(topology: dict[str, Any]) -> TargetSelection | None:
    esps = _require_uefi_and_esps(topology)
    if esps is None:
        return None

    eligible = _eligible_root_partitions(topology)
    if not eligible:
        zenity(
            "--error",
            "--title", INSTALLER_TITLE,
            "--text", (
                "No eligible non-protected, unmounted partition of at least 20 GiB was found "
                "on a non-live GPT disk. No changes were made."
            ),
            "--width", "620",
        )
        return None

    chosen = _choose_root_partition(eligible)
    if chosen is None:
        return None
    disk, root_part = chosen

    efi = choose_efi_partition(esps, auto_if_single=False)
    if efi is None:
        return None

    root_path = str(root_part["path"])
    return TargetSelection(
        mode="existing_partition",
        disk_path=str(disk["path"]),
        disk_size_bytes=int(disk["size_bytes"]),
        disk_model=str(disk.get("model") or "Unknown model"),
        root_partition=root_path,
        root_size_bytes=int(root_part.get("size_bytes") or 0),
        root_fstype=str(root_part.get("fstype") or ""),
        expected_root_partuuid=str(root_part.get("partuuid") or ""),
        efi_partition=str(efi["path"]),
        efi_size_bytes=int(efi.get("size_bytes") or 0),
        efi_fstype=str(efi.get("fstype") or "vfat"),
        expected_efi_uuid=str(efi.get("uuid") or ""),
        windows_detected=bool(topology.get("windows_detected")),
        windows_esp_uuid=_windows_esp_uuid(topology),
        root_os_hint=_format_os_data_hint(root_part),
        root_contains_data=bool(root_part.get("contains_existing_data")),
        untouched_partitions=_collect_untouched_partitions(topology, modified_paths={root_path}),
    )


def select_manual_target(topology: dict[str, Any]) -> TargetSelection | None:
    esps = _require_uefi_and_esps(topology)
    if esps is None:
        return None

    eligible = _eligible_root_partitions(topology)
    if not eligible:
        zenity(
            "--error",
            "--title", INSTALLER_TITLE,
            "--text", (
                "No eligible non-protected, unmounted partition of at least 20 GiB was found "
                "for root (/) on a non-live GPT disk. No changes were made."
            ),
            "--width", "620",
        )
        return None

    chosen = _choose_root_partition(eligible)
    if chosen is None:
        return None
    disk, root_part = chosen

    efi = choose_efi_partition(esps, auto_if_single=False)
    if efi is None:
        return None

    root_path = str(root_part["path"])
    efi_path = str(efi["path"])
    home_part: dict[str, Any] | None = None
    home_candidates = _eligible_home_partitions(topology, excluded_paths={root_path, efi_path})
    if home_candidates:
        rows: list[str] = ["NONE", "-", "-", "-", "-", "Keep /home inside root (/)", "-"]
        by_path: dict[str, dict[str, Any]] = {}
        for h_disk, h_part in home_candidates:
            h_path = str(h_part["path"])
            by_path[h_path] = h_part
            rows.extend((
                h_path,
                _format_disk_label(h_disk),
                human_size(int(h_part.get("size_bytes") or 0)),
                _format_used_free(h_part),
                str(h_part.get("fstype") or "unformatted"),
                _format_os_data_hint(h_part),
                _format_mount_status(h_part),
            ))
        selected_home = zenity(
            "--list",
            "--title", INSTALLER_TITLE,
            "--text", (
                "Optional: select a separate existing partition to mount at /home "
                "(preserved without formatting for OS & data separation), or select NONE."
            ),
            "--column", "Partition",
            "--column", "Physical Disk",
            "--column", "Size",
            "--column", "Used / Free",
            "--column", "Existing FS",
            "--column", "OS / Data Hint",
            "--column", "Mount Status",
            "--print-column", "1",
            "--width", "960",
            "--height", "400",
            *rows,
            capture=True,
        )
        if selected_home is None:
            return None
        if selected_home != "NONE":
            home_part = by_path.get(selected_home)

    return TargetSelection(
        mode="manual",
        disk_path=str(disk["path"]),
        disk_size_bytes=int(disk["size_bytes"]),
        disk_model=str(disk.get("model") or "Unknown model"),
        root_partition=root_path,
        root_size_bytes=int(root_part.get("size_bytes") or 0),
        root_fstype=str(root_part.get("fstype") or ""),
        expected_root_partuuid=str(root_part.get("partuuid") or ""),
        efi_partition=efi_path,
        efi_size_bytes=int(efi.get("size_bytes") or 0),
        efi_fstype=str(efi.get("fstype") or "vfat"),
        expected_efi_uuid=str(efi.get("uuid") or ""),
        home_partition=str(home_part["path"]) if home_part else None,
        home_size_bytes=int(home_part.get("size_bytes") or 0) if home_part else 0,
        home_fstype=str(home_part.get("fstype") or "") if home_part else "",
        windows_detected=bool(topology.get("windows_detected")),
        windows_esp_uuid=_windows_esp_uuid(topology),
        root_os_hint=_format_os_data_hint(root_part),
        root_contains_data=bool(root_part.get("contains_existing_data")),
        untouched_partitions=_collect_untouched_partitions(topology, modified_paths={root_path}),
    )


def choose_disk(disks: list[dict[str, object]]) -> dict[str, object] | None:
    if not disks:
        zenity(
            "--error", "--title", INSTALLER_TITLE,
            "--text", "No writable whole disk of at least 20 GiB was reported. No changes were made.",
            "--width", "560",
        )
        return None

    rows: list[str] = []
    for disk in disks:
        rows.extend((str(disk["path"]), human_size(int(disk["size"])), str(disk["model"])))
    selected = zenity(
        "--list", "--title", INSTALLER_TITLE,
        "--text", "Choose the whole disk Mark Linux will install to (live medium excluded).",
        "--column", "Device", "--column", "Size", "--column", "Model",
        "--print-column", "1", "--separator", "\t", "--width", "760", "--height", "420",
        *rows,
        capture=True,
    )
    return next((disk for disk in disks if disk["path"] == selected), None)


def select_erase_disk_target(topology: dict[str, Any] | None) -> TargetSelection | None:
    if topology is not None:
        disks: list[dict[str, object]] = [
            {
                "path": str(disk["path"]),
                "size": int(disk["size_bytes"]),
                "model": str(disk.get("model") or "Unknown model"),
            }
            for disk in _writable_non_live_disks(topology)
            if int(disk.get("size_bytes") or 0) >= MINIMUM_DISK_BYTES
        ]
    else:
        disks = eligible_disks()

    disk = choose_disk(disks)
    if disk is None:
        return None
    return TargetSelection(
        mode="erase_disk",
        disk_path=str(disk["path"]),
        disk_size_bytes=int(disk["size"]),
        disk_model=str(disk["model"]),
        windows_detected=bool(topology.get("windows_detected")) if topology else False,
        untouched_partitions=(
            _collect_untouched_partitions(
                topology,
                modified_paths=set(),
                erased_disk_path=str(disk["path"]),
            )
            if topology is not None
            else ()
        ),
    )


def detect_recommended_profile() -> str:
    """Query read-only mark-hardware for adaptive profile recommendation."""
    try:
        result = subprocess.run(
            ["mark-hardware", "--profile-name"],
            check=False,
            text=True,
            capture_output=True,
            timeout=5,
        )
        if result.returncode == 0:
            name = result.stdout.strip()
            if name in ("Ultra Lite", "Balanced", "Cinematic"):
                return name
    except (OSError, subprocess.SubprocessError):
        pass
    return "Balanced"


def collect_settings(disk: dict[str, object], default_profile: str) -> tuple[str, str, str, str, str] | None:
    full_name = zenity(
        "--entry", "--title", INSTALLER_TITLE, "--width", "520",
        "--text", "Full name (for the account):", "--entry-text", "Mark",
        capture=True,
    )
    username = zenity(
        "--entry", "--title", INSTALLER_TITLE, "--width", "520",
        "--text", "Account name (lowercase):", "--entry-text", "mark",
        capture=True,
    )
    timezone = zenity(
        "--entry", "--title", INSTALLER_TITLE, "--width", "520",
        "--text", "Time zone (example: UTC):", "--entry-text", "UTC",
        capture=True,
    )
    keyboard = zenity(
        "--entry", "--title", INSTALLER_TITLE, "--width", "520",
        "--text", "Keyboard layout (us, gb, de, fr, ...):", "--entry-text", "us",
        capture=True,
    )
    profile = zenity(
        "--entry", "--title", INSTALLER_TITLE, "--width", "520",
        "--text", f"Performance profile (recommended: {default_profile}):", "--entry-text", default_profile,
        capture=True,
    )
    if not (full_name and username and timezone and keyboard and profile):
        return None

    config = install_backend.InstallConfig(
        disk_path=str(disk["path"]),
        disk_size_bytes=int(disk["size"]),
        username=username,
        full_name=full_name,
        timezone=timezone,
        keyboard_layout=keyboard,
        performance_profile=profile,
        filesystem="ext4",
        include_swap=True,
        hostname="marklinux",
    )
    try:
        install_backend.validate_install_config(config)
    except (ValueError, TypeError) as error:
        zenity("--error", "--title", INSTALLER_TITLE, "--text", _escape_markup(str(error)), "--width", "560")
        return None
    return username, full_name, timezone, keyboard, profile


def ask_password() -> str | None:
    password = zenity(
        "--password", "--title", INSTALLER_TITLE, "--width", "520",
        "--text", "Choose the password for the new account. It is never shown or logged.",
        capture=True,
    )
    if not password:
        return None
    confirmation = zenity(
        "--password", "--title", INSTALLER_TITLE, "--width", "520",
        "--text", "Confirm the password:",
        capture=True,
    )
    if confirmation is None or confirmation != password:
        return None
    return password


def confirmation_word_for_mode(mode: str) -> str:
    return ERASE_CONFIRMATION if mode == "erase_disk" else INSTALL_CONFIRMATION


def format_install_summary(
    target: TargetSelection,
    username: str,
    performance_profile: str,
) -> str:
    """Build a human-readable pre-flight summary for the Zenity confirmation dialog."""
    model = _escape_markup(target.disk_model)
    safe_user = _escape_markup(username)
    safe_profile = _escape_markup(performance_profile)
    confirm_word = confirmation_word_for_mode(target.mode)

    if target.mode == "erase_disk":
        lines = [
            "Mode: Erase entire physical disk (FULL DISK WIPE)",
            f"Target physical disk: {target.disk_path} ({human_size(target.disk_size_bytes)}, {model})",
            f"Target partition: Entire physical disk ({target.disk_path})",
            f"Existing filesystem: All existing partitions on {target.disk_path} -> Proposed filesystem: FAT32 (/boot) + {target.filesystem} (/)",
            "Mount point: / (new root) &amp; /boot (new FAT32 EFI System Partition)",
            "",
            "Partitions to be modified:",
            f"  - {target.disk_path} (ENTIRE DISK): WIPE partition table, CREATE &amp; FORMAT /boot (FAT32 ESP) and / ({target.filesystem})",
            "",
            "Partitions remaining untouched:",
        ]
        if target.untouched_partitions:
            for desc in target.untouched_partitions:
                lines.append(f"  - {_escape_markup(desc)}")
        else:
            lines.append(
                f"  - None on {target.disk_path} (all partitions on this disk will be erased; "
                "partitions on other physical disks remain untouched)"
            )
        lines.extend([
            "",
            f"Account: {safe_user}",
            f"Performance profile: {safe_profile}",
            "",
            f"UEFI and legacy-BIOS boot are supported. No changes are made before you type {confirm_word}.",
        ])
        return "\n".join(lines)

    mode_labels = {
        "existing_partition": "Dedicated OS partition (existing partition)",
        "manual": "Manual partition layout (OS &amp; data separation)",
        "unallocated": "Create new Mark Linux partition from unallocated space",
        "alongside": "Create new Mark Linux partition from unallocated space",
    }
    is_unallocated = target.mode in {"unallocated", "alongside"}
    current_fs = _escape_markup(target.root_fstype or ("unallocated" if is_unallocated else "unformatted"))

    lines = [
        f"Mode: {mode_labels.get(target.mode, _escape_markup(target.mode))}",
        f"Target physical disk: {target.disk_path} ({human_size(target.disk_size_bytes)}, {model})",
    ]
    if is_unallocated:
        lines.append(
            f"Target partition: NEW partition in unallocated GPT space "
            f"(start sector {target.free_start_sector}, {human_size(target.free_size_bytes)})"
        )
        lines.append(f"Existing filesystem: unallocated -> Proposed filesystem: {target.filesystem}")
    else:
        data_note = ""
        if target.root_os_hint:
            data_note = f" [{_escape_markup(target.root_os_hint)}]"
        lines.append(
            f"Target partition: {target.root_partition} ({human_size(target.root_size_bytes)}){data_note}"
        )
        lines.append(f"Existing filesystem: {current_fs} -> Proposed filesystem: {target.filesystem}")

    lines.append("Mount point: /")
    lines.append(
        f"EFI partition (/boot/efi): {target.efi_partition} ({human_size(target.efi_size_bytes)}, "
        f"{target.efi_fstype or 'vfat'}, UUID: {_escape_markup(target.expected_efi_uuid or 'unknown')}) "
        "— PRESERVED (never formatted)"
    )

    if target.home_partition:
        home_fs = _escape_markup(target.home_fstype or "existing")
        lines.append(
            f"Home partition (/home): {target.home_partition} ({human_size(target.home_size_bytes)}, "
            f"{home_fs}) — PRESERVED (mounted without formatting)"
        )

    lines.append("")
    lines.append("Partitions to be modified:")
    if is_unallocated:
        lines.append(
            f"  - NEW partition on {target.disk_path} (start sector {target.free_start_sector}, "
            f"{human_size(target.free_size_bytes)}): CREATE and FORMAT as {target.filesystem}, mount at /"
        )
    else:
        lines.append(
            f"  - {target.root_partition} on {target.disk_path}: FORMAT ({current_fs} -> {target.filesystem}), "
            "mount at / (erases this partition only)"
        )

    lines.append("")
    lines.append("Partitions remaining untouched:")
    if target.untouched_partitions:
        for desc in target.untouched_partitions:
            lines.append(f"  - {_escape_markup(desc)}")
    else:
        if target.efi_partition:
            lines.append(f"  - {target.efi_partition} (/boot/efi, preserved without formatting)")
        if target.home_partition:
            lines.append(f"  - {target.home_partition} (/home, preserved without formatting)")
        lines.append("  - All other existing OS, data, and system partitions remain untouched")

    lines.extend([
        "",
        f"Account: {safe_user}",
        f"Performance profile: {safe_profile}",
        "",
        f"No disk writes are made before you type {confirm_word}.",
    ])
    return "\n".join(lines)


def confirm_installation(
    target: TargetSelection,
    username: str,
    performance_profile: str,
) -> bool:
    confirm_word = confirmation_word_for_mode(target.mode)
    summary = format_install_summary(target, username, performance_profile)
    ok_label = "Continue to erase" if target.mode == "erase_disk" else "Continue to install"
    if zenity(
        "--question", "--title", INSTALLER_TITLE, "--width", "740",
        "--text", summary,
        "--ok-label", ok_label, "--cancel-label", "Cancel",
    ) is None:
        return False
    answer = zenity(
        "--entry", "--title", INSTALLER_TITLE, "--width", "640",
        "--text", f"Type {confirm_word} to start the installation:",
        "--entry-text", "",
        capture=True,
    )
    if answer is None:
        return False
    return answer.strip() == confirm_word


def confirm_erase(disk: dict[str, object], username: str, performance_profile: str) -> bool:
    target = TargetSelection(
        mode="erase_disk",
        disk_path=str(disk["path"]),
        disk_size_bytes=int(disk["size"]),
        disk_model=str(disk["model"]),
    )
    return confirm_installation(target, username, performance_profile)


def build_backend_command(
    target: TargetSelection,
    settings: tuple[str, str, str, str, str],
    token_path: str,
) -> list[str]:
    """Assemble the exact pkexec /usr/local/bin/mark-install invocation."""
    username, full_name, timezone, keyboard, profile = settings
    command = [
        "pkexec", "/usr/local/bin/mark-install",
        "--yes",
        "--confirm-file", token_path,
        "--install-mode", target.mode,
        "--disk", target.disk_path,
        "--disk-size-bytes", str(target.disk_size_bytes),
        "--user", username,
        "--full-name", full_name,
        "--timezone", timezone,
        "--keyboard-layout", keyboard,
        "--performance-profile", profile,
        "--filesystem", target.filesystem,
        "--hostname", "marklinux",
        "--password-stdin",
    ]
    if target.root_partition:
        command.extend(["--root-partition", target.root_partition])
    if target.efi_partition:
        command.extend(["--efi-partition", target.efi_partition])
    if target.home_partition:
        command.extend(["--home-partition", target.home_partition])
    if target.free_start_sector is not None:
        command.extend(["--free-start-sector", str(target.free_start_sector)])
    if target.expected_root_partuuid:
        command.extend(["--expected-root-partuuid", target.expected_root_partuuid])
    if target.expected_efi_uuid:
        command.extend(["--expected-efi-uuid", target.expected_efi_uuid])
    if target.windows_esp_uuid:
        command.extend(["--windows-esp-uuid", target.windows_esp_uuid])
    return command


def launch_backend(
    target: TargetSelection | dict[str, object],
    settings: tuple[str, str, str, str, str],
) -> int:
    if isinstance(target, dict):
        target = TargetSelection(
            mode="erase_disk",
            disk_path=str(target["path"]),
            disk_size_bytes=int(target["size"]),
            disk_model=str(target["model"]),
        )

    username, _full_name, _timezone, _keyboard, profile = settings
    password = ask_password()
    if password is None or not confirm_installation(target, username, profile):
        return 0

    confirm_word = confirmation_word_for_mode(target.mode)

    # One-time confirmation token: the backend honors --yes only when this
    # token (containing ERASE or INSTALL) exists. It binds the privileged
    # invocation to the interactive confirmation dialog above.
    token_fd, token_path = tempfile.mkstemp(
        prefix="marklinux-installer-confirm-", dir="/tmp"
    )
    try:
        with os.fdopen(token_fd, "w", encoding="utf-8") as token_stream:
            token_stream.write(confirm_word + "\n")
        os.chmod(token_path, 0o600)

        command = build_backend_command(target, settings, token_path)
        progress_target = target.root_partition or target.disk_path
        try:
            process = subprocess.Popen(
                command,
                stdin=subprocess.PIPE,
                stdout=subprocess.PIPE,
                stderr=subprocess.STDOUT,
                text=True,
            )
        except OSError:
            return 1
        try:
            assert process.stdin is not None
            process.stdin.write(password + "\n")
            process.stdin.close()
            progress = subprocess.Popen(
                [
                    "zenity", "--progress", "--auto-close",
                    "--title", f"{INSTALLER_TITLE} - {progress_target}",
                ],
                stdin=subprocess.PIPE,
                text=True,
            )
            try:
                assert process.stdout is not None
                for line in process.stdout:
                    for zenity_line in parse_progress_line(line):
                        progress.stdin.write(zenity_line + "\n")  # type: ignore[union-attr]
                    progress.stdin.flush()  # type: ignore[union-attr]
                progress.stdin.write("100\n")  # type: ignore[union-attr]
                progress.stdin.close()  # type: ignore[union-attr]
                progress.wait()
            finally:
                if process.poll() is None:
                    process.terminate()
                process.wait()
        finally:
            try:
                os.unlink(token_path)
            except OSError:
                pass
    except OSError:
        try:
            os.unlink(token_path)
        except OSError:
            pass
        return 1
    if process.returncode != 0:
        return 1
    return 0


def main() -> int:
    intro = (
        "Mark Linux Installer supports dedicated OS partition installation (using an "
        "existing partition, manual partition layout with OS &amp; data separation, or "
        "unallocated GPT space while preserving EFI and all other partitions) as well "
        "as full-disk installation. No disk is touched before your final confirmation."
    )
    if zenity("--question", "--title", INSTALLER_TITLE, "--text", intro, "--width", "660") is None:
        return 0

    topology: dict[str, Any] | None = None
    try:
        topology = inspect_storage_topology()
    except (OSError, subprocess.SubprocessError, ValueError, RuntimeError):
        topology = None

    if topology is not None and should_offer_mode_picker(topology):
        mode = choose_install_mode(topology)
        if mode is None:
            return 0
    else:
        mode = "erase_disk"

    target: TargetSelection | None
    if mode in {"unallocated", "alongside"} and topology is not None:
        target = select_unallocated_target(topology)
    elif mode == "existing_partition" and topology is not None:
        target = select_existing_partition_target(topology)
    elif mode == "manual" and topology is not None:
        target = select_manual_target(topology)
    else:
        target = select_erase_disk_target(topology)

    if target is None:
        return 0

    default_profile = detect_recommended_profile()
    disk_stub: dict[str, object] = {
        "path": target.disk_path,
        "size": target.disk_size_bytes,
        "model": target.disk_model,
    }
    settings = collect_settings(disk_stub, default_profile)
    if settings is None:
        return 0
    status = launch_backend(target, settings)
    if status != 0:
        zenity(
            "--error", "--title", INSTALLER_TITLE,
            "--text", "The Mark Linux installation backend did not complete. No disk writes were lost on purpose before confirmation.",
            "--width", "560",
        )
    return 0


if __name__ == "__main__":
    try:
        sys.exit(main())
    except (OSError, ValueError, RuntimeError) as error:
        zenity(
            "--error", "--title", INSTALLER_TITLE,
            "--text", f"Installer front end failed: {_escape_markup(str(error))}",
            "--width", "620",
        )
        sys.exit(1)
