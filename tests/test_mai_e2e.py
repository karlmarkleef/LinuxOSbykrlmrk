"""End-to-end mock integration test harness for the MAI desktop APK pipeline.

Exercises the real compiled `mai-package-service` binary, real desktop scripts
(`mark-apk-review-install`, `mark-apk`, `mark-android-launch`), real APK
fixtures independently signed by official Google `apksigner`, real per-user
AF_UNIX IPC with SO_PEERCRED, real durable transaction journals, and real
`AppRegistry` persistence against a deterministic mock `waydroid` CLI + mock
Android Package Manager.

All temporary state stays strictly under `<repo>/builds/tmp`. No host LXC,
real Waydroid, WSL, VMware, root privileges, or `/tmp` writes are used.
NOTE: These are END-TO-END MOCK tests, not live Waydroid/Android runtime tests.
"""

from __future__ import annotations

import concurrent.futures
import configparser
import hashlib
import json
import os
from pathlib import Path
import shutil
import signal
import socket
import stat
import subprocess
import sys
import tempfile
import time
import unittest
import uuid
import xml.etree.ElementTree as ET


ROOT = Path(__file__).resolve().parents[1]
REPO_TMP = ROOT / "builds/tmp"
REPO_TMP.mkdir(parents=True, exist_ok=True)
AIROOTFS = ROOT / "os/arch-base/profiles/desktop/airootfs"
BIN_DIR = AIROOTFS / "usr/local/bin"
FIXTURES = ROOT / "android/apk-installer/testdata/apksigner"
LIBSECCOMP_DIR = ROOT / "builds/dependencies/libseccomp/usr/lib/x86_64-linux-gnu"

DEFAULT_SERVICE_BIN = Path(
    os.environ.get(
        "MAI_E2E_SERVICE_BIN",
        str(ROOT / "builds/artifacts/mai-package-service-x86_64-unknown-linux-gnu"),
    )
)


MOCK_WAYDROID_SCRIPT = r"""#!{python}
import fcntl
import hashlib
import json
import os
import pathlib
import sys
import time

STATE_PATH = pathlib.Path(os.environ["MAI_MOCK_WAYDROID_STATE"])
LOCK_PATH = STATE_PATH.with_suffix(".lock")
KNOWN_APKS = json.loads(os.environ["MAI_MOCK_KNOWN_APKS"])


def with_state(mutator):
    LOCK_PATH.parent.mkdir(parents=True, exist_ok=True)
    with LOCK_PATH.open("a+", encoding="utf-8") as lock_file:
        fcntl.flock(lock_file.fileno(), fcntl.LOCK_EX)
        try:
            state = json.loads(STATE_PATH.read_text(encoding="utf-8"))
            result = mutator(state)
            tmp = STATE_PATH.with_suffix(".json.tmp")
            tmp.write_text(json.dumps(state, indent=2), encoding="utf-8")
            os.replace(tmp, STATE_PATH)
            return result
        finally:
            fcntl.flock(lock_file.fileno(), fcntl.LOCK_UN)


def log_call(state, args):
    state.setdefault("calls", []).append(args)


args = sys.argv[1:]
if not args:
    print("mock waydroid: missing args", file=sys.stderr)
    sys.exit(2)

if args == ["--version"]:
    with_state(lambda s: log_call(s, args))
    print("Waydroid 1.6.3 (Android 13, LineageOS 20)")
    sys.exit(0)

if args == ["status"]:
    st = with_state(lambda s: (log_call(s, args), s.get("session_state", "STOPPED"))[1])
    print(f"Session:\t{st}")
    print(f"Container:\t{st}")
    sys.exit(0)

if args == ["session", "start"]:
    def do_start(s):
        log_call(s, args)
        if s.get("fail_session_start"):
            return False
        s["session_state"] = "RUNNING"
        return True
    if not with_state(do_start):
        print("mock waydroid: session start failed", file=sys.stderr)
        sys.exit(1)
    sys.exit(0)

if args == ["session", "stop"]:
    def do_stop(s):
        log_call(s, args)
        s["session_state"] = "STOPPED"
    with_state(do_stop)
    sys.exit(0)

if len(args) == 3 and args[0] == "prop" and args[1] == "get":
    key = args[2]
    val = with_state(lambda s: (log_call(s, args), s.get("props", {}).get(key))[1])
    if val is None:
        print(f"property {key} not found", file=sys.stderr)
        sys.exit(1)
    print(val)
    sys.exit(0)

if len(args) == 3 and args[0] == "app" and args[1] == "install":
    apk_path = pathlib.Path(args[2])
    if not apk_path.is_file():
        print(f"APK not found: {apk_path}", file=sys.stderr)
        sys.exit(1)
    digest = hashlib.sha256(apk_path.read_bytes()).hexdigest()
    meta = KNOWN_APKS.get(digest)
    delay = with_state(lambda s: float(s.get("delay_install_secs", 0.0)))
    if delay > 0:
        time.sleep(delay)

    def do_install(s):
        log_call(s, ["app", "install", str(apk_path), f"sha256:{digest}"])
        if meta is None:
            return ("err", f"unrecognized APK digest {digest}")
        pkg = meta["package_name"]
        if pkg in s.get("fail_install_for", []):
            return ("err", f"Android Package Manager rejected install of {pkg}")
        if pkg in s.get("silent_drop_install_for", []):
            # Simulate Waydroid returning exit 0 while Android PM did NOT install it.
            return ("ok_uninstalled", "")
        s.setdefault("packages", {})[pkg] = {
            "package_name": pkg,
            "version_code": meta["version_code"],
            "label": meta["label"],
            "activity": meta.get("activity", ""),
            "version_name": meta.get("version_name", ""),
        }
        return ("ok", "")

    outcome, detail = with_state(do_install)
    if outcome == "err":
        print(detail, file=sys.stderr)
        sys.exit(1)
    sys.exit(0)

if len(args) == 3 and args[0] == "app" and args[1] == "remove":
    pkg = args[2]
    def do_remove(s):
        log_call(s, args)
        if pkg in s.get("fail_remove_for", []):
            return False
        s.setdefault("packages", {}).pop(pkg, None)
        return True
    if not with_state(do_remove):
        print(f"Android Package Manager failed to remove {pkg}", file=sys.stderr)
        sys.exit(1)
    sys.exit(0)

if len(args) == 3 and args[0] == "app" and args[1] == "launch":
    pkg = args[2]
    def do_launch(s):
        log_call(s, args)
        s.setdefault("launched", []).append(pkg)
    with_state(do_launch)
    sys.exit(0)

if args == ["show-full-ui"]:
    with_state(lambda s: (log_call(s, args), s.setdefault("launched", []).append("FULL_UI")))
    sys.exit(0)

if args == ["app", "list"]:
    pkgs = with_state(lambda s: (log_call(s, args), dict(s.get("packages", {})))[1])
    for pkg, info in sorted(pkgs.items()):
        print(f"Name: {info.get('label', pkg)}")
        print(f"packageName: {pkg}")
        print()
    sys.exit(0)

if args[:2] == ["shell", "--"] and args[2:5] == ["pm", "list", "packages"]:
    pkgs = with_state(lambda s: (log_call(s, args), dict(s.get("packages", {})))[1])
    # Always include baseline Android framework package like real Android 13.
    print("package:android versionCode:33")
    for pkg, info in sorted(pkgs.items()):
        print(f"package:{pkg} versionCode:{info['version_code']}")
    sys.exit(0)

if args[:2] == ["shell", "--"] and args[2:4] == ["pm", "query-activities"]:
    pkgs = with_state(lambda s: (log_call(s, args), dict(s.get("packages", {})))[1])
    lines = []
    for pkg, info in sorted(pkgs.items()):
        act = info.get("activity") or ""
        if act:
            lines.append(f"{pkg}/{act}")
    if not lines:
        print("No activities found")
    else:
        for line in lines:
            print(line)
    sys.exit(0)

print(f"mock waydroid: unsupported command {args!r}", file=sys.stderr)
sys.exit(2)
"""


def write_executable(path: Path, content: str) -> None:
    path.write_text(content, encoding="utf-8")
    os.chmod(path, 0o755)


def known_apks_map() -> dict[str, dict]:
    mapping = {
        "rsa-v2v3.apk": {
            "package_name": "org.example.demo",
            "version_code": 1,
            "version_name": "1.0.0",
            "label": "Demo App",
            "activity": "org.example.demo.MainActivity",
        },
        "rsa-v2.apk": {
            "package_name": "org.example.demo",
            "version_code": 1,
            "version_name": "1.0.0",
            "label": "Demo App",
            "activity": "org.example.demo.MainActivity",
        },
        "rsa-v3.apk": {
            "package_name": "org.example.demo",
            "version_code": 1,
            "version_name": "1.0.0",
            "label": "Demo App",
            "activity": "org.example.demo.MainActivity",
        },
        "ec-p256-v2v3.apk": {
            "package_name": "org.example.demo",
            "version_code": 1,
            "version_name": "1.0.0",
            "label": "Demo App",
            "activity": "org.example.demo.MainActivity",
        },
        "rsa-v2v3-update-v2.apk": {
            "package_name": "org.example.demo",
            "version_code": 2,
            "version_name": "2.0.0",
            "label": "Demo App",
            "activity": "org.example.demo.MainActivity",
        },
        "rsa-v2v3-different-signer-v2.apk": {
            "package_name": "org.example.demo",
            "version_code": 2,
            "version_name": "2.0.0",
            "label": "Demo App",
            "activity": "org.example.demo.MainActivity",
        },
        "notes-v2v3.apk": {
            "package_name": "org.example.notes",
            "version_code": 1,
            "version_name": "1.0.0",
            "label": "Notes App",
            "activity": "org.example.notes.MainActivity",
        },
    }
    by_sha: dict[str, dict] = {}
    for filename, meta in mapping.items():
        digest = hashlib.sha256((FIXTURES / filename).read_bytes()).hexdigest()
        by_sha[digest] = meta
    return by_sha


class MaiE2EHarness:
    """Self-contained per-test harness running the real `mai-package-service`."""

    def __init__(self, root_dir: Path, *, service_bin: Path = DEFAULT_SERVICE_BIN) -> None:
        self.root = root_dir
        self.service_bin = service_bin
        self.bin_dir = root_dir / "bin"
        self.run_dir = root_dir / "run"
        self.state_home = root_dir / "state"
        self.home_dir = root_dir / "home"
        self.apk_dir = root_dir / "apks"
        for d in (self.bin_dir, self.run_dir, self.state_home, self.home_dir, self.apk_dir):
            d.mkdir(parents=True, exist_ok=True)

        self.socket_name = f"mai-test-e2e-{uuid.uuid4().hex[:16]}"
        self.waydroid_state = root_dir / "waydroid_state.json"
        self.zenity_log = root_dir / "zenity_calls.jsonl"
        self.notify_log = root_dir / "notify_calls.jsonl"
        self.service_log = root_dir / "service.log"
        self.server_proc: subprocess.Popen | None = None

        self._write_waydroid_state(
            {
                "session_state": "STOPPED",
                "props": {
                    "ro.build.version.sdk": "33",
                    "ro.product.cpu.abilist": "x86_64,x86",
                    "ro.product.cpu.abi": "x86_64",
                    "persist.waydroid.audio_mode": "pulse",
                    "persist.waydroid.network_mode": "bridge",
                    "persist.waydroid.storage_mode": "shared",
                },
                "packages": {},
                "calls": [],
                "launched": [],
            }
        )

        # Install real service binary wrapper + real desktop scripts into test bin_dir.
        write_executable(
            self.bin_dir / "mai-package-service",
            f'#!/usr/bin/env bash\nexec "{self.service_bin}" "$@"\n',
        )
        for script_name in ("mark-apk-review-install", "mark-apk", "mark-android-launch"):
            shutil.copy2(BIN_DIR / script_name, self.bin_dir / script_name)
            os.chmod(self.bin_dir / script_name, 0o755)

        # Mock waydroid CLI
        self.waydroid_cli = self.bin_dir / "waydroid"
        write_executable(
            self.waydroid_cli,
            MOCK_WAYDROID_SCRIPT.replace("{python}", sys.executable),
        )

        # Mock notify-send
        write_executable(
            self.bin_dir / "notify-send",
            f"""#!{sys.executable}
import json, pathlib, sys
with pathlib.Path({str(self.notify_log)!r}).open("a", encoding="utf-8") as fh:
    fh.write(json.dumps(sys.argv[1:]) + "\\n")
""",
        )

        self.set_zenity_behavior(exit_code=0)
        self.set_systemctl_behavior(exit_code=1, message="systemd user bus unavailable in mock test")

    def _write_waydroid_state(self, state: dict) -> None:
        self.waydroid_state.write_text(json.dumps(state, indent=2), encoding="utf-8")

    def read_waydroid_state(self) -> dict:
        return json.loads(self.waydroid_state.read_text(encoding="utf-8"))

    def mutate_waydroid_state(self, fn) -> None:
        state = self.read_waydroid_state()
        fn(state)
        self._write_waydroid_state(state)

    def set_zenity_behavior(
        self,
        *,
        exit_code: int = 0,
        mutate_file_on_question: tuple[Path, bytes] | None = None,
    ) -> None:
        mutate_code = ""
        if mutate_file_on_question is not None:
            target, payload = mutate_file_on_question
            mutate_code = (
                f"if '--question' in sys.argv:\n"
                f"    pathlib.Path({str(target)!r}).write_bytes({payload!r})\n"
            )
        write_executable(
            self.bin_dir / "zenity",
            f"""#!{sys.executable}
import json, pathlib, sys
with pathlib.Path({str(self.zenity_log)!r}).open("a", encoding="utf-8") as fh:
    fh.write(json.dumps(sys.argv[1:]) + "\\n")
{mutate_code}sys.exit({exit_code})
""",
        )

    def set_systemctl_behavior(self, *, exit_code: int = 1, message: str = "unavailable") -> None:
        write_executable(
            self.bin_dir / "systemctl",
            f"""#!{sys.executable}
import sys
if {exit_code} != 0:
    print({message!r}, file=sys.stderr)
sys.exit({exit_code})
""",
        )

    def env(self, extra: dict[str, str] | None = None) -> dict[str, str]:
        env = {
            "PATH": f"{self.bin_dir}:/usr/bin:/bin",
            "HOME": str(self.home_dir),
            "XDG_RUNTIME_DIR": str(self.run_dir),
            "XDG_STATE_HOME": str(self.state_home),
            "TMPDIR": str(REPO_TMP),
            "PYTHONDONTWRITEBYTECODE": "1",
            "MAI_ALLOW_TEST_ABSTRACT_SOCKET": "1",
            "MAI_SOCKET_PATH": f"@{self.socket_name}",
            "MAI_WAYDROID_CLI": str(self.waydroid_cli),
            "MAI_MOCK_WAYDROID_STATE": str(self.waydroid_state),
            "MAI_MOCK_KNOWN_APKS": json.dumps(known_apks_map()),
            "RUST_LOG": "info",
        }
        if LIBSECCOMP_DIR.is_dir():
            env["LD_LIBRARY_PATH"] = str(LIBSECCOMP_DIR)
        if extra:
            env.update(extra)
        return env

    def start_service(self, extra_env: dict[str, str] | None = None) -> None:
        log_fh = self.service_log.open("wb")
        self.server_proc = subprocess.Popen(
            [str(self.bin_dir / "mai-package-service"), "serve"],
            env=self.env(extra_env),
            stdout=log_fh,
            stderr=subprocess.STDOUT,
        )
        log_fh.close()
        deadline = time.monotonic() + 20.0
        while time.monotonic() < deadline:
            if self.server_proc.poll() is not None:
                log = self.service_log.read_text(encoding="utf-8", errors="replace")
                raise RuntimeError(
                    f"mai-package-service exited early ({self.server_proc.returncode}):\n{log}"
                )
            probe = self.run_cmd([str(self.bin_dir / "mai-package-service"), "status"])
            if probe.returncode == 0:
                return
            time.sleep(0.1)
        log = self.service_log.read_text(encoding="utf-8", errors="replace")
        raise RuntimeError(f"mai-package-service did not become ready:\n{log}")

    def stop_service(self) -> None:
        if self.server_proc is None:
            return
        if self.server_proc.poll() is None:
            self.run_cmd([str(self.bin_dir / "mai-package-service"), "shutdown"])
            try:
                self.server_proc.wait(timeout=10)
            except subprocess.TimeoutExpired:
                self.server_proc.send_signal(signal.SIGINT)
                try:
                    self.server_proc.wait(timeout=5)
                except subprocess.TimeoutExpired:
                    self.server_proc.kill()
                    self.server_proc.wait(timeout=5)
        self.server_proc = None

    def run_cmd(
        self,
        argv: list[str],
        *,
        extra_env: dict[str, str] | None = None,
        timeout: int = 30,
    ) -> subprocess.CompletedProcess:
        return subprocess.run(
            argv,
            env=self.env(extra_env),
            capture_output=True,
            text=True,
            encoding="utf-8",
            errors="replace",
            timeout=timeout,
            check=False,
        )

    def copy_fixture(self, fixture_name: str, dest_name: str | None = None) -> Path:
        dest = self.apk_dir / (dest_name or fixture_name)
        shutil.copy2(FIXTURES / fixture_name, dest)
        return dest

    def registry_path(self) -> Path:
        return self.state_home / "mai" / "app_registry.json"

    def read_registry_apps(self) -> dict[str, dict]:
        path = self.registry_path()
        if not path.is_file():
            return {}
        raw = json.loads(path.read_text(encoding="utf-8"))
        apps = raw.get("apps", {})
        by_pkg: dict[str, dict] = {}
        for entry in apps.values():
            pkg = entry.get("metadata", {}).get("package_name")
            if pkg:
                by_pkg[pkg] = entry
        return by_pkg

    def pending_journals(self) -> list[Path]:
        jdir = self.state_home / "mai" / "transactions"
        if not jdir.is_dir():
            return []
        return sorted(jdir.glob("*.json"))

    def staging_entries(self) -> list[Path]:
        sdir = self.state_home / "mai" / "staging"
        if not sdir.is_dir():
            return []
        return sorted(p for p in sdir.iterdir() if p.name.startswith("mai-install-"))

    def read_zenity_calls(self) -> list[list[str]]:
        if not self.zenity_log.is_file():
            return []
        return [
            json.loads(line)
            for line in self.zenity_log.read_text(encoding="utf-8").splitlines()
            if line.strip()
        ]


class MaiEndToEndMockTests(unittest.TestCase):
    """All 16 mandatory Phase E end-to-end mock scenarios."""

    @classmethod
    def setUpClass(cls) -> None:
        if not DEFAULT_SERVICE_BIN.is_file():
            raise unittest.SkipTest(f"mai-package-service binary not found: {DEFAULT_SERVICE_BIN}")

    def _new_harness(self) -> tuple[tempfile.TemporaryDirectory, MaiE2EHarness]:
        td = tempfile.TemporaryDirectory(prefix="mai-e2e-", dir=REPO_TMP)
        harness = MaiE2EHarness(Path(td.name))
        # unittest runs cleanups in LIFO order: stop_service must run before td.cleanup.
        self.addCleanup(td.cleanup)
        self.addCleanup(harness.stop_service)
        return td, harness

    # 1. Successful APK install (full pipeline including Unicode + spaces)
    def test_01_successful_apk_install_full_pipeline_unicode_and_spaces(self) -> None:
        _, h = self._new_harness()
        h.start_service()
        apk = h.copy_fixture("rsa-v2v3.apk", "Ứng dụng thử nghiệm 1.0.apk")

        res = h.run_cmd([sys.executable, "-B", str(h.bin_dir / "mark-apk-review-install"), "--", str(apk)])
        self.assertEqual(res.returncode, 0, res.stderr)
        envelope = json.loads(res.stdout)
        self.assertTrue(envelope["ok"])
        self.assertEqual(envelope["data"]["metadata"]["package_name"], "org.example.demo")

        # Verify Zenity dialog displayed real metadata, signer, SHA-256, permissions, and grant notice.
        zcalls = h.read_zenity_calls()
        self.assertEqual(len(zcalls), 1)
        ztext = "\n".join(zcalls[0])
        self.assertIn("org.example.demo", ztext)
        self.assertIn("1.0.0 (code 1)", ztext)
        self.assertIn("android.permission.INTERNET", ztext)
        self.assertIn("66b6e1079dee5bfa9fdfe20e1523c8cff169a968b5a5b40245453e606dcb997d", ztext)
        self.assertIn("NOT automatically granted", ztext)

        # Verify authoritative Android PM state, Registry state, journal & staging cleanliness.
        pm_pkgs = h.read_waydroid_state()["packages"]
        self.assertIn("org.example.demo", pm_pkgs)
        self.assertEqual(pm_pkgs["org.example.demo"]["version_code"], 1)

        reg = h.read_registry_apps()
        self.assertIn("org.example.demo", reg)
        self.assertEqual(reg["org.example.demo"]["install_state"], "installed")
        self.assertEqual(reg["org.example.demo"]["metadata"]["version_code"], 1)
        self.assertEqual(h.pending_journals(), [])
        self.assertEqual(h.staging_entries(), [])

        # Verify Launcher listing and launch routing through MAI.
        listed = h.run_cmd(["bash", str(h.bin_dir / "mark-android-launch"), "--list"])
        self.assertEqual(listed.returncode, 0, listed.stderr)
        listed_pkgs = [a["metadata"]["package_name"] for a in json.loads(listed.stdout)["data"]]
        self.assertIn("org.example.demo", listed_pkgs)

        launched = h.run_cmd(["bash", str(h.bin_dir / "mark-android-launch"), "--app", "org.example.demo"])
        self.assertEqual(launched.returncode, 0, launched.stderr)
        launch_data = json.loads(launched.stdout)["data"]
        self.assertTrue(launch_data["request_accepted"])
        self.assertFalse(launch_data["completion_confirmed"])
        self.assertIn("org.example.demo", h.read_waydroid_state()["launched"])

    # 2. Review cancelled
    def test_02_cancelled_review_does_not_install_or_modify_registry(self) -> None:
        _, h = self._new_harness()
        h.start_service()
        h.set_zenity_behavior(exit_code=1)
        apk = h.copy_fixture("rsa-v2v3.apk")

        res = h.run_cmd([sys.executable, "-B", str(h.bin_dir / "mark-apk-review-install"), "--", str(apk)])
        self.assertEqual(res.returncode, 130)
        self.assertNotIn("org.example.demo", h.read_waydroid_state()["packages"])
        self.assertNotIn("org.example.demo", h.read_registry_apps())
        self.assertEqual(h.pending_journals(), [])
        self.assertEqual(h.staging_entries(), [])

    # 3. APK modified after review (TOCTOU)
    def test_03_apk_modified_after_review_rejected_fail_closed(self) -> None:
        _, h = self._new_harness()
        h.start_service()
        apk = h.copy_fixture("rsa-v2v3.apk", "toctou.apk")
        tampered = (FIXTURES / "notes-v2v3.apk").read_bytes()
        h.set_zenity_behavior(exit_code=0, mutate_file_on_question=(apk, tampered))

        res = h.run_cmd([sys.executable, "-B", str(h.bin_dir / "mark-apk-review-install"), "--", str(apk)])
        self.assertNotEqual(res.returncode, 0)
        self.assertIn("changed", res.stderr.lower())
        self.assertEqual(h.read_waydroid_state()["packages"], {})
        self.assertNotIn("org.example.demo", h.read_registry_apps())
        self.assertNotIn("org.example.notes", h.read_registry_apps())
        self.assertEqual(h.pending_journals(), [])
        self.assertEqual(h.staging_entries(), [])

    # 4. Invalid / unsigned / bundle / symlink / traversal APKs
    def test_04_invalid_unsigned_bundle_symlink_and_traversal_rejected(self) -> None:
        _, h = self._new_harness()
        h.start_service()

        corrupt = h.apk_dir / "corrupt.apk"
        corrupt.write_bytes(b"not-a-zip")
        unsigned = h.copy_fixture("unsigned.apk")
        xapk = h.apk_dir / "split.xapk"
        xapk.write_bytes(b"PK\x03\x04")
        apks = h.apk_dir / "set.apks"
        apks.write_bytes(b"PK\x03\x04")
        real_signed = h.copy_fixture("rsa-v2v3.apk")
        symlink = h.apk_dir / "link.apk"
        os.symlink(real_signed, symlink)
        sub = h.apk_dir / "sub"
        sub.mkdir()
        traversal = sub / ".." / "rsa-v2v3.apk"

        for bad_path in (corrupt, unsigned, xapk, apks, symlink, traversal):
            res = h.run_cmd([sys.executable, "-B", str(h.bin_dir / "mark-apk-review-install"), "--", str(bad_path)])
            self.assertNotEqual(res.returncode, 0, f"expected rejection for {bad_path}")

        self.assertEqual(h.read_waydroid_state()["packages"], {})
        self.assertEqual(h.pending_journals(), [])
        self.assertEqual(h.staging_entries(), [])

    # 5. Service not running
    def test_05_service_not_running_shows_clear_error_and_leaves_state_clean(self) -> None:
        _, h = self._new_harness()
        # Deliberately do NOT start service; systemctl also fails.
        apk = h.copy_fixture("rsa-v2v3.apk")
        res = h.run_cmd([sys.executable, "-B", str(h.bin_dir / "mark-apk-review-install"), "--", str(apk)])
        self.assertNotEqual(res.returncode, 0)
        self.assertIn("MAI package service is not running", res.stderr)
        self.assertEqual(h.read_waydroid_state()["packages"], {})
        self.assertEqual(h.read_registry_apps(), {})

    # 6. IPC timeout
    def test_06_ipc_timeout_fails_cleanly_without_claiming_installed(self) -> None:
        _, h = self._new_harness()
        h.start_service(extra_env={"MAI_SERVER_OP_TIMEOUT_SECS": "1"})
        h.mutate_waydroid_state(lambda s: s.__setitem__("delay_install_secs", 3.0))
        apk = h.copy_fixture("rsa-v2v3.apk")

        res = h.run_cmd(
            [sys.executable, "-B", str(h.bin_dir / "mark-apk-review-install"), "--", str(apk)],
            extra_env={"MAI_CLIENT_TIMEOUT_SECS": "5"},
        )
        self.assertNotEqual(res.returncode, 0)
        self.assertIn("timed out", res.stderr.lower())
        # Immediately after timeout, Registry must not claim installed.
        self.assertNotIn("org.example.demo", h.read_registry_apps())

    # 7. Backend rejects install + silent exit-0 without PM confirmation
    def test_07_backend_rejection_and_unconfirmed_exit_zero_fail_closed(self) -> None:
        _, h = self._new_harness()
        h.start_service()
        apk = h.copy_fixture("rsa-v2v3.apk")

        # 7a: Backend returns explicit error
        h.mutate_waydroid_state(lambda s: s.__setitem__("fail_install_for", ["org.example.demo"]))
        res_err = h.run_cmd([sys.executable, "-B", str(h.bin_dir / "mark-apk-review-install"), "--", str(apk)])
        self.assertNotEqual(res_err.returncode, 0)
        self.assertNotIn("org.example.demo", h.read_registry_apps())
        self.assertEqual(h.pending_journals(), [])
        self.assertEqual(h.staging_entries(), [])

        # 7b: Waydroid exits 0 without installing in Android PM -> MAI must NOT claim installed!
        def set_silent_drop(s):
            s["fail_install_for"] = []
            s["silent_drop_install_for"] = ["org.example.demo"]
        h.mutate_waydroid_state(set_silent_drop)
        res_drop = h.run_cmd([sys.executable, "-B", str(h.bin_dir / "mark-apk-review-install"), "--", str(apk)])
        self.assertNotEqual(res_drop.returncode, 0)
        self.assertIn("absent", res_drop.stderr.lower())
        self.assertNotIn("org.example.demo", h.read_registry_apps())
        self.assertEqual(h.pending_journals(), [])
        self.assertEqual(h.staging_entries(), [])

    # 8. Update succeeds (same signer, newer version)
    def test_08_update_succeeds_with_same_signer_and_newer_version(self) -> None:
        _, h = self._new_harness()
        h.start_service()
        v1 = h.copy_fixture("rsa-v2v3.apk")
        v2 = h.copy_fixture("rsa-v2v3-update-v2.apk")

        r1 = h.run_cmd([sys.executable, "-B", str(h.bin_dir / "mark-apk-review-install"), "--", str(v1)])
        self.assertEqual(r1.returncode, 0, r1.stderr)

        r2 = h.run_cmd([sys.executable, "-B", str(h.bin_dir / "mark-apk-review-install"), "--update", "--", str(v2)])
        self.assertEqual(r2.returncode, 0, r2.stderr)

        self.assertEqual(h.read_waydroid_state()["packages"]["org.example.demo"]["version_code"], 2)
        reg = h.read_registry_apps()["org.example.demo"]
        self.assertEqual(reg["install_state"], "installed")
        self.assertEqual(reg["metadata"]["version_code"], 2)
        self.assertIn("android.permission.CAMERA", reg["metadata"]["permissions"])
        self.assertEqual(h.pending_journals(), [])
        self.assertEqual(h.staging_entries(), [])

    # 9. Update fails (different signer, downgrade, absent package, backend failure rollback)
    def test_09_update_failures_preserve_signing_continuity_and_previous_snapshot(self) -> None:
        _, h = self._new_harness()
        h.start_service()
        v1 = h.copy_fixture("rsa-v2v3.apk")
        v2_same = h.copy_fixture("rsa-v2v3-update-v2.apk")
        v2_diff = h.copy_fixture("rsa-v2v3-different-signer-v2.apk")
        absent_apk = h.copy_fixture("notes-v2v3.apk")

        # 9a: Update on non-existent package fails.
        r_absent = h.run_cmd([sys.executable, "-B", str(h.bin_dir / "mark-apk-review-install"), "--update", "--", str(absent_apk)])
        self.assertNotEqual(r_absent.returncode, 0)
        self.assertNotIn("org.example.notes", h.read_registry_apps())

        # Install v1 cleanly.
        self.assertEqual(
            h.run_cmd([sys.executable, "-B", str(h.bin_dir / "mark-apk-review-install"), "--", str(v1)]).returncode,
            0,
        )

        # 9b: Different signer rejected!
        r_diff = h.run_cmd([sys.executable, "-B", str(h.bin_dir / "mark-apk-review-install"), "--update", "--", str(v2_diff)])
        self.assertNotEqual(r_diff.returncode, 0)
        self.assertIn("signer", r_diff.stderr.lower())
        self.assertEqual(h.read_registry_apps()["org.example.demo"]["metadata"]["version_code"], 1)

        # 9c: Backend failure mid-update restores previous Registry snapshot (v1 Installed)!
        h.mutate_waydroid_state(lambda s: s.__setitem__("fail_install_for", ["org.example.demo"]))
        r_fail = h.run_cmd([sys.executable, "-B", str(h.bin_dir / "mark-apk-review-install"), "--update", "--", str(v2_same)])
        self.assertNotEqual(r_fail.returncode, 0)
        reg_after_fail = h.read_registry_apps()["org.example.demo"]
        self.assertEqual(reg_after_fail["install_state"], "installed")
        self.assertEqual(reg_after_fail["metadata"]["version_code"], 1)
        self.assertEqual(h.pending_journals(), [])
        self.assertEqual(h.staging_entries(), [])

        # Clear fault, upgrade to v2, then verify downgrade to v1 is rejected!
        h.mutate_waydroid_state(lambda s: s.__setitem__("fail_install_for", []))
        self.assertEqual(
            h.run_cmd([sys.executable, "-B", str(h.bin_dir / "mark-apk-review-install"), "--update", "--", str(v2_same)]).returncode,
            0,
        )
        r_down = h.run_cmd([sys.executable, "-B", str(h.bin_dir / "mark-apk-review-install"), "--update", "--", str(v1)])
        self.assertNotEqual(r_down.returncode, 0)
        self.assertIn("downgrade", r_down.stderr.lower())
        self.assertEqual(h.read_registry_apps()["org.example.demo"]["metadata"]["version_code"], 2)

    # 10. Uninstall succeeds
    def test_10_uninstall_succeeds_and_removes_from_pm_registry_and_launcher(self) -> None:
        _, h = self._new_harness()
        h.start_service()
        apk = h.copy_fixture("rsa-v2v3.apk")
        self.assertEqual(
            h.run_cmd([sys.executable, "-B", str(h.bin_dir / "mark-apk-review-install"), "--", str(apk)]).returncode,
            0,
        )

        res = h.run_cmd(["bash", str(h.bin_dir / "mark-apk"), "uninstall", "org.example.demo"])
        self.assertEqual(res.returncode, 0, res.stderr)
        data = json.loads(res.stdout)["data"]
        self.assertTrue(data["package_removed"])
        self.assertTrue(data["registry_removed"])

        self.assertNotIn("org.example.demo", h.read_waydroid_state()["packages"])
        self.assertNotIn("org.example.demo", h.read_registry_apps())
        self.assertEqual(h.pending_journals(), [])

        launch_fail = h.run_cmd(["bash", str(h.bin_dir / "mark-android-launch"), "--app", "org.example.demo"])
        self.assertNotEqual(launch_fail.returncode, 0)

    # 11. Uninstall non-existent package
    def test_11_uninstall_nonexistent_package_preserves_other_packages(self) -> None:
        _, h = self._new_harness()
        h.start_service()
        notes = h.copy_fixture("notes-v2v3.apk")
        self.assertEqual(
            h.run_cmd([sys.executable, "-B", str(h.bin_dir / "mark-apk-review-install"), "--", str(notes)]).returncode,
            0,
        )

        res = h.run_cmd(["bash", str(h.bin_dir / "mark-apk"), "uninstall", "org.example.absent"])
        self.assertEqual(res.returncode, 0, res.stderr)
        data = json.loads(res.stdout)["data"]
        self.assertFalse(data["package_removed"])
        self.assertFalse(data["registry_removed"])
        self.assertIn("org.example.notes", h.read_registry_apps())

    # 12. Registry reconciliation
    def test_12_registry_reconciliation_syncs_external_pm_changes(self) -> None:
        _, h = self._new_harness()
        h.start_service()
        apk = h.copy_fixture("rsa-v2v3.apk")
        self.assertEqual(
            h.run_cmd([sys.executable, "-B", str(h.bin_dir / "mark-apk-review-install"), "--", str(apk)]).returncode,
            0,
        )

        # Simulate out-of-band Android PM removal + addition.
        def mutate_pm(s):
            s["packages"].pop("org.example.demo", None)
            s["packages"]["org.example.external"] = {
                "package_name": "org.example.external",
                "version_code": 7,
                "label": "External App",
                "activity": "org.example.external.HomeActivity",
                "version_name": "7.0",
            }
        h.mutate_waydroid_state(mutate_pm)

        res = h.run_cmd(["bash", str(h.bin_dir / "mark-apk"), "reconcile"])
        self.assertEqual(res.returncode, 0, res.stderr)
        reg = h.read_registry_apps()
        self.assertNotIn("org.example.demo", reg)
        self.assertIn("org.example.external", reg)
        self.assertEqual(reg["org.example.external"]["install_state"], "installed")
        self.assertEqual(
            reg["org.example.external"]["metadata"]["activity_name"],
            "org.example.external.HomeActivity",
        )

    # 13. Recovery after interrupted transaction + orphaned staging dir
    def test_13_startup_recovery_resolves_interrupted_journals_and_cleans_staging(self) -> None:
        _, h = self._new_harness()
        mai_state = h.state_home / "mai"
        tx_dir = mai_state / "transactions"
        staging_dir = mai_state / "staging"
        tx_dir.mkdir(parents=True, exist_ok=True)
        orphan = staging_dir / "mai-install-00000000-0000-0000-0000-00000000dead"
        orphan.mkdir(parents=True, exist_ok=True)
        (orphan / "application.apk").write_bytes(b"leftover-staged-bytes")
        unrelated = staging_dir / "unrelated-file.txt"
        unrelated.write_text("do-not-delete", encoding="utf-8")

        # Seed PM with org.example.committed present, org.example.aborted absent.
        def seed_pm(s):
            s["packages"]["org.example.committed"] = {
                "package_name": "org.example.committed",
                "version_code": 5,
                "label": "Committed App",
                "activity": "org.example.committed.Main",
                "version_name": "5.0",
            }
        h.mutate_waydroid_state(seed_pm)

        def write_journal(pkg: str, vcode: int, activity: str) -> None:
            tx_id = str(uuid.uuid4())
            metadata = {
                "package_name": pkg,
                "activity_name": activity,
                "label": pkg,
                "version_name": f"{vcode}.0",
                "version_code": vcode,
                "icon_path": None,
                "categories": [],
                "permissions": [],
                "min_sdk_version": 26,
                "target_sdk_version": 34,
                "supports_native_x86_64": True,
                "supports_native_arm64": False,
                "requires_arm_translation": False,
                "icon_data": None,
                "signer_sha256": None,
            }
            entry = {
                "transaction_id": tx_id,
                "operation": "Install",
                "package_name": pkg,
                "previous": None,
                "pending_metadata": metadata,
                "pending_config": {
                    "app_id": f"{pkg}/{activity}",
                    "metadata": metadata,
                    "window_config": {
                        "initial_width": 1024,
                        "initial_height": 768,
                        "min_width": 320,
                        "min_height": 240,
                        "max_width": None,
                        "max_height": None,
                        "resizable": True,
                        "fullscreen": False,
                        "always_on_top": False,
                        "decorations": True,
                        "opacity": 1.0,
                    },
                    "resource_limits": {
                        "max_memory_mb": 2048,
                        "max_cpu_percent": 80.0,
                        "max_gpu_memory_mb": 1024,
                        "max_fds": 1024,
                    },
                    "auto_start": False,
                    "auto_restart": True,
                    "restart_policy": "OnFailure",
                },
                "apk_path": None,
                "created_at": {"secs_since_epoch": 1700000000, "nanos_since_epoch": 0},
            }
            (tx_dir / f"{tx_id}.json").write_text(json.dumps(entry, indent=2), encoding="utf-8")

        write_journal("org.example.aborted", 1, "org.example.aborted.Main")
        write_journal("org.example.committed", 5, "org.example.committed.Main")

        h.start_service()

        self.assertFalse(orphan.exists(), "orphaned mai-install-* staging dir must be cleaned")
        self.assertTrue(unrelated.is_file(), "unrelated files must not be deleted")
        self.assertEqual(h.pending_journals(), [])
        reg = h.read_registry_apps()
        self.assertNotIn("org.example.aborted", reg)
        self.assertIn("org.example.committed", reg)
        self.assertEqual(reg["org.example.committed"]["install_state"], "installed")

    # 14. Concurrent install requests
    def test_14_concurrent_install_requests_same_and_distinct_packages(self) -> None:
        _, h = self._new_harness()
        h.start_service()
        demo = h.copy_fixture("rsa-v2v3.apk")
        notes = h.copy_fixture("notes-v2v3.apk")

        def run_install(path: Path) -> subprocess.CompletedProcess:
            return h.run_cmd([sys.executable, "-B", str(h.bin_dir / "mark-apk-review-install"), "--", str(path)])

        # Same package concurrently -> exactly 1 succeeds, 1 fails cleanly (already installed).
        with concurrent.futures.ThreadPoolExecutor(max_workers=2) as pool:
            f1 = pool.submit(run_install, demo)
            f2 = pool.submit(run_install, demo)
            results = [f1.result(), f2.result()]
        codes = sorted(r.returncode for r in results)
        self.assertEqual(codes[0], 0, f"expected 1 success: {[r.stderr for r in results]}")
        self.assertNotEqual(codes[1], 0, "duplicate concurrent install must not both succeed")
        self.assertIn("org.example.demo", h.read_registry_apps())

        # Distinct package concurrently with status/list calls -> succeeds cleanly.
        with concurrent.futures.ThreadPoolExecutor(max_workers=3) as pool:
            f_notes = pool.submit(run_install, notes)
            f_list = pool.submit(h.run_cmd, ["bash", str(h.bin_dir / "mark-apk"), "list"])
            f_diag = pool.submit(h.run_cmd, ["bash", str(h.bin_dir / "mark-apk"), "diagnostics"])
            r_notes, r_list, r_diag = f_notes.result(), f_list.result(), f_diag.result()
        self.assertEqual(r_notes.returncode, 0, r_notes.stderr)
        self.assertEqual(r_list.returncode, 0, r_list.stderr)
        self.assertEqual(r_diag.returncode, 0, r_diag.stderr)
        reg = h.read_registry_apps()
        self.assertIn("org.example.demo", reg)
        self.assertIn("org.example.notes", reg)
        self.assertEqual(h.pending_journals(), [])
        self.assertEqual(h.staging_entries(), [])

    # 15. Stale socket & single-instance lock + malformed/oversized IPC handling
    def test_15_single_instance_lock_and_protocol_abuse_protection(self) -> None:
        _, h = self._new_harness()
        h.start_service()

        # Second service instance against same runtime dir must fail via package-service.lock.
        dup = h.run_cmd([str(h.bin_dir / "mai-package-service"), "serve"], timeout=10)
        self.assertNotEqual(dup.returncode, 0)
        self.assertIn("already holds", dup.stderr)

        # Send oversized (>64 KiB) raw IPC frame directly over abstract AF_UNIX socket.
        with socket.socket(socket.AF_UNIX, socket.SOCK_STREAM) as sock:
            sock.settimeout(5)
            sock.connect(b"\0" + h.socket_name.encode("ascii"))
            sock.sendall(b"x" * (65 * 1024) + b"\n")
            resp = json.loads(sock.recv(8192).decode("utf-8"))
            self.assertFalse(resp["ok"])
            self.assertEqual(resp["error"]["code"], "invalid_request")

        # Send unsupported protocol version.
        with socket.socket(socket.AF_UNIX, socket.SOCK_STREAM) as sock:
            sock.settimeout(5)
            sock.connect(b"\0" + h.socket_name.encode("ascii"))
            sock.sendall(b'{"protocol":99,"request_id":"req-bad","op":"status"}\n')
            resp = json.loads(sock.recv(8192).decode("utf-8"))
            self.assertFalse(resp["ok"])
            self.assertEqual(resp["error"]["code"], "unsupported_protocol")

        # Server must remain healthy after rejecting both bad clients.
        healthy = h.run_cmd([str(h.bin_dir / "mai-package-service"), "diagnostics"])
        self.assertEqual(healthy.returncode, 0, healthy.stderr)
        diag = json.loads(healthy.stdout)["data"]
        self.assertEqual(diag["protocol_version"], 1)
        self.assertEqual(diag["permission_grants_owner"], "android_package_manager")
        self.assertFalse(diag["desktop_bridges_integrated"])

    # 16. Launcher only exposes PM-confirmed installed packages + desktop/MIME/systemd linkage
    def test_16_launcher_lists_only_pm_confirmed_packages_and_desktop_links_resolve(self) -> None:
        _, h = self._new_harness()
        h.start_service()

        demo = h.copy_fixture("rsa-v2v3.apk")
        notes = h.copy_fixture("notes-v2v3.apk")
        unsigned = h.copy_fixture("unsigned.apk")

        # 1) Install demo -> confirmed
        self.assertEqual(
            h.run_cmd([sys.executable, "-B", str(h.bin_dir / "mark-apk-review-install"), "--", str(demo)]).returncode,
            0,
        )
        # 2) Cancel notes -> must NOT appear
        h.set_zenity_behavior(exit_code=1)
        self.assertEqual(
            h.run_cmd([sys.executable, "-B", str(h.bin_dir / "mark-apk-review-install"), "--", str(notes)]).returncode,
            130,
        )
        # 3) Unsigned -> must NOT appear
        h.set_zenity_behavior(exit_code=0)
        self.assertNotEqual(
            h.run_cmd([sys.executable, "-B", str(h.bin_dir / "mark-apk-review-install"), "--", str(unsigned)]).returncode,
            0,
        )
        # 4) Failed backend install for notes -> must NOT appear
        h.mutate_waydroid_state(lambda s: s.__setitem__("fail_install_for", ["org.example.notes"]))
        self.assertNotEqual(
            h.run_cmd([sys.executable, "-B", str(h.bin_dir / "mark-apk-review-install"), "--", str(notes)]).returncode,
            0,
        )

        # Launcher list must show ONLY org.example.demo (plus baseline 'android' if synced? Check exact!)
        listed = h.run_cmd(["bash", str(h.bin_dir / "mark-android-launch"), "--list"])
        self.assertEqual(listed.returncode, 0, listed.stderr)
        entries = json.loads(listed.stdout)["data"]
        pkgs = {entry["metadata"]["package_name"] for entry in entries}
        self.assertIn("org.example.demo", pkgs)
        self.assertNotIn("org.example.notes", pkgs)
        for entry in entries:
            self.assertEqual(entry["install_state"], "installed")

        # Verify every desktop/MIME/systemd link in the actual ISO overlay resolves cleanly.
        mime_xml = AIROOTFS / "usr/share/mime/packages/mark-apk.xml"
        root = ET.parse(mime_xml).getroot()
        ns = {"m": "http://www.freedesktop.org/standards/shared-mime-info"}
        mime_type = root.find("m:mime-type", ns).attrib["type"]
        self.assertEqual(mime_type, "application/vnd.android.package-archive")

        for mimeapps_path in (
            AIROOTFS / "usr/share/applications/mimeapps.list",
            AIROOTFS / "etc/skel/.config/mimeapps.list",
        ):
            cfg = configparser.ConfigParser(interpolation=None)
            cfg.read(mimeapps_path, encoding="utf-8")
            desktop_name = cfg["Default Applications"][mime_type]
            desktop_file = AIROOTFS / "usr/share/applications" / desktop_name
            self.assertTrue(desktop_file.is_file(), f"missing desktop handler {desktop_file}")
            dcfg = configparser.ConfigParser(interpolation=None)
            dcfg.read(desktop_file, encoding="utf-8")
            exec_bin = dcfg["Desktop Entry"]["Exec"].split()[0]
            self.assertTrue(
                (AIROOTFS / exec_bin.lstrip("/")).is_file(),
                f"desktop Exec target missing from overlay: {exec_bin}",
            )

        unit = configparser.ConfigParser(interpolation=None)
        unit.read(AIROOTFS / "usr/lib/systemd/user/mai-package-service.service", encoding="utf-8")
        service_exec = unit["Service"]["ExecStart"].split()[0]
        self.assertEqual(service_exec, "/usr/local/bin/mai-package-service")
        self.assertEqual(unit["Unit"]["ConditionFileIsExecutable"], service_exec)
        profiledef = (ROOT / "os/arch-base/profiles/desktop/profiledef.sh").read_text(encoding="utf-8")
        self.assertIn(f'["{service_exec}"]="0:0:755"', profiledef)


if __name__ == "__main__":
    unittest.main()
