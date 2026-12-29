#!/usr/bin/env python3
"""Comprehensive unit, integration, and negative security tests for MAI runtime broker & system integration.

All temporary files live strictly inside builds/tmp/ (zero /tmp writes, zero
__pycache__ inside airootfs/, zero private keys, zero host mutations).
"""

from __future__ import annotations

import configparser
import hashlib
import importlib.util
from importlib.machinery import SourceFileLoader
import json
import os
import pathlib
import re
import shutil
import signal
import socket
import stat
import subprocess
import sys
import tempfile
import time
import unittest

# Prevent bytecode generation inside airootfs/ when loading overlay Python modules.
sys.dont_write_bytecode = True

ROOT = pathlib.Path(__file__).resolve().parents[1]
REPO_TMP = ROOT / "builds/tmp"
REPO_TMP.mkdir(parents=True, exist_ok=True)
PROFILE_DESKTOP = ROOT / "os/arch-base/profiles/desktop"
AIROOTFS = PROFILE_DESKTOP / "airootfs"

BROKER_BIN = AIROOTFS / "usr/local/libexec/mark-waydroid-brokerd"
CONFIGURE_BIN = AIROOTFS / "usr/local/bin/mark-waydroid-configure"
VERIFY_IMAGES_BIN = AIROOTFS / "usr/local/bin/mark-waydroid-verify-images"
BINDERFS_BIN = AIROOTFS / "usr/local/bin/mark-binderfs-setup"
SLEEP_HOOK_BIN = AIROOTFS / "usr/lib/systemd/system-sleep/50-mark-waydroid"
MARK_APK_OVERLAY = AIROOTFS / "usr/local/bin/mark-apk"
MARK_APK_REPO = ROOT / "android/package-manager/mark-apk"
REVIEW_BIN = AIROOTFS / "usr/local/bin/mark-apk-review-install"
PYCLIP_INIT = AIROOTFS / "usr/local/lib/marklinux-python/pyclip/__init__.py"


def load_python_module(name: str, path: pathlib.Path):
    loader = SourceFileLoader(name, str(path))
    spec = importlib.util.spec_from_loader(name, loader)
    assert spec is not None and spec.loader is not None
    mod = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(mod)
    return mod


BROKER_MOD = load_python_module("mark_waydroid_brokerd_mod", BROKER_BIN)
PYCLIP_MOD = load_python_module("marklinux_pyclip_mod", PYCLIP_INIT)
REVIEW_MOD = load_python_module("mark_apk_review_install_mod", REVIEW_BIN)


def write_executable(path: pathlib.Path, content: str) -> None:
    path.write_text(content, encoding="utf-8")
    path.chmod(path.stat().st_mode | stat.S_IXUSR | stat.S_IXGRP | stat.S_IXOTH)


def send_broker_raw(addr: str, raw_bytes: bytes) -> dict:
    sock = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
    sock.settimeout(5.0)
    try:
        sock.connect("\0" + addr[1:] if addr.startswith("@") else addr)
        sock.sendall(raw_bytes)
        chunks = bytearray()
        while True:
            data = sock.recv(4096)
            if not data:
                break
            chunks.extend(data)
            if b"\n" in data:
                break
        return json.loads(chunks.decode("utf-8").splitlines()[0])
    finally:
        sock.close()


def send_broker_json(addr: str, payload: dict) -> dict:
    return send_broker_raw(addr, (json.dumps(payload) + "\n").encode("utf-8"))


class WaydroidBrokerLiveSocketTests(unittest.TestCase):
    def setUp(self) -> None:
        self._tmp = tempfile.TemporaryDirectory(dir=REPO_TMP, prefix="broker-test-")
        self.work = pathlib.Path(self._tmp.name)
        self.log_path = self.work / "mock-calls.jsonl"
        self.fake_bin = self.work / "bin"
        self.fake_bin.mkdir()

        # Synthetic X.509 DER certificate bytes (length > 64 hex chars, valid DER sequence prefix 0x30 0x82)
        self.active_der = bytes.fromhex("30820048") + b"MARKLINUX-ACTIVE-TEST-CERT-BYTES-0123456789ABCDEF" * 2
        self.active_der_hex = self.active_der.hex()
        self.active_sha256 = hashlib.sha256(self.active_der).hexdigest()
        self.past_der = bytes.fromhex("30820048") + b"MARKLINUX-PAST-ROTATED-CERT-BYTES-FEDCBA987654321" * 2
        self.past_der_hex = self.past_der.hex()

        self.fake_waydroid = self.fake_bin / "waydroid"
        write_executable(
            self.fake_waydroid,
            f"""#!{sys.executable}
import json, pathlib, sys
log = pathlib.Path({str(self.log_path)!r})
with log.open("a", encoding="utf-8") as fh:
    fh.write(json.dumps({{"bin": "waydroid", "argv": sys.argv[1:]}}) + "\\n")

args = sys.argv[1:]
if len(args) >= 2 and args[0] == "shell" and args[1] == "--":
    cmd = args[2:]
    if cmd == ["pm", "list", "packages", "--user", "0", "--show-versioncode"]:
        print("package:org.example.calc versionCode:42")
        print("package:org.example.notes versionCode:7")
        sys.exit(0)
    if cmd == ["pm", "query-activities", "--components", "--user", "0", "-a", "android.intent.action.MAIN", "-c", "android.intent.category.LAUNCHER"]:
        print("org.example.calc/.MainActivity")
        print("org.example.notes/org.example.notes.HomeActivity")
        sys.exit(0)
    if cmd == ["dumpsys", "package", "org.example.calc"]:
        print("Packages:")
        print("  Package [org.example.calc] (12345):")
        print("    versionCode=42 minSdk=26 targetSdk=34")
        print("    signatures=PackageSignatures{{abc123 version:3, signatures:[{self.active_der_hex}], past signatures:[{self.past_der_hex}]}}")
        sys.exit(0)
    if cmd == ["dumpsys", "package", "org.example.short"]:
        print("  Package [org.example.short]:")
        print("    versionCode=9")
        print("    signatures=PackageSignatures{{def456 version:2, signatures:[a1b2c3d4], past signatures:[]}}")
        sys.exit(0)
    if cmd == ["/system/bin/getprop", "sys.boot_completed"]:
        print("1")
        sys.exit(0)
    if cmd == ["/system/bin/getprop", "ro.hardware.egl"]:
        print("swiftshader")
        sys.exit(0)
    if cmd == ["/system/bin/service", "check", "SurfaceFlinger"]:
        print("Service SurfaceFlinger: found")
        sys.exit(0)
    if cmd == ["/system/bin/service", "check", "package"]:
        print("Service package: found")
        sys.exit(0)
    if cmd[:5] == ["/system/bin/am", "start", "-W", "--user", "0"]:
        print("Starting: Intent {{ cmp=" + cmd[-1] + " }}")
        print("Status: ok")
        print("LaunchState: COLD")
        sys.exit(0)
    if cmd[:2] == ["/system/bin/monkey", "-p"]:
        print("Events injected: 1")
        sys.exit(0)
    if cmd == ["/system/bin/pidof", "org.example.calc"]:
        print("9876 9877")
        sys.exit(0)
    if cmd == ["/system/bin/pidof", "org.example.stopped"]:
        sys.exit(1)
    if cmd == ["/system/bin/am", "force-stop", "--user", "0", "org.example.calc"]:
        sys.exit(0)
print("unexpected mock waydroid args: " + repr(args), file=sys.stderr)
sys.exit(2)
""",
        )

        self.fake_lxc_info = self.fake_bin / "lxc-info"
        write_executable(
            self.fake_lxc_info,
            f"""#!{sys.executable}
import json, pathlib, sys
log = pathlib.Path({str(self.log_path)!r})
with log.open("a", encoding="utf-8") as fh:
    fh.write(json.dumps({{"bin": "lxc-info", "argv": sys.argv[1:]}}) + "\\n")
if "-P" not in sys.argv[1:] or "/var/lib/waydroid/lxc" not in sys.argv[1:]:
    print("waydroid doesn't exist", file=sys.stderr)
    sys.exit(1)
print("State:          RUNNING")
print("PID:            4242")
""",
        )

        # Synthetic cgroup v2 directory
        self.cgroup_dir = self.work / "cgroup"
        self.cgroup_dir.mkdir()
        (self.cgroup_dir / "memory.current").write_text("536870912\n", encoding="utf-8")
        (self.cgroup_dir / "memory.peak").write_text("734003200\n", encoding="utf-8")
        (self.cgroup_dir / "memory.high").write_text("2147483648\n", encoding="utf-8")
        (self.cgroup_dir / "memory.max").write_text("2684354560\n", encoding="utf-8")
        (self.cgroup_dir / "pids.current").write_text("142\n", encoding="utf-8")
        (self.cgroup_dir / "pids.max").write_text("2048\n", encoding="utf-8")
        (self.cgroup_dir / "memory.pressure").write_text(
            "some avg10=0.00 avg60=0.00 avg300=0.00 total=12\n"
            "full avg10=0.00 avg60=0.00 avg300=0.00 total=0\n",
            encoding="utf-8",
        )

        # Synthetic dev_dir + binder_logs + mountinfo
        self.dev_dir = self.work / "dev"
        (self.dev_dir / "binderfs/binder_logs").mkdir(parents=True)
        (self.dev_dir / "binderfs/binder_logs/stats").write_text(
            "binder stats:\nBC_TRANSACTION: 120\n", encoding="utf-8"
        )
        (self.dev_dir / "binderfs/anbox-binder").write_bytes(b"")
        (self.dev_dir / "binderfs/anbox-vndbinder").write_bytes(b"")
        (self.dev_dir / "binderfs/anbox-hwbinder").write_bytes(b"")
        (self.dev_dir / "binderfs/binder-control").write_bytes(b"")

        self.mountinfo_path = self.work / "mountinfo"
        self.mountinfo_path.write_text(
            "101 24 0:51 / /dev/binderfs rw,relatime shared:60 - binder binder rw,stats=global\n"
            "102 24 0:52 / /run rw,nosuid,nodev - tmpfs tmpfs rw\n",
            encoding="utf-8",
        )

        self.sock_addr = f"@mark-broker-test-{os.getpid()}-{int(time.time() * 1000) % 100000}"
        env = os.environ.copy()
        env["PYTHONDONTWRITEBYTECODE"] = "1"
        self.proc = subprocess.Popen(
            [
                sys.executable,
                "-B",
                str(BROKER_BIN),
                "--socket",
                self.sock_addr,
                "--waydroid-bin",
                str(self.fake_waydroid),
                "--lxc-info-bin",
                str(self.fake_lxc_info),
                "--cgroup-dir",
                str(self.cgroup_dir),
                "--dev-dir",
                str(self.dev_dir),
                "--mountinfo-path",
                str(self.mountinfo_path),
            ],
            env=env,
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
            text=True,
        )

        # Wait until abstract Unix socket accepts connections.
        deadline = time.monotonic() + 5.0
        ready = False
        while time.monotonic() < deadline:
            if self.proc.poll() is not None:
                out, err = self.proc.communicate(timeout=2)
                self.fail(f"mark-waydroid-brokerd exited early: rc={self.proc.returncode} {out} {err}")
            try:
                with socket.socket(socket.AF_UNIX, socket.SOCK_STREAM) as probe:
                    probe.settimeout(0.5)
                    probe.connect("\0" + self.sock_addr[1:])
                ready = True
                break
            except OSError:
                time.sleep(0.05)
        self.assertTrue(ready, "mark-waydroid-brokerd did not start listening in time")

    def tearDown(self) -> None:
        if self.proc.poll() is None:
            self.proc.send_signal(signal.SIGTERM)
            try:
                self.proc.wait(timeout=3.0)
            except subprocess.TimeoutExpired:
                self.proc.kill()
                self.proc.wait(timeout=2.0)
        if self.proc.stdout:
            self.proc.stdout.close()
        if self.proc.stderr:
            self.proc.stderr.close()
        self._tmp.cleanup()

    def test_all_ten_allowlisted_ops_round_trip(self) -> None:
        # 1. pm_list_packages
        r1 = send_broker_json(self.sock_addr, {"op": "pm_list_packages"})
        self.assertTrue(r1["ok"], r1)
        self.assertEqual(r1["exit_code"], 0)
        self.assertIn("package:org.example.calc versionCode:42", r1["stdout"])

        # 2. pm_list_launcher_activities
        r2 = send_broker_json(self.sock_addr, {"op": "pm_list_launcher_activities"})
        self.assertTrue(r2["ok"], r2)
        self.assertIn("org.example.calc/.MainActivity", r2["stdout"])

        # 3. pm_package_signer (DER cert -> SHA-256 + version_code; ignores past signatures; short hashCode -> None)
        r3 = send_broker_json(self.sock_addr, {"op": "pm_package_signer", "package": "org.example.calc"})
        self.assertTrue(r3["ok"], r3)
        self.assertEqual(r3["package"], "org.example.calc")
        self.assertEqual(r3["signer_sha256"], self.active_sha256)
        self.assertEqual(r3["version_code"], 42)

        r3_short = send_broker_json(self.sock_addr, {"op": "pm_package_signer", "package": "org.example.short"})
        self.assertTrue(r3_short["ok"], r3_short)
        self.assertIsNone(r3_short["signer_sha256"])
        self.assertEqual(r3_short["version_code"], 9)

        # 4. probe_runtime
        r4 = send_broker_json(self.sock_addr, {"op": "probe_runtime"})
        self.assertTrue(r4["ok"], r4)
        self.assertTrue(r4["binder_logs_available"])
        self.assertTrue(r4["container_running"])
        self.assertEqual(r4["container_pid"], 4242)
        self.assertTrue(r4["android_booted"])
        self.assertTrue(r4["surfaceflinger_ready"])
        self.assertTrue(r4["package_manager_ready"])

        # 5. get_prop (allowlisted key)
        r5 = send_broker_json(self.sock_addr, {"op": "get_prop", "key": "ro.hardware.egl"})
        self.assertTrue(r5["ok"], r5)
        self.assertEqual(r5["key"], "ro.hardware.egl")
        self.assertEqual(r5["value"], "swiftshader")

        # 6. am_start (explicit activity + monkey fallback)
        r6a = send_broker_json(
            self.sock_addr,
            {"op": "am_start", "package": "org.example.calc", "activity": ".MainActivity"},
        )
        self.assertTrue(r6a["ok"], r6a)
        self.assertTrue(r6a["launched"])
        self.assertEqual(r6a["pid"], 9876)
        self.assertIn("org.example.calc/.MainActivity", r6a["stdout"])

        r6b = send_broker_json(self.sock_addr, {"op": "am_start", "package": "org.example.calc"})
        self.assertTrue(r6b["ok"], r6b)
        self.assertTrue(r6b["launched"])
        self.assertEqual(r6b["pid"], 9876)

        # 7. pidof (running + stopped)
        r7a = send_broker_json(self.sock_addr, {"op": "pidof", "package": "org.example.calc"})
        self.assertTrue(r7a["ok"], r7a)
        self.assertEqual(r7a["pids"], [9876, 9877])

        r7b = send_broker_json(self.sock_addr, {"op": "pidof", "package": "org.example.stopped"})
        self.assertTrue(r7b["ok"], r7b)
        self.assertEqual(r7b["pids"], [])

        # 8. force_stop
        r8 = send_broker_json(self.sock_addr, {"op": "force_stop", "package": "org.example.calc"})
        self.assertTrue(r8["ok"], r8)
        self.assertEqual(r8["package"], "org.example.calc")

        # 9. cgroup_stats
        r9 = send_broker_json(self.sock_addr, {"op": "cgroup_stats"})
        self.assertTrue(r9["ok"], r9)
        self.assertEqual(r9["memory_current_bytes"], 536870912)
        self.assertEqual(r9["memory_peak_bytes"], 734003200)
        self.assertEqual(r9["memory_high_bytes"], 2147483648)
        self.assertEqual(r9["memory_max_bytes"], 2684354560)
        self.assertEqual(r9["pids_current"], 142)
        self.assertEqual(r9["pids_max"], 2048)
        self.assertIn("some avg10=0.00", r9["memory_pressure"])

        # 10. binder_stats
        r10 = send_broker_json(self.sock_addr, {"op": "binder_stats"})
        self.assertTrue(r10["ok"], r10)
        self.assertEqual(r10["mount_count"], 1)
        self.assertTrue(r10["binder_logs_available"])
        self.assertIn("anbox-binder", r10["nodes"])
        self.assertIn("anbox-vndbinder", r10["nodes"])
        self.assertIn("anbox-hwbinder", r10["nodes"])

    def test_negative_security_rejections_over_live_socket(self) -> None:
        # 1. Unsupported / generic shell ops rejected fail-closed
        for bad_op in ("shell", "exec", "eval", "set_prop", "sh", ""):
            resp = send_broker_json(self.sock_addr, {"op": bad_op})
            self.assertFalse(resp["ok"], bad_op)
            self.assertEqual(resp["code"], "ERR_UNSUPPORTED_OP")

        # 2. Disallowed get_prop keys rejected
        for bad_prop in ("ro.debuggable", "selinux.enforce", "../../etc/passwd", "sys.boot_completed; id"):
            resp = send_broker_json(self.sock_addr, {"op": "get_prop", "key": bad_prop})
            self.assertFalse(resp["ok"], bad_prop)
            self.assertIn(resp["code"], ("ERR_FORBIDDEN", "ERR_INVALID_ARG"))

        # 3. Package name injection rejected across all package-taking ops
        for op in ("pm_package_signer", "am_start", "pidof", "force_stop"):
            for bad_pkg in ("com.foo; id", "../bar", "-rf", "com.a\ncom.b", "singleword", "a." + "b" * 260):
                resp = send_broker_json(self.sock_addr, {"op": op, "package": bad_pkg})
                self.assertFalse(resp["ok"], f"{op}:{bad_pkg}")
                self.assertEqual(resp["code"], "ERR_INVALID_ARG")

        # 4. Activity injection rejected on am_start
        for bad_act in ("com.a/.Main; sh", ".Main/../../evil", ".Main id", "..Bad", ".Bad\nAct"):
            resp = send_broker_json(
                self.sock_addr,
                {"op": "am_start", "package": "org.example.calc", "activity": bad_act},
            )
            self.assertFalse(resp["ok"], bad_act)
            self.assertEqual(resp["code"], "ERR_INVALID_ARG")

        # 5. Oversized payload (>4096 bytes) rejected
        oversized = b'{"op":"get_prop","key":"' + (b"A" * 4200) + b'"}\n'
        r_big = send_broker_raw(self.sock_addr, oversized)
        self.assertFalse(r_big["ok"])
        self.assertEqual(r_big["code"], "ERR_PAYLOAD_TOO_LARGE")

        # 6. Malformed JSON and non-object JSON rejected
        for bad_raw in (b"{not-valid-json\n", b"[1, 2, 3]\n", b"\n"):
            r_bad = send_broker_raw(self.sock_addr, bad_raw)
            self.assertFalse(r_bad["ok"])
            self.assertEqual(r_bad["code"], "ERR_INVALID_JSON")

        # 7. Real kernel SO_PEERCRED rejects daemon UID (1) and nobody UID (65534)
        if os.geteuid() == 0:
            for unauth_uid in (1, 65534):
                child = subprocess.run(
                    [
                        sys.executable,
                        "-B",
                        "-c",
                        (
                            "import json, os, socket; "
                            f"os.setgid({unauth_uid}); os.setuid({unauth_uid}); "
                            "s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM); "
                            f"s.connect('\\0' + {self.sock_addr[1:]!r}); "
                            "s.sendall(b'{\"op\":\"probe_runtime\"}\\n'); "
                            "print(s.recv(4096).decode('utf-8').strip()); "
                            "s.close()"
                        ),
                    ],
                    capture_output=True,
                    text=True,
                    check=False,
                )
                self.assertEqual(child.returncode, 0, child.stderr)
                parsed = json.loads(child.stdout)
                self.assertFalse(parsed["ok"])
                self.assertEqual(parsed["code"], "ERR_FORBIDDEN")

    def test_uid_policy_symlink_refusal_and_no_shell_in_broker_source(self) -> None:
        self.assertTrue(BROKER_MOD.is_uid_authorized(0))
        self.assertFalse(BROKER_MOD.is_uid_authorized(1))
        self.assertFalse(BROKER_MOD.is_uid_authorized(999))
        self.assertFalse(BROKER_MOD.is_uid_authorized(65534))
        self.assertTrue(BROKER_MOD.is_uid_authorized(12345, frozenset({12345})))

        # Symlink at socket path must be refused without touching target
        target = self.work / "real-target.txt"
        target.write_text("precious", encoding="utf-8")
        link_sock = self.work / "broker.sock"
        os.symlink(target, link_sock)
        with self.assertRaisesRegex(RuntimeError, "Refusing symlink"):
            BROKER_MOD.prepare_socket_path(link_sock)
        self.assertTrue(target.exists())
        self.assertEqual(target.read_text(encoding="utf-8"), "precious")

        # Broker source must never enable shell=True or sh -c
        src = BROKER_BIN.read_text(encoding="utf-8")
        self.assertNotIn("shell=True", src)
        self.assertNotIn("sh -c", src)

        # Direct lxc-attach fast path for native probes when using production /usr/bin/waydroid
        fake_attach = self.fake_bin / "lxc-attach"
        write_executable(fake_attach, "#!/bin/sh\nexit 0\n")
        prod_cfg = BROKER_MOD.BrokerConfig(
            socket_spec=self.sock_addr,
            waydroid_bin="/usr/bin/waydroid",
            lxc_info_bin=str(self.fake_lxc_info),
            lxc_attach_bin=str(fake_attach),
            lxc_path=pathlib.Path("/var/lib/waydroid/lxc"),
            cgroup_dir=self.cgroup_dir,
            dev_dir=self.dev_dir,
            mountinfo_path=self.mountinfo_path,
            allow_uids=frozenset(),
        )
        native_argv = BROKER_MOD._container_native_argv(prod_cfg, ["/system/bin/getprop", "sys.boot_completed"])
        self.assertEqual(native_argv[0], str(fake_attach))
        self.assertEqual(native_argv[1:6], ["-P", "/var/lib/waydroid/lxc", "-n", "waydroid", "--clear-env"])
        self.assertEqual(native_argv[-3:], ["--", "/system/bin/getprop", "sys.boot_completed"])

        mock_cfg = BROKER_MOD.BrokerConfig(
            socket_spec=self.sock_addr,
            waydroid_bin=str(self.fake_waydroid),
            lxc_info_bin=str(self.fake_lxc_info),
            lxc_attach_bin=str(fake_attach),
            lxc_path=pathlib.Path("/var/lib/waydroid/lxc"),
            cgroup_dir=self.cgroup_dir,
            dev_dir=self.dev_dir,
            mountinfo_path=self.mountinfo_path,
            allow_uids=frozenset(),
        )
        self.assertEqual(
            BROKER_MOD._container_native_argv(mock_cfg, ["/system/bin/getprop", "sys.boot_completed"]),
            [str(self.fake_waydroid), "shell", "--", "/system/bin/getprop", "sys.boot_completed"],
        )

        # Idle FROZEN container must be automatically unfrozen by _ensure_container_running()
        state_file = self.work / "lxc-state.txt"
        state_file.write_text("FROZEN", encoding="utf-8")
        unfreeze_log = self.work / "unfreeze.log"
        frozen_info = self.fake_bin / "lxc-info-frozen"
        write_executable(
            frozen_info,
            f"""#!{sys.executable}
import pathlib, sys
assert "-P" in sys.argv[1:] and "/var/lib/waydroid/lxc" in sys.argv[1:]
st = pathlib.Path({str(state_file)!r}).read_text(encoding="utf-8").strip()
print(f"State:          {{st}}")
print("PID:            4242")
""",
        )
        fake_unfreeze = self.fake_bin / "lxc-unfreeze"
        write_executable(
            fake_unfreeze,
            f"""#!{sys.executable}
import pathlib, sys
assert "-P" in sys.argv[1:] and "/var/lib/waydroid/lxc" in sys.argv[1:]
pathlib.Path({str(unfreeze_log)!r}).write_text(" ".join(sys.argv[1:]), encoding="utf-8")
pathlib.Path({str(state_file)!r}).write_text("RUNNING", encoding="utf-8")
""",
        )
        frozen_cfg = BROKER_MOD.BrokerConfig(
            socket_spec=self.sock_addr,
            waydroid_bin=str(self.fake_waydroid),
            lxc_info_bin=str(frozen_info),
            lxc_attach_bin=str(fake_attach),
            lxc_unfreeze_bin=str(fake_unfreeze),
            lxc_path=pathlib.Path("/var/lib/waydroid/lxc"),
            cgroup_dir=self.cgroup_dir,
            dev_dir=self.dev_dir,
            mountinfo_path=self.mountinfo_path,
            allow_uids=frozenset(),
        )
        probe_resp = BROKER_MOD.dispatch_request({"op": "probe_runtime"}, frozen_cfg)
        self.assertTrue(probe_resp["ok"], probe_resp)
        self.assertTrue(probe_resp["container_running"])
        self.assertEqual(probe_resp["container_pid"], 4242)
        self.assertTrue(probe_resp["android_booted"])
        self.assertTrue(probe_resp["surfaceflinger_ready"])
        self.assertTrue(probe_resp["package_manager_ready"])
        self.assertIn("-P /var/lib/waydroid/lxc -n waydroid", unfreeze_log.read_text(encoding="utf-8"))


class WaylandPyclipBridgeTests(unittest.TestCase):
    def test_pyclip_wayland_round_trip_empty_bytes_unicode_and_missing_tool(self) -> None:
        with tempfile.TemporaryDirectory(dir=REPO_TMP, prefix="pyclip-test-") as tmp:
            tmp_path = pathlib.Path(tmp)
            fake_bin = tmp_path / "bin"
            fake_bin.mkdir()
            store = tmp_path / "clipboard.bin"

            write_executable(
                fake_bin / "wl-copy",
                f"""#!{sys.executable}
import pathlib, sys
store = pathlib.Path({str(store)!r})
if "--clear" in sys.argv[1:]:
    store.unlink(missing_ok=True)
    sys.exit(0)
data = sys.stdin.buffer.read()
store.write_bytes(data)
""",
            )
            write_executable(
                fake_bin / "wl-paste",
                f"""#!{sys.executable}
import pathlib, sys
store = pathlib.Path({str(store)!r})
if not store.exists():
    print("Nothing is copied", file=sys.stderr)
    sys.exit(1)
sys.stdout.buffer.write(store.read_bytes())
""",
            )

            old_path = os.environ.get("PATH", "")
            try:
                os.environ["PATH"] = f"{fake_bin}:/usr/bin:/bin"

                # Empty clipboard returns "" (default / text=True) and b"" (text=False)
                self.assertEqual(PYCLIP_MOD.paste(), "")
                self.assertEqual(PYCLIP_MOD.paste(text=True), "")
                self.assertEqual(PYCLIP_MOD.paste(text=False), b"")

                # Round-trip UTF-8 + Vietnamese text (Waydroid calls pyclip.paste() with no args)
                sample = "Xin chào Mark Linux — MAI clipboard bridge ✓"
                PYCLIP_MOD.copy(sample)
                self.assertEqual(PYCLIP_MOD.paste(), sample)
                self.assertEqual(PYCLIP_MOD.paste(text=True), sample)
                self.assertEqual(PYCLIP_MOD.paste(text=False), sample.encode("utf-8"))

                # Clear resets clipboard to empty
                PYCLIP_MOD.clear()
                self.assertEqual(PYCLIP_MOD.paste(), "")

                # Oversized >1 MiB rejected
                with self.assertRaises(ValueError):
                    PYCLIP_MOD.copy(b"x" * (1024 * 1024 + 1))

                # Missing wl-copy / wl-paste raises ClipboardSetupException
                empty_bin = tmp_path / "empty-bin"
                empty_bin.mkdir()
                os.environ["PATH"] = str(empty_bin)
                with self.assertRaises(PYCLIP_MOD.ClipboardSetupException):
                    PYCLIP_MOD.copy("hello")
                with self.assertRaises(PYCLIP_MOD.ClipboardSetupException):
                    PYCLIP_MOD.paste()
            finally:
                os.environ["PATH"] = old_path

        # Static packaging guards: never touch airootfs/usr/lib/python3.14
        self.assertFalse((AIROOTFS / "usr/lib/python3.14").exists())
        self.assertEqual(
            (AIROOTFS / "usr/local/lib/marklinux-python/marklinux-python.pth").read_text(encoding="utf-8").strip(),
            "/usr/local/lib/marklinux-python",
        )
        self.assertIn(
            "/usr/lib/python3.14/site-packages/marklinux-python.pth",
            (AIROOTFS / "usr/lib/tmpfiles.d/marklinux-pyclip.conf").read_text(encoding="utf-8"),
        )
        self.assertIn(
            "PYTHONPATH=/usr/local/lib/marklinux-python",
            (AIROOTFS / "etc/environment.d/20-marklinux-python.conf").read_text(encoding="utf-8"),
        )
        self.assertIn(
            "/usr/local/lib/marklinux-python",
            (AIROOTFS / "etc/profile.d/marklinux-python.sh").read_text(encoding="utf-8"),
        )


class WaydroidImageVerifierTests(unittest.TestCase):
    def _run_verifier(self, images_dir: pathlib.Path, manifest: pathlib.Path | None = None) -> tuple[int, dict]:
        cmd = ["bash", str(VERIFY_IMAGES_BIN), "--images-dir", str(images_dir)]
        if manifest is not None:
            cmd.extend(["--manifest", str(manifest)])
        env = os.environ.copy()
        env["PYTHONDONTWRITEBYTECODE"] = "1"
        proc = subprocess.run(cmd, env=env, capture_output=True, text=True, check=False)
        return proc.returncode, json.loads(proc.stdout)

    def test_valid_tampered_symlink_missing_and_empty_images(self) -> None:
        with tempfile.TemporaryDirectory(dir=REPO_TMP, prefix="img-verify-") as tmp:
            img_dir = pathlib.Path(tmp) / "images"
            img_dir.mkdir()
            sys_bytes = b"SYNTHETIC-LINEAGEOS-SYSTEM-IMAGE" * 32
            ven_bytes = b"SYNTHETIC-LINEAGEOS-VENDOR-IMAGE" * 16
            sys_img = img_dir / "system.img"
            ven_img = img_dir / "vendor.img"
            sys_img.write_bytes(sys_bytes)
            ven_img.write_bytes(ven_bytes)
            sys_sha = hashlib.sha256(sys_bytes).hexdigest()
            ven_sha = hashlib.sha256(ven_bytes).hexdigest()
            manifest = img_dir / "SHA256SUMS"
            manifest.write_text(f"{sys_sha}  system.img\n{ven_sha}  vendor.img\n", encoding="utf-8")

            # 1. Valid PASS
            rc, report = self._run_verifier(img_dir)
            self.assertEqual(rc, 0, report)
            self.assertTrue(report["ok"])
            self.assertTrue(report["images"]["system.img"]["verified"])
            self.assertTrue(report["images"]["vendor.img"]["verified"])

            # 2. Tampered vendor.img FAIL
            ven_img.write_bytes(ven_bytes + b"TAMPERED")
            rc, report = self._run_verifier(img_dir)
            self.assertNotEqual(rc, 0)
            self.assertFalse(report["ok"])
            self.assertTrue(any("SHA-256 mismatch" in e for e in report["errors"]))
            ven_img.write_bytes(ven_bytes)

            # 3. Symlinked system.img FAIL
            alt_sys = pathlib.Path(tmp) / "real-system.img"
            alt_sys.write_bytes(sys_bytes)
            sys_img.unlink()
            os.symlink(alt_sys, sys_img)
            rc, report = self._run_verifier(img_dir)
            self.assertNotEqual(rc, 0)
            self.assertFalse(report["ok"])
            self.assertTrue(any("symlink" in e.lower() for e in report["errors"]))
            sys_img.unlink()
            sys_img.write_bytes(sys_bytes)

            # 4. Empty 0-byte system.img FAIL
            sys_img.write_bytes(b"")
            rc, report = self._run_verifier(img_dir)
            self.assertNotEqual(rc, 0)
            self.assertFalse(report["ok"])
            self.assertTrue(any("empty" in e.lower() for e in report["errors"]))
            sys_img.write_bytes(sys_bytes)

            # 5. Missing vendor.img FAIL
            ven_img.unlink()
            rc, report = self._run_verifier(img_dir)
            self.assertNotEqual(rc, 0)
            self.assertFalse(report["ok"])
            self.assertTrue(any("missing" in e.lower() for e in report["errors"]))


class WaydroidConfigureAndSystemIntegrationTests(unittest.TestCase):
    def test_configure_probe_json_and_gpu_apply_modes(self) -> None:
        env = os.environ.copy()
        env["PYTHONDONTWRITEBYTECODE"] = "1"

        # 1. Host read-only --probe-json returns valid structured JSON
        proc = subprocess.run(
            ["bash", str(CONFIGURE_BIN), "--probe-json"],
            env=env,
            capture_output=True,
            text=True,
            check=False,
        )
        self.assertEqual(proc.returncode, 0, proc.stderr)
        host_probe = json.loads(proc.stdout)
        self.assertEqual(host_probe["schema_version"], 1)
        self.assertIn(host_probe["gpu_mode"], ("hardware_gbm_mesa", "software_swiftshader"))
        self.assertIn("binderfs", host_probe)
        self.assertIn("tpm2", host_probe)

        with tempfile.TemporaryDirectory(dir=REPO_TMP, prefix="wd-cfg-") as tmp:
            work = pathlib.Path(tmp)
            dri = work / "dri"
            sys_drm = work / "sys-drm"
            wd = work / "waydroid"
            (wd / "lxc/waydroid").mkdir(parents=True)
            dri.mkdir()
            sys_drm.mkdir()

            cfg_file = wd / "waydroid.cfg"
            cfg_file.write_text("[waydroid]\narch = x86_64\n", encoding="utf-8")
            base_prop = wd / "waydroid_base.prop"
            base_prop.write_text(
                "ro.hardware.gralloc=gbm\nro.hardware.egl=mesa\ngralloc.gbm.device=/dev/dri/renderD128\nro.hardware.vulkan=intel\n",
                encoding="utf-8",
            )
            lxc_cfg = wd / "lxc/waydroid/config"
            lxc_cfg.write_text(
                "lxc.uts.name = waydroid\nlxc.hook.post-stop = /dev/null\n",
                encoding="utf-8",
            )
            lxc_base = wd / "lxc/waydroid/config_base"
            lxc_base.write_text(
                "lxc.uts.name = waydroid\nlxc.hook.post-stop = /dev/null\n",
                encoding="utf-8",
            )

            # 2. No render nodes -> honest swiftshader + fixes broken lxc.hook.post-stop
            p_sw = subprocess.run(
                [
                    "bash",
                    str(CONFIGURE_BIN),
                    "--apply",
                    "--waydroid-dir",
                    str(wd),
                    "--dri-dir",
                    str(dri),
                    "--sys-drm-dir",
                    str(sys_drm),
                ],
                env=env,
                capture_output=True,
                text=True,
                check=False,
            )
            self.assertEqual(p_sw.returncode, 0, p_sw.stderr)
            sw_report = json.loads(p_sw.stdout)
            self.assertEqual(sw_report["gpu_mode"], "software_swiftshader")
            self.assertFalse(sw_report["hardware_accelerated"])
            self.assertTrue(sw_report["applied"]["waydroid_cfg_updated"])
            self.assertTrue(sw_report["applied"]["waydroid_base_prop_updated"])
            self.assertTrue(sw_report["applied"]["lxc_post_stop_fixed"])
            self.assertIn("lxc.hook.post-stop = /bin/true", lxc_cfg.read_text(encoding="utf-8"))
            self.assertNotIn("/dev/null", lxc_cfg.read_text(encoding="utf-8"))
            self.assertIn("lxc.hook.post-stop = /bin/true", lxc_base.read_text(encoding="utf-8"))
            self.assertNotIn("/dev/null", lxc_base.read_text(encoding="utf-8"))
            sw_prop_text = base_prop.read_text(encoding="utf-8")
            self.assertIn("ro.hardware.gralloc=default", sw_prop_text)
            self.assertIn("ro.hardware.egl=swiftshader", sw_prop_text)
            self.assertNotIn("gralloc.gbm.device=", sw_prop_text)
            self.assertNotIn("ro.hardware.vulkan=", sw_prop_text)

            parsed = configparser.ConfigParser(interpolation=None)
            parsed.read(cfg_file, encoding="utf-8")
            self.assertEqual(parsed["properties"]["ro.hardware.gralloc"], "default")
            self.assertEqual(parsed["properties"]["ro.hardware.egl"], "swiftshader")

            # 3. Synthetic amdgpu renderD128 -> hardware_gbm_mesa + radeon vulkan
            (dri / "renderD128").write_bytes(b"")
            (sys_drm / "renderD128/device").mkdir(parents=True)
            (sys_drm / "renderD128/device/uevent").write_text("DRIVER=amdgpu\n", encoding="utf-8")
            p_hw = subprocess.run(
                [
                    "bash",
                    str(CONFIGURE_BIN),
                    "--apply",
                    "--waydroid-dir",
                    str(wd),
                    "--dri-dir",
                    str(dri),
                    "--sys-drm-dir",
                    str(sys_drm),
                ],
                env=env,
                capture_output=True,
                text=True,
                check=False,
            )
            self.assertEqual(p_hw.returncode, 0, p_hw.stderr)
            hw_report = json.loads(p_hw.stdout)
            self.assertEqual(hw_report["gpu_mode"], "hardware_gbm_mesa")
            self.assertTrue(hw_report["hardware_accelerated"])
            self.assertEqual(hw_report["properties"]["ro.hardware.gralloc"], "gbm")
            self.assertEqual(hw_report["properties"]["ro.hardware.egl"], "mesa")
            self.assertEqual(hw_report["properties"]["ro.hardware.vulkan"], "radeon")

            # 4. NVIDIA-only render node must fall back honestly to swiftshader
            (sys_drm / "renderD128/device/uevent").write_text("DRIVER=nvidia\n", encoding="utf-8")
            p_nv = subprocess.run(
                [
                    "bash",
                    str(CONFIGURE_BIN),
                    "--probe-json",
                    "--dri-dir",
                    str(dri),
                    "--sys-drm-dir",
                    str(sys_drm),
                ],
                env=env,
                capture_output=True,
                text=True,
                check=False,
            )
            self.assertEqual(p_nv.returncode, 0, p_nv.stderr)
            nv_report = json.loads(p_nv.stdout)
            self.assertEqual(nv_report["gpu_mode"], "software_swiftshader")
            self.assertFalse(nv_report["hardware_accelerated"])

    def test_sleep_hook_freezes_running_and_unfreezes_frozen_container(self) -> None:
        with tempfile.TemporaryDirectory(dir=REPO_TMP, prefix="sleep-hook-") as tmp:
            work = pathlib.Path(tmp)
            fake_bin = work / "bin"
            fake_bin.mkdir()
            state_file = work / "state"
            log_file = work / "actions.log"

            write_executable(
                fake_bin / "lxc-info",
                f"""#!/usr/bin/env bash
if [[ "$*" != *"-P /var/lib/waydroid/lxc"* ]]; then
  echo "waydroid doesn't exist" >&2
  exit 1
fi
printf 'State:          %s\\n' "$(cat {str(state_file)!r})"
""",
            )
            write_executable(
                fake_bin / "waydroid",
                f"""#!/usr/bin/env bash
printf '%s\\n' "$*" >> {str(log_file)!r}
""",
            )

            env = {"PATH": f"{fake_bin}:/usr/bin:/bin"}
            state_file.write_text("RUNNING", encoding="utf-8")
            r_pre = subprocess.run(["bash", str(SLEEP_HOOK_BIN), "pre", "suspend"], env=env, check=False)
            self.assertEqual(r_pre.returncode, 0)

            state_file.write_text("FROZEN", encoding="utf-8")
            r_post = subprocess.run(["bash", str(SLEEP_HOOK_BIN), "post", "suspend"], env=env, check=False)
            self.assertEqual(r_post.returncode, 0)

            state_file.write_text("STOPPED", encoding="utf-8")
            r_stop = subprocess.run(["bash", str(SLEEP_HOOK_BIN), "pre", "suspend"], env=env, check=False)
            self.assertEqual(r_stop.returncode, 0)

            self.assertEqual(
                log_file.read_text(encoding="utf-8").splitlines(),
                ["container freeze", "container unfreeze"],
            )

    def test_review_install_allows_hyphenated_permissions_and_rejects_invalid(self) -> None:
        info, perms = REVIEW_MOD.validate_inspection(
            {
                "package_name": "org.example.app",
                "sha256": "a" * 64,
                "requested_permissions": [
                    "android.permission.INTERNET",
                    "com.vendor-app.permission.CUSTOM-ACTION",
                ],
            }
        )
        self.assertEqual(info["package_name"], "org.example.app")
        self.assertIn("com.vendor-app.permission.CUSTOM-ACTION", perms)

        for bad_perm in ("bad perm", "-leading.dash", "no_dot_perm", "bad\nperm"):
            with self.assertRaisesRegex(RuntimeError, "permission metadata is malformed"):
                REVIEW_MOD.validate_inspection(
                    {
                        "package_name": "org.example.app",
                        "sha256": "a" * 64,
                        "requested_permissions": [bad_perm],
                    }
                )

    def test_desktop_config_systemd_units_bash_syntax_and_profiledef_coverage(self) -> None:
        # 1. Hyprland no longer hardcodes WAYDROID_DISPLAY
        hypr_text = (AIROOTFS / "etc/skel/.config/hypr/hyprland.lua").read_text(encoding="utf-8")
        self.assertNotIn("WAYDROID_DISPLAY", hypr_text)

        # 2. mai-package-service.service uses Type=notify
        mai_unit = (AIROOTFS / "usr/lib/systemd/user/mai-package-service.service").read_text(encoding="utf-8")
        self.assertIn("Type=notify", mai_unit)
        self.assertIn("ExecStart=/usr/local/bin/mai-package-service serve", mai_unit)

        # 3. mark-waydroid-broker.service + enablement symlink + container drop-in
        broker_unit = (AIROOTFS / "etc/systemd/system/mark-waydroid-broker.service").read_text(encoding="utf-8")
        for required in (
            "After=mark-binderfs.service",
            "RuntimeDirectory=mark-waydroid-broker",
            "RuntimeDirectoryMode=0755",
            "ExecStart=/usr/local/libexec/mark-waydroid-brokerd",
            "RestrictAddressFamilies=AF_UNIX",
            "ProtectHome=yes",
            "PrivateTmp=yes",
        ):
            self.assertIn(required, broker_unit)

        broker_link = AIROOTFS / "etc/systemd/system/multi-user.target.wants/mark-waydroid-broker.service"
        self.assertTrue(broker_link.is_symlink())
        self.assertEqual(os.readlink(broker_link), "/etc/systemd/system/mark-waydroid-broker.service")

        dropin = (AIROOTFS / "etc/systemd/system/waydroid-container.service.d/10-marklinux.conf").read_text(
            encoding="utf-8"
        )
        for required in (
            "After=mark-binderfs.service",
            "Delegate=yes",
            "Restart=on-failure",
            "OOMPolicy=stop",
            "MemoryHigh=55%",
            "MemoryMax=70%",
            "TasksMax=2048",
        ):
            self.assertIn(required, dropin)

        # 4. mark-apk parity + 120s readiness wait + option-like package rejection
        self.assertEqual(MARK_APK_OVERLAY.read_bytes(), MARK_APK_REPO.read_bytes())
        self.assertIn("{1..480}", MARK_APK_OVERLAY.read_text(encoding="utf-8"))

        # 5. bash -n syntax check on every shell script in scope
        for script in (
            BINDERFS_BIN,
            CONFIGURE_BIN,
            VERIFY_IMAGES_BIN,
            SLEEP_HOOK_BIN,
            MARK_APK_OVERLAY,
            MARK_APK_REPO,
            ROOT / "scripts/build/verify-desktop-iso-deep.sh",
            PROFILE_DESKTOP / "profiledef.sh",
        ):
            proc = subprocess.run(["bash", "-n", str(script)], capture_output=True, text=True, check=False)
            self.assertEqual(proc.returncode, 0, f"bash -n failed for {script}: {proc.stderr}")

        # 6. profiledef.sh explicit file_permissions coverage for every new airootfs file
        profiledef = (PROFILE_DESKTOP / "profiledef.sh").read_text(encoding="utf-8")
        expected_perms = {
            "/usr/local/libexec/mark-waydroid-brokerd": "0:0:755",
            "/etc/systemd/system/mark-waydroid-broker.service": "0:0:644",
            "/etc/systemd/system/waydroid-container.service.d/10-marklinux.conf": "0:0:644",
            "/usr/local/bin/mark-waydroid-configure": "0:0:755",
            "/usr/local/bin/mark-waydroid-verify-images": "0:0:755",
            "/usr/lib/systemd/system-sleep/50-mark-waydroid": "0:0:755",
            "/usr/local/lib/marklinux-python/pyclip/__init__.py": "0:0:644",
            "/usr/local/lib/marklinux-python/marklinux-python.pth": "0:0:644",
            "/usr/lib/tmpfiles.d/marklinux-pyclip.conf": "0:0:644",
            "/etc/environment.d/20-marklinux-python.conf": "0:0:644",
            "/etc/profile.d/marklinux-python.sh": "0:0:644",
        }
        for path_str, perm in expected_perms.items():
            self.assertTrue((AIROOTFS / path_str.lstrip("/")).is_file(), f"missing overlay file {path_str}")
            self.assertIn(f'["{path_str}"]="{perm}"', profiledef, f"missing profiledef perm for {path_str}")

        # 7. BinderFS pre-allocator ioctl + permission hardening checks
        binder_src = BINDERFS_BIN.read_text(encoding="utf-8")
        self.assertIn("BINDER_CTL_ADD", binder_src)
        self.assertIn("chmod 0600 /dev/binderfs/binder-control", binder_src)
        self.assertIn('chmod 0666 "/dev/binderfs/$node"', binder_src)
        self.assertNotIn("/dev/binder-control", binder_src)

        # 8. Rust broker.rs BROKER_GET_PROP_ALLOWLIST <-> Python mark-waydroid-brokerd ALLOWED_PROPS parity
        broker_rs = (ROOT / "android/mai-waydroid-adapter/src/broker.rs").read_text(encoding="utf-8")
        m_rs = re.search(r"BROKER_GET_PROP_ALLOWLIST:\s*&\[&str\]\s*=\s*&\[(.*?)\];", broker_rs, re.S)
        self.assertIsNotNone(m_rs, "BROKER_GET_PROP_ALLOWLIST not found in broker.rs")
        rs_props = set(re.findall(r'"([^"]+)"', m_rs.group(1)))

        brokerd_src = BROKER_BIN.read_text(encoding="utf-8")
        m_py = re.search(r"ALLOWED_PROPS\s*=\s*frozenset\(\s*\{(.*?)\}\s*\)", brokerd_src, re.S)
        self.assertIsNotNone(m_py, "ALLOWED_PROPS not found in mark-waydroid-brokerd")
        py_props = set(re.findall(r'"([^"]+)"', m_py.group(1)))

        self.assertEqual(
            rs_props,
            py_props,
            f"Rust/Python broker get_prop allowlist drift: rs_only={rs_props - py_props}, py_only={py_props - rs_props}",
        )


if __name__ == "__main__":
    unittest.main()
