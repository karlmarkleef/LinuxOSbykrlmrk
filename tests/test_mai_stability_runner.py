"""Unit tests for scripts/testing/mai_stability_runner.py and MAI CLI validators (no hardware required)."""

from __future__ import annotations

import dataclasses
import importlib.machinery
import importlib.util
import json
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path
from typing import Dict, List, Optional, Sequence, Tuple

ROOT = Path(__file__).resolve().parents[1]
RUNNER_PATH = ROOT / "scripts" / "testing" / "mai_stability_runner.py"
AIROOTFS_RUNNER_PATH = (
    ROOT / "os" / "arch-base" / "profiles" / "desktop" / "airootfs"
    / "usr" / "share" / "marklinux" / "testing" / "mai_stability_runner.py"
)
HARDWARE_CHECK_PATH = (
    ROOT / "os" / "arch-base" / "profiles" / "desktop" / "airootfs"
    / "usr" / "local" / "bin" / "mai-hardware-check"
)

sys.dont_write_bytecode = True
SPEC = importlib.util.spec_from_file_location("mai_stability_runner", RUNNER_PATH)
assert SPEC and SPEC.loader
runner_mod = importlib.util.module_from_spec(SPEC)
sys.modules[SPEC.name] = runner_mod
SPEC.loader.exec_module(runner_mod)

HW_LOADER = importlib.machinery.SourceFileLoader("mai_hardware_check", str(HARDWARE_CHECK_PATH))
HW_SPEC = importlib.util.spec_from_loader("mai_hardware_check", HW_LOADER)
assert HW_SPEC and HW_SPEC.loader
hw_mod = importlib.util.module_from_spec(HW_SPEC)
sys.modules[HW_SPEC.name] = hw_mod
HW_SPEC.loader.exec_module(hw_mod)


class FakeAdb:
    """Deterministic mock command runner simulating adb + waydroid-shell."""

    def __init__(
        self,
        *,
        abilist: str = "x86_64,x86,arm64-v8a,armeabi-v7a,armeabi",
        nb_prop: str = "libndk_translation.so",
        bridge_exec: str = "1",
        bridge_exec64: str = "1",
        vendor_exec: str = "1",
        vendor_exec64: str = "1",
        isa_arm: str = "x86",
        isa_arm64: str = "x86_64",
        ndk_mode: str = "",
        libndk_arm32: Optional[bool] = None,
        libndk_arm64: Optional[bool] = None,
        libhoudini_arm32: bool = False,
        libhoudini_arm64: bool = False,
        libberberis_arm64: bool = False,
        binfmt_entries: Optional[Dict[str, bool]] = None,
        tombstones: Optional[Dict[str, str]] = None,
        dmesg_out: str = "",
        dmesg_rc: int = 0,
        logcat: str = "I ActivityManager: Displayed com.test.app/.MainActivity\n",
        logcat_by_ts: Optional[Dict[str, str]] = None,
        timestamps: Optional[List[str]] = None,
        pss_samples: List[int] | None = None,
        cpu_line: str = "1234 u0_a100 20 0 1G 120M 80M S 4.5 1.2 0:02.00 com.test.app",
        cpuinfo_out: str = "",
        window_out: str = "mCurrentFocus=Window{123 u0 com.test.app/com.test.app.MainActivity}",
        route_out: str = "default via 192.168.240.1 dev eth0 proto dhcp",
        route_get_out: str = "",
        dns1: str = "192.168.240.1",
        ping_rc: int = 0,
        ping_out: str = "1 packets transmitted, 1 received, 0% packet loss",
        package_abi: Optional[str] = None,
        pid_out: str = "1234",
        adb_connected: bool = True,
        waydroid_status: str = "Session:\tRUNNING\nContainer:\tRUNNING\n",
        boot_sequence: Optional[List[str]] = None,
        timeout_on: Tuple[str, ...] = (),
    ) -> None:
        self.abilist = abilist
        self.nb_prop = nb_prop
        self.bridge_exec = bridge_exec
        self.bridge_exec64 = bridge_exec64
        self.vendor_exec = vendor_exec
        self.vendor_exec64 = vendor_exec64
        self.isa_arm = isa_arm
        self.isa_arm64 = isa_arm64
        self.ndk_mode = ndk_mode
        self.libndk_arm32 = bool(nb_prop) if libndk_arm32 is None else libndk_arm32
        self.libndk_arm64 = bool(nb_prop) if libndk_arm64 is None else libndk_arm64
        self.libhoudini_arm32 = libhoudini_arm32
        self.libhoudini_arm64 = libhoudini_arm64
        self.libberberis_arm64 = libberberis_arm64
        self.binfmt_entries = dict(binfmt_entries or {})
        self.tombstones = dict(tombstones or {})
        self.dmesg_out = dmesg_out
        self.dmesg_rc = dmesg_rc
        self.logcat = logcat
        self.logcat_by_ts = dict(logcat_by_ts or {})
        self.timestamps = list(timestamps) if timestamps is not None else ["12-24 10:00:00.000", "12-24 10:05:00.000"]
        self.pss_samples = list(pss_samples or [60000, 61000])
        self.cpu_line = cpu_line
        self.cpuinfo_out = cpuinfo_out
        self.window_out = window_out
        self.route_out = route_out
        self.route_get_out = route_get_out
        self.dns1 = dns1
        self.ping_rc = ping_rc
        self.ping_out = ping_out
        self.package_abi = package_abi
        self.pid_out = pid_out
        self.adb_connected = adb_connected
        self.waydroid_status = waydroid_status
        self.boot_sequence = list(boot_sequence) if boot_sequence is not None else []
        self.timeout_on = timeout_on
        self.calls: List[List[str]] = []

    def __call__(self, argv: Sequence[str], timeout: float) -> Tuple[int, str, str, bool]:
        cmd = list(argv)
        self.calls.append(cmd)
        joined = " ".join(cmd)
        for token in self.timeout_on:
            if token in joined:
                return (124, "", "timed out", True)

        if "get-state" in cmd:
            return (0, "device\n", "", False) if self.adb_connected else (1, "", "error: no devices/emulators found", False)
        if len(cmd) >= 2 and cmd[1] == "status" and "waydroid" in cmd[0]:
            return (0, self.waydroid_status, "", False)
        if "getprop" in cmd:
            prop = cmd[-1]
            if prop == "sys.boot_completed" and self.boot_sequence:
                val = self.boot_sequence.pop(0)
                return (0, val + "\n", "", False)
            mapping: Dict[str, str] = {
                "sys.boot_completed": "1",
                "ro.product.cpu.abilist": self.abilist,
                "ro.dalvik.vm.native.bridge": self.nb_prop,
                "ro.enable.native.bridge.exec": self.bridge_exec,
                "ro.enable.native.bridge.exec64": self.bridge_exec64,
                "ro.vendor.enable.native.bridge.exec": self.vendor_exec,
                "ro.vendor.enable.native.bridge.exec64": self.vendor_exec64,
                "ro.dalvik.vm.isa.arm": self.isa_arm,
                "ro.dalvik.vm.isa.arm64": self.isa_arm64,
                "ndk_translation.mode": self.ndk_mode,
                "net.dns1": self.dns1,
            }
            return (0, mapping.get(prop, "") + "\n", "", False)
        if "/system/lib/libndk_translation.so" in joined:
            return (0, "PRESENT\n" if self.libndk_arm32 else "ABSENT\n", "", False)
        if "/system/lib64/libndk_translation.so" in joined:
            return (0, "PRESENT\n" if self.libndk_arm64 else "ABSENT\n", "", False)
        if "/system/lib/libhoudini.so" in joined:
            return (0, "PRESENT\n" if self.libhoudini_arm32 else "ABSENT\n", "", False)
        if "/system/lib64/libhoudini.so" in joined:
            return (0, "PRESENT\n" if self.libhoudini_arm64 else "ABSENT\n", "", False)
        if "/system/lib64/libberberis_arm64.so" in joined:
            return (0, "PRESENT\n" if self.libberberis_arm64 else "ABSENT\n", "", False)
        if "/proc/sys/fs/binfmt_misc/" in joined:
            if not self.binfmt_entries:
                return (0, "arm_exe=0\narm_dyn=0\narm64_exe=0\narm64_dyn=0\n", "", False)
            out_lines = [
                f"{k}={1 if self.binfmt_entries.get(k) else 0}"
                for k in ("arm_exe", "arm_dyn", "arm64_exe", "arm64_dyn")
            ]
            return (0, "\n".join(out_lines) + "\n", "", False)
        if "/data/tombstones" in joined and "ls" in joined:
            if not self.tombstones:
                return (0, "", "", False)
            return (0, "\n".join(self.tombstones.keys()) + "\n", "", False)
        if "/data/tombstones/" in joined and "tail" in joined:
            for name, body in self.tombstones.items():
                if f"/data/tombstones/{name}" in joined:
                    return (0, body, "", False)
            return (1, "", "No such file", False)
        if "dmesg" in joined:
            if self.dmesg_rc != 0:
                return (0, f"__DMESG_ERR__:{self.dmesg_rc}:{self.dmesg_out}\n", "", False)
            sec = "\n".join(ln for ln in self.dmesg_out.splitlines() if "seccomp" in ln.lower())
            return (0, sec + ("\n" if sec else ""), "", False)
        if "date" in joined and "%m-%d" in joined:
            if self.timestamps:
                return (0, self.timestamps.pop(0) + "\n", "", False)
            return (1, "", "date unavailable", False)
        if "dumpsys" in cmd and "package" in cmd:
            if self.package_abi is not None:
                return (0, f"Package [com.test.app]:\n  primaryCpuAbi={self.package_abi}\n", "", False)
            return (0, "", "", False)
        if "force-stop" in cmd or "keyevent" in cmd:
            return (0, "", "", False)
        if "am" in cmd and "start" in cmd:
            return (0, "Status: ok\n", "", False)
        if "monkey" in cmd:
            return (0, "Events injected: 1\n", "", False)
        if "pidof" in cmd:
            return (0, self.pid_out + "\n", "", False) if self.pid_out else (1, "", "", False)
        if "window" in cmd:
            return (0, self.window_out + "\n", "", False)
        if "meminfo" in cmd:
            val = self.pss_samples.pop(0) if self.pss_samples else 61000
            return (0, f"TOTAL PSS:   {val}   TOTAL RSS: 100000\n", "", False)
        if "cpuinfo" in cmd:
            return (0, self.cpuinfo_out + "\n", "", False)
        if "top" in cmd:
            return (0, f"PID USER PR NI VIRT RES SHR S %CPU %MEM TIME+ ARGS\n{self.cpu_line}\n", "", False)
        if "logcat" in cmd:
            if "-T" in cmd:
                ts_idx = cmd.index("-T") + 1
                if ts_idx < len(cmd) and cmd[ts_idx] in self.logcat_by_ts:
                    return (0, self.logcat_by_ts[cmd[ts_idx]], "", False)
            return (0, self.logcat, "", False)
        if "route" in cmd and "get" in cmd:
            if self.route_get_out:
                return (0, self.route_get_out + "\n", "", False)
            return (2, "", "RTNETLINK answers: Network is unreachable\n", False)
        if "route" in cmd:
            return (0, self.route_out + "\n", "", False)
        if "ping" in cmd:
            return (self.ping_rc, self.ping_out + "\n", "", False)
        if len(cmd) >= 2 and cmd[1] == "session" and "waydroid" in cmd[0]:
            return (0, "ok\n", "", False)
        if "pm" in cmd and "path" in cmd:
            return (0, "package:/data/app/com.test.app/base.apk\n", "", False)
        return (1, "", f"unexpected mock cmd: {joined}", False)


def _healthy_runtime_health() -> runner_mod.RuntimeHealth:
    return runner_mod.RuntimeHealth(
        adb_available=True,
        device_connected=True,
        boot_completed=True,
        abilist=["x86_64", "x86", "arm64-v8a", "armeabi-v7a", "armeabi"],
        native_bridge_prop="libndk_translation.so",
        libndk_present=True,
        supports_arm32=True,
        supports_arm64=True,
        errors=[],
        transport="adb",
        transport_bin="/usr/bin/adb",
        waydroid_available=True,
        libndk_arm32_present=True,
        libndk_arm64_present=True,
        bridge_exec_enabled=True,
        vendor_bridge_exec_enabled=True,
        vendor_bridge_exec64_enabled=True,
        isa_arm="x86",
        isa_arm64="x86_64",
        bridge_ready_arm32=True,
        bridge_ready_arm64=True,
    )


class StabilityRunnerTests(unittest.TestCase):
    def test_matrix_has_12_rows_and_2_abis(self) -> None:
        self.assertEqual(len(runner_mod.MATRIX_ROWS), 12)
        self.assertEqual(runner_mod.ABIS, ("armeabi-v7a", "arm64-v8a"))

    def test_missing_adb_reports_infrastructure_failure(self) -> None:
        report = runner_mod.run_suite(
            arm32_package="com.test.app",
            arm64_package="com.test.app",
            runner=FakeAdb(),
            adb_path_resolver=lambda _: None,
        )
        self.assertEqual(report["overall_status"], "INFRASTRUCTURE_FAILURE")
        self.assertEqual(report["summary"]["total_rows"], 24)
        self.assertEqual(report["summary"]["by_status"]["INFRASTRUCTURE_FAILURE"], 24)

    def test_missing_arm_bridge_is_reported_per_abi(self) -> None:
        fake = FakeAdb(abilist="x86_64,x86,armeabi-v7a", nb_prop="libndk_translation.so")
        report = runner_mod.run_suite(
            arm32_package="com.test.app",
            arm64_package="com.test.app",
            runner=fake,
            adb_path_resolver=lambda _: "/usr/bin/adb",
        )
        self.assertEqual(report["summary"]["by_abi"]["armeabi-v7a"]["PASS"], 11)
        self.assertEqual(report["summary"]["by_abi"]["armeabi-v7a"]["SKIPPED"], 1)
        self.assertEqual(report["summary"]["by_abi"]["arm64-v8a"]["BRIDGE_UNAVAILABLE"], 12)
        self.assertEqual(report["summary"]["root_causes_by_abi"]["arm64-v8a"]["category"], "abi_unsupported")
        self.assertIsNone(report["summary"]["root_causes_by_abi"]["armeabi-v7a"])
        # Never calls pm clear or waydroid init -f
        for cmd in fake.calls:
            self.assertNotIn("clear", cmd)
            self.assertNotIn("-f", cmd)

    def test_full_pass_with_opt_in_container_restart(self) -> None:
        fake = FakeAdb(pss_samples=[50000, 52000, 50000, 51000])
        report = runner_mod.run_suite(
            arm32_package="com.test.app",
            arm32_component="com.test.app/.MainActivity",
            arm64_package="com.test.app",
            arm64_component="com.test.app/.MainActivity",
            allow_container_restart=True,
            runner=fake,
            adb_path_resolver=lambda _: "/usr/bin/adb",
        )
        self.assertEqual(report["overall_status"], "PASS")
        self.assertEqual(report["summary"]["by_status"]["PASS"], 24)
        self.assertFalse(report["safety"]["clears_app_data"])
        self.assertFalse(report["safety"]["resets_waydroid"])

    def test_detects_anr_native_crash_bridge_error_and_java_exception(self) -> None:
        log = "\n".join([
            "E ActivityManager: ANR in com.test.app (com.test.app/.MainActivity)",
            "F libc    : Fatal signal 11 (SIGSEGV), code 1 (SEGV_MAPERR) in tid 1234",
            'E AndroidRuntime: java.lang.UnsatisfiedLinkError: dlopen failed: library "libfoo.so" not found',
            "E AndroidRuntime: FATAL EXCEPTION: main",
            "E AndroidRuntime: Process: com.test.app, PID: 1234",
        ])
        fake = FakeAdb(logcat=log)
        report = runner_mod.run_suite(
            arm32_package="com.test.app",
            runner=fake,
            adb_path_resolver=lambda _: "/usr/bin/adb",
        )
        rows = {r["row_id"]: r for r in report["results"] if r["abi"] == "armeabi-v7a"}
        self.assertEqual(rows["anr_check"]["status"], "ANR")
        self.assertEqual(rows["native_crash_check"]["status"], "CRASH")
        self.assertEqual(rows["native_bridge_load_check"]["status"], "CRASH")
        self.assertEqual(rows["java_exception_check"]["status"], "CRASH")
        self.assertEqual(rows["native_bridge_load_check"]["root_cause"]["category"], "missing_native_lib_dep")
        self.assertEqual(report["summary"]["root_causes_by_abi"]["armeabi-v7a"]["category"], "missing_native_lib_dep")
        self.assertEqual(report["overall_status"], "FAIL")

    def test_timeout_and_memory_spike_are_classified(self) -> None:
        fake = FakeAdb(
            pss_samples=[10000, 250000],
            timeout_on=("dumpsys window",),
        )
        report = runner_mod.run_suite(
            arm32_package="com.test.app",
            runner=fake,
            adb_path_resolver=lambda _: "/usr/bin/adb",
        )
        rows = {r["row_id"]: r["status"] for r in report["results"] if r["abi"] == "armeabi-v7a"}
        self.assertEqual(rows["activity_render"], "TIMEOUT")
        self.assertEqual(rows["memory_stability"], "FAIL")

    def test_rejects_invalid_package_or_component_name(self) -> None:
        with self.assertRaises(ValueError):
            runner_mod.validate_package_name("com.bad;rm -rf /")
        with self.assertRaises(ValueError):
            runner_mod.validate_component("com.bad/foo;id")

    def test_cli_writes_json_report(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            out = Path(tmp) / "report.json"
            rc = runner_mod.main([
                "--transport", "adb",
                "--adb", "nonexistent-adb-binary-xyz",
                "--preconditions-only",
                "--json-out", str(out),
            ])
            self.assertEqual(rc, 3)
            data = json.loads(out.read_text(encoding="utf-8"))
            self.assertEqual(data["schema_version"], 1)
            self.assertEqual(data["overall_status"], "INFRASTRUCTURE_FAILURE")

    # --- 7-Category Crash Root-Cause Classifier tests ---

    def test_classifier_all_7_categories_in_strict_priority(self) -> None:
        ok_health = _healthy_runtime_health()

        # 1. no_bridge (missing per-ABI .so or prop or exec disabled)
        no_arm32_health = dataclasses.replace(ok_health, libndk_arm32_present=False, bridge_ready_arm32=False)
        rc1 = runner_mod.classify_crash_root_cause("armeabi-v7a", no_arm32_health, "")
        assert rc1 is not None
        self.assertEqual(rc1["category"], "no_bridge")
        self.assertIn("/system/lib/libndk_translation.so", rc1["reason"])

        # 2. bridge_failed_to_load
        log2 = "E nativeloader: Failed to load native bridge implementation: libndk_translation.so"
        rc2 = runner_mod.classify_crash_root_cause("arm64-v8a", ok_health, log2)
        assert rc2 is not None
        self.assertEqual(rc2["category"], "bridge_failed_to_load")

        # 3. abi_unsupported (real bionic e_machine message)
        log3 = 'E linker  : dlopen failed: "/data/app/libfoo.so" has unexpected e_machine: 183 (EM_AARCH64)'
        rc3 = runner_mod.classify_crash_root_cause("arm64-v8a", ok_health, log3)
        assert rc3 is not None
        self.assertEqual(rc3["category"], "abi_unsupported")

        # 4. missing_native_lib_dep
        log4 = 'E AndroidRuntime: java.lang.UnsatisfiedLinkError: dlopen failed: library "libvulkan_helper.so" not found'
        rc4 = runner_mod.classify_crash_root_cause("arm64-v8a", ok_health, log4)
        assert rc4 is not None
        self.assertEqual(rc4["category"], "missing_native_lib_dep")

        # 5. linker_error
        log5 = 'E linker  : dlopen failed: cannot locate symbol "__aeabi_memclr" referenced by "/data/app/libgame.so"'
        rc5 = runner_mod.classify_crash_root_cause("armeabi-v7a", ok_health, log5)
        assert rc5 is not None
        self.assertEqual(rc5["category"], "linker_error")

        log5b = 'E linker  : dlopen failed: library "libvendor.so" is not accessible for the namespace "classloader-namespace"'
        rc5b = runner_mod.classify_crash_root_cause("arm64-v8a", ok_health, log5b)
        assert rc5b is not None
        self.assertEqual(rc5b["category"], "linker_error")

        # 6. bridge_crash_during_translation
        log6 = "\n".join([
            "F DEBUG   : pid: 1234, tid: 1256, name: main  >>> com.test.app <<<",
            "F DEBUG   : signal 11 (SIGSEGV), code 1 (SEGV_MAPERR)",
            "F DEBUG   :   #00 pc 00041234 /system/lib64/libndk_translation.so (berberis::HeavyOptimizeRegion+0x84)",
        ])
        rc6 = runner_mod.classify_crash_root_cause("arm64-v8a", ok_health, log6, package="com.test.app")
        assert rc6 is not None
        self.assertEqual(rc6["category"], "bridge_crash_during_translation")

        log6_sigsys = "F libc    : Fatal signal 31 (SIGSYS), code 1 (SYS_SECCOMP) in tid 1234 (com.test.app)"
        rc6_sys = runner_mod.classify_crash_root_cause("arm64-v8a", ok_health, log6_sigsys, package="com.test.app")
        assert rc6_sys is not None
        self.assertEqual(rc6_sys["category"], "bridge_crash_during_translation")

        # SIGILL + missing host ISA flags -> bridge_crash_during_translation
        log6_isa = "F libc    : Fatal signal 4 (SIGILL), code 2 in tid 1234 (com.test.app)"
        rc6_isa = runner_mod.classify_crash_root_cause(
            "arm64-v8a", ok_health, log6_isa, package="com.test.app", host_cpu_flags=["sse2"]
        )
        assert rc6_isa is not None
        self.assertEqual(rc6_isa["category"], "bridge_crash_during_translation")
        self.assertIn("ssse3", rc6_isa["reason"])

        # 7. app_specific_crash
        log7 = "\n".join([
            "E AndroidRuntime: FATAL EXCEPTION: main",
            "E AndroidRuntime: Process: com.test.app, PID: 1234",
            "E AndroidRuntime: java.lang.NullPointerException: Attempt to invoke virtual method",
        ])
        rc7 = runner_mod.classify_crash_root_cause("arm64-v8a", ok_health, log7, package="com.test.app")
        assert rc7 is not None
        self.assertEqual(rc7["category"], "app_specific_crash")

        # Priority dominance: bridge_failed_to_load beats abi_unsupported + missing_native_lib_dep + app_specific_crash
        combined = "\n".join([log7, log6, log5, log4, log3, log2])
        rc_dom = runner_mod.classify_crash_root_cause("arm64-v8a", ok_health, combined, package="com.test.app")
        assert rc_dom is not None
        self.assertEqual(rc_dom["category"], "bridge_failed_to_load")

        # Clean log + healthy bridge -> None
        self.assertIsNone(
            runner_mod.classify_crash_root_cause("arm64-v8a", ok_health, "I ActivityManager: Displayed com.test.app/.MainActivity", package="com.test.app")
        )

    # --- False-positive elimination tests ---

    def test_package_scoped_anr_and_java_exception_ignore_unrelated_apps(self) -> None:
        log = "\n".join([
            "E ActivityManager: ANR in com.unrelated.app (com.unrelated.app/.MainActivity)",
            "E ActivityManager: Application Not Responding",
            "E ActivityManager: Process: com.unrelated.app",
            "E AndroidRuntime: FATAL EXCEPTION: main",
            "E AndroidRuntime: Process: com.unrelated.app, PID: 9999",
            "E AndroidRuntime: java.lang.IllegalStateException: crash in other app",
            "I ActivityManager: Displayed com.test.app/.MainActivity",
        ])
        self.assertEqual(runner_mod.detect_anr(log, package="com.test.app"), [])
        self.assertEqual(runner_mod.detect_java_exceptions(log, package="com.test.app"), [])

        # Confirm same log DOES catch unrelated app when queried for it
        self.assertEqual(len(runner_mod.detect_anr(log, package="com.unrelated.app")), 2)
        self.assertGreaterEqual(len(runner_mod.detect_java_exceptions(log, package="com.unrelated.app")), 2)

        # Confirm full run for com.test.app passes despite unrelated crashes in logcat
        fake = FakeAdb(logcat=log)
        report = runner_mod.run_suite(
            arm32_package="com.test.app",
            runner=fake,
            adb_path_resolver=lambda _: "/usr/bin/adb",
        )
        rows = {r["row_id"]: r["status"] for r in report["results"] if r["abi"] == "armeabi-v7a"}
        self.assertEqual(rows["anr_check"], "PASS")
        self.assertEqual(rows["java_exception_check"], "PASS")

    def test_native_crash_noise_dropped_and_scoped_by_pid_and_package(self) -> None:
        noisy_log = "\n".join([
            "I tombstoned: listening on /dev/socket/tombstoned_crash",
            "I DEBUG   : Build fingerprint: 'waydroid/lineage_waydroid_x86_64/waydroid_x86_64:13'",
            "I DEBUG   : backtrace:",
            "12-24 10:00:01.000  9999  9999 F libc    : Fatal signal 11 (SIGSEGV), code 1 in tid 9999 (com.other.app)",
            "F DEBUG   : *** *** *** *** *** *** *** *** *** *** *** *** *** *** *** ***",
            "F DEBUG   : pid: 9999, tid: 9999, name: main  >>> com.other.app <<<",
            "F DEBUG   : signal 6 (SIGABRT), code -1 (SI_QUEUE)",
        ])
        self.assertEqual(
            runner_mod.detect_native_crashes(noisy_log, package="com.test.app", pids=["1234"]),
            [],
        )

        target_log = "\n".join([
            "12-24 10:00:02.000  1234  1234 F libc    : Fatal signal 31 (SIGSYS), code 1 in tid 1234 (com.test.app)",
            "12-24 10:00:02.100  1234  1234 F libc    : Fatal signal 5 (SIGTRAP), code 1 in tid 1234 (com.test.app)",
            "12-24 10:00:02.200  1234  1234 F libc    : Fatal signal 8 (SIGFPE), code 1 in tid 1234 (com.test.app)",
        ])
        hits = runner_mod.detect_native_crashes(target_log, package="com.test.app", pids=["1234"])
        self.assertEqual(len(hits), 3)

    def test_real_bionic_emachine_sigsys_and_heavy_optimize_region_detection(self) -> None:
        log = "\n".join([
            'E linker  : dlopen failed: "/data/app/libarm32.so" has unexpected e_machine: 40 (EM_ARM)',
            'E linker  : dlopen failed: "/data/app/libarm64.so" has unexpected e_machine: 183 (EM_AARCH64)',
            "E nativeloader: Failed to load native bridge implementation",
            "E nativeloader: Unsupported native bridge API version",
            "E nativeloader: native bridge is not initialized",
            "E nativeloader: Failed to get system namespace for loading",
            'E linker  : cannot locate symbol "foo" referenced by "libapp.so"',
            'E linker  : library "libsec.so" is not accessible for the namespace "classloader-namespace"',
            "E ndk_translation: failed to translate instruction at 0x1000",
            "F DEBUG   : #00 pc 00001234 /system/lib64/libndk_translation.so (berberis::HeavyOptimizeRegion+0x10)",
            "E PackageManager: INSTALL_FAILED_NO_MATCHING_ABIS: Failed to extract native libraries",
        ])
        bridge_hits = runner_mod.detect_native_bridge_errors(log)
        self.assertEqual(len(bridge_hits), 11)

        sig_log = "F libc    : Fatal signal 31 (SIGSYS), code 1 in tid 1234"
        self.assertEqual(len(runner_mod.detect_native_crashes(sig_log, pids=["1234"])), 1)

    # --- Timestamp-scoped logcat isolation ---

    def test_timestamp_scoped_logcat_isolates_arm32_from_arm64(self) -> None:
        ts_arm32 = "12-24 10:00:00.000"
        ts_arm64 = "12-24 10:05:00.000"
        arm32_crash = "\n".join([
            "E AndroidRuntime: FATAL EXCEPTION: main",
            "E AndroidRuntime: Process: com.test.arm32, PID: 1234",
            "E AndroidRuntime: java.lang.RuntimeException: arm32 boom",
        ])
        arm64_clean = "I ActivityManager: Displayed com.test.arm64/.MainActivity\n"

        fake = FakeAdb(
            timestamps=[ts_arm32, ts_arm64],
            logcat_by_ts={ts_arm32: arm32_crash, ts_arm64: arm64_clean},
            window_out="mCurrentFocus=Window{123 u0 com.test.arm32/.MainActivity}\nmFocusedApp=ActivityRecord{456 u0 com.test.arm64/.MainActivity}",
            cpu_line="1234 u0_a100 20 0 1G 120M 80M S 4.5 1.2 0:02.00 com.test.arm",
            pss_samples=[50000, 51000, 50000, 51000],
        )
        report = runner_mod.run_suite(
            arm32_package="com.test.arm32",
            arm64_package="com.test.arm64",
            runner=fake,
            adb_path_resolver=lambda _: "/usr/bin/adb",
        )
        arm32_rows = {r["row_id"]: r for r in report["results"] if r["abi"] == "armeabi-v7a"}
        arm64_rows = {r["row_id"]: r for r in report["results"] if r["abi"] == "arm64-v8a"}
        self.assertEqual(arm32_rows["java_exception_check"]["status"], "CRASH")
        self.assertEqual(arm32_rows["java_exception_check"]["metrics"]["logcat_since"], ts_arm32)
        self.assertEqual(arm64_rows["java_exception_check"]["status"], "PASS")
        self.assertEqual(arm64_rows["java_exception_check"]["metrics"]["logcat_since"], ts_arm64)
        self.assertTrue(any("-b" in c and "main,system,crash" in c and "-T" in c for c in fake.calls))

        # Fallback to -b main,system,crash -d -t 500 when `date` fails
        fake_no_date = FakeAdb(timestamps=[])
        runner_mod.run_suite(
            arm32_package="com.test.app",
            runner=fake_no_date,
            adb_path_resolver=lambda _: "/usr/bin/adb",
        )
        self.assertTrue(any("-b" in c and "main,system,crash" in c and "-t" in c and "500" in c for c in fake_no_date.calls))

    # --- Separate ARM32 vs ARM64 libndk presence & exec props ---

    def test_separate_libndk_arm32_and_arm64_presence_checks(self) -> None:
        fake = FakeAdb(
            abilist="x86_64,x86,arm64-v8a,armeabi-v7a,armeabi",
            nb_prop="libndk_translation.so",
            libndk_arm32=False,
            libndk_arm64=True,
        )
        report = runner_mod.run_suite(
            arm32_package="com.test.app",
            arm64_package="com.test.app",
            runner=fake,
            adb_path_resolver=lambda _: "/usr/bin/adb",
        )
        rh = report["runtime_health"]
        self.assertFalse(rh["libndk_arm32_present"])
        self.assertTrue(rh["libndk_arm64_present"])
        self.assertTrue(rh["libndk_present"])
        self.assertFalse(rh["bridge_ready_arm32"])
        self.assertTrue(rh["bridge_ready_arm64"])
        self.assertEqual(report["summary"]["by_abi"]["armeabi-v7a"]["BRIDGE_UNAVAILABLE"], 12)
        self.assertEqual(report["summary"]["by_abi"]["arm64-v8a"]["PASS"], 11)
        self.assertEqual(report["summary"]["root_causes_by_abi"]["armeabi-v7a"]["category"], "no_bridge")
        self.assertIsNone(report["summary"]["root_causes_by_abi"]["arm64-v8a"])

    def test_vendor_exec64_disabled_blocks_only_arm64(self) -> None:
        fake = FakeAdb(
            bridge_exec="1",
            vendor_exec="1",
            vendor_exec64="0",
            libndk_arm32=True,
            libndk_arm64=True,
        )
        report = runner_mod.run_suite(
            arm32_package="com.test.app",
            arm64_package="com.test.app",
            runner=fake,
            adb_path_resolver=lambda _: "/usr/bin/adb",
        )
        rh = report["runtime_health"]
        self.assertTrue(rh["bridge_ready_arm32"])
        self.assertFalse(rh["bridge_ready_arm64"])
        self.assertEqual(report["summary"]["by_abi"]["arm64-v8a"]["BRIDGE_UNAVAILABLE"], 12)
        self.assertEqual(report["summary"]["root_causes_by_abi"]["arm64-v8a"]["category"], "no_bridge")

    # --- Native waydroid-shell fallback transport ---

    def test_waydroid_shell_fallback_when_adb_missing(self) -> None:
        fake = FakeAdb(pss_samples=[50000, 51000, 50000, 51000])
        report = runner_mod.run_suite(
            arm32_package="com.test.app",
            arm64_package="com.test.app",
            runner=fake,
            transport="auto",
            adb_path_resolver=lambda _: None,
            waydroid_path_resolver=lambda _: "/usr/bin/waydroid",
        )
        rh = report["runtime_health"]
        self.assertEqual(rh["transport"], "waydroid-shell")
        self.assertFalse(rh["adb_available"])
        self.assertTrue(rh["waydroid_available"])
        self.assertTrue(rh["device_connected"])
        self.assertEqual(report["summary"]["by_status"]["PASS"], 22)
        self.assertEqual(report["summary"]["by_status"]["SKIPPED"], 2)
        self.assertTrue(any(c[:3] == ["/usr/bin/waydroid", "shell", "--"] for c in fake.calls))
        self.assertTrue(any(c[:4] == ["/usr/bin/waydroid", "shell", "--", "logcat"] for c in fake.calls))

    def test_waydroid_shell_fallback_when_adb_disconnected(self) -> None:
        fake = FakeAdb(adb_connected=False)
        report = runner_mod.run_suite(
            arm64_package="com.test.app",
            runner=fake,
            transport="auto",
            adb_path_resolver=lambda name: f"/usr/bin/{name}",
        )
        self.assertEqual(report["runtime_health"]["transport"], "waydroid-shell")
        self.assertEqual(report["summary"]["by_abi"]["arm64-v8a"]["PASS"], 11)

    def test_explicit_adb_transport_does_not_fallback_to_waydroid(self) -> None:
        fake = FakeAdb(adb_connected=False)
        report = runner_mod.run_suite(
            arm64_package="com.test.app",
            runner=fake,
            transport="adb",
            adb_path_resolver=lambda name: f"/usr/bin/{name}",
        )
        self.assertEqual(report["overall_status"], "INFRASTRUCTURE_FAILURE")
        self.assertEqual(report["runtime_health"]["transport"], "none")

    # --- Package ABI, CPU PID/dumpsys fallback, Network route vs DNS, Detached restart, Soak ---

    def test_package_abi_x86_64_warns_and_prevents_false_arm_pass(self) -> None:
        fake = FakeAdb(package_abi="x86_64", pss_samples=[50000, 51000, 50000, 51000])
        report = runner_mod.run_suite(
            arm32_package="com.test.app",
            arm64_package="com.test.app",
            allow_container_restart=True,
            runner=fake,
            adb_path_resolver=lambda _: "/usr/bin/adb",
        )
        self.assertEqual(report["overall_status"], "PARTIAL")
        self.assertTrue(report["summary"]["warnings"])
        self.assertIn("x86_64", report["summary"]["warnings"][0])
        cold_arm64 = [r for r in report["results"] if r["abi"] == "arm64-v8a" and r["row_id"] == "cold_launch"][0]
        self.assertEqual(cold_arm64["metrics"]["package_abi"], "x86_64")
        self.assertFalse(cold_arm64["metrics"]["arm_coverage_verified"])

    def test_cpu_stability_handles_truncated_comm_via_pid_and_falls_back_to_dumpsys_cpuinfo(self) -> None:
        # 15-char truncated /proc/<pid>/comm in top output
        fake_pid = FakeAdb(
            pid_out="4321",
            cpu_line="4321 u0_a100 20 0 1G 120M 80M S 7.5 1.2 0:02.00 com.very.long.p",
            window_out="mCurrentFocus=Window{123 u0 com.very.long.package.name/.MainActivity}",
        )
        report1 = runner_mod.run_suite(
            arm64_package="com.very.long.package.name",
            runner=fake_pid,
            adb_path_resolver=lambda _: "/usr/bin/adb",
        )
        cpu_row1 = [r for r in report1["results"] if r["abi"] == "arm64-v8a" and r["row_id"] == "cpu_stability"][0]
        self.assertEqual(cpu_row1["status"], "PASS")
        self.assertEqual(cpu_row1["metrics"]["cpu_percent"], 7.5)
        self.assertEqual(cpu_row1["metrics"]["source"], "top_pid")
        self.assertTrue(any("-p" in c and "4321" in c for c in fake_pid.calls))

        # Fallback to `dumpsys cpuinfo` when `top` does not include the process
        fake_fallback = FakeAdb(
            pid_out="4321",
            cpu_line="",
            cpuinfo_out="  3.2% 4321/com.very.long.package.name: 2.0% user + 1.2% kernel",
            window_out="mCurrentFocus=Window{123 u0 com.very.long.package.name/.MainActivity}",
        )
        report2 = runner_mod.run_suite(
            arm64_package="com.very.long.package.name",
            runner=fake_fallback,
            adb_path_resolver=lambda _: "/usr/bin/adb",
        )
        cpu_row2 = [r for r in report2["results"] if r["abi"] == "arm64-v8a" and r["row_id"] == "cpu_stability"][0]
        self.assertEqual(cpu_row2["status"], "PASS")
        self.assertEqual(cpu_row2["metrics"]["cpu_percent"], 3.2)
        self.assertEqual(cpu_row2["metrics"]["source"], "dumpsys_cpuinfo")

    def test_network_distinguishes_route_get_fallback_and_dns_missing(self) -> None:
        # Policy routing fallback (`ip -4 route get 1.1.1.1`) succeeds when `table all default` is empty
        fake_route_get = FakeAdb(
            route_out="",
            route_get_out="1.1.1.1 via 192.168.240.1 dev eth0 src 192.168.240.112 uid 0",
            dns1="192.168.240.1",
        )
        r1 = runner_mod.run_suite(arm64_package="com.test.app", runner=fake_route_get, adb_path_resolver=lambda _: "/usr/bin/adb")
        net1 = [r for r in r1["results"] if r["abi"] == "arm64-v8a" and r["row_id"] == "network_in_app"][0]
        self.assertEqual(net1["status"], "PASS")
        self.assertEqual(net1["metrics"]["route_source"], "route_get")

        # Route present but net.dns1 missing -> FAIL specifically citing DNS
        fake_no_dns = FakeAdb(dns1="")
        r2 = runner_mod.run_suite(arm64_package="com.test.app", runner=fake_no_dns, adb_path_resolver=lambda _: "/usr/bin/adb")
        net2 = [r for r in r2["results"] if r["abi"] == "arm64-v8a" and r["row_id"] == "network_in_app"][0]
        self.assertEqual(net2["status"], "FAIL")
        self.assertTrue(net2["metrics"]["route_ok"])
        self.assertFalse(net2["metrics"]["dns_configured"])
        self.assertIn("DNS", net2["reason"])

        # Route missing -> FAIL specifically citing route
        fake_no_route = FakeAdb(route_out="", route_get_out="", dns1="192.168.240.1")
        r3 = runner_mod.run_suite(arm64_package="com.test.app", runner=fake_no_route, adb_path_resolver=lambda _: "/usr/bin/adb")
        net3 = [r for r in r3["results"] if r["abi"] == "arm64-v8a" and r["row_id"] == "network_in_app"][0]
        self.assertEqual(net3["status"], "FAIL")
        self.assertFalse(net3["metrics"]["route_ok"])
        self.assertIn("default route missing", net3["reason"])

    def test_container_restart_starts_detached_and_polls_boot_completed(self) -> None:
        bg_calls: List[List[str]] = []

        def fake_bg_starter(argv: Sequence[str]) -> Tuple[bool, str]:
            bg_calls.append(list(argv))
            return (True, "")

        # First call is health check (1), then during restart poll: 0 -> 0 -> 1
        fake = FakeAdb(boot_sequence=["1", "0", "0", "1"])
        report = runner_mod.run_suite(
            arm64_package="com.test.app",
            allow_container_restart=True,
            runner=fake,
            adb_path_resolver=lambda _: "/usr/bin/adb",
            background_starter=fake_bg_starter,
        )
        restart_row = [r for r in report["results"] if r["abi"] == "arm64-v8a" and r["row_id"] == "container_restart_persistence"][0]
        self.assertEqual(restart_row["status"], "PASS")
        self.assertEqual(bg_calls, [["waydroid", "session", "start"]])
        # Verify synchronous runner was NEVER called with `waydroid session start`
        self.assertFalse(any(c[:3] == ["waydroid", "session", "start"] for c in fake.calls))

    def test_soak_seconds_bounds_up_to_3600(self) -> None:
        self.assertEqual(runner_mod.MAX_SOAK_SECONDS, 3600.0)
        with self.assertRaises(ValueError):
            runner_mod.run_suite(soak_seconds=3601.0, preconditions_only=True, adb_path_resolver=lambda _: None)
        with self.assertRaises(ValueError):
            runner_mod.run_suite(soak_seconds=-1.0, preconditions_only=True, adb_path_resolver=lambda _: None)

    def test_airootfs_runner_byte_for_byte_parity(self) -> None:
        self.assertTrue(RUNNER_PATH.is_file(), f"Missing {RUNNER_PATH}")
        self.assertTrue(AIROOTFS_RUNNER_PATH.is_file(), f"Missing {AIROOTFS_RUNNER_PATH}")
        self.assertEqual(
            RUNNER_PATH.read_bytes(),
            AIROOTFS_RUNNER_PATH.read_bytes(),
            "scripts/testing/mai_stability_runner.py and airootfs copy MUST be byte-for-byte identical",
        )

    def test_hardware_check_cpu_flags_binfmt_and_optional_adb(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            tmp_path = Path(tmp)
            cpuinfo = tmp_path / "cpuinfo"
            cpuinfo.write_text(
                "processor\t: 0\n"
                "vendor_id\t: GenuineIntel\n"
                "cpu family\t: 6\n"
                "model name\t: Intel Test CPU\n"
                "flags\t\t: fpu vme ssse3 sse4_1 sse4_2 movbe popcnt avx avx2 fma f16c bmi1 bmi2 aes pclmulqdq sha_ni abm lzcnt\n",
                encoding="utf-8",
            )
            filesystems = tmp_path / "filesystems"
            filesystems.write_text("nodev\tproc\nnodev\tbinfmt_misc\n", encoding="utf-8")
            binfmt_dir = tmp_path / "binfmt_misc"
            binfmt_dir.mkdir()
            (binfmt_dir / "status").write_text("enabled\n", encoding="utf-8")
            (binfmt_dir / "register").write_text("", encoding="utf-8")
            (binfmt_dir / "arm64_ndk").write_text("enabled\n", encoding="utf-8")

            # Waydroid installed, adb missing -> adb MUST NOT be a blocker!
            rep_wd_only = hw_mod.collect(
                timeout=2.0,
                cpuinfo_path=str(cpuinfo),
                filesystems_path=str(filesystems),
                binfmt_dir_path=str(binfmt_dir),
                which_fn=lambda name: "/usr/bin/waydroid" if name == "waydroid" else None,
            )
            self.assertEqual(rep_wd_only["checks"]["cpu_vendor"], "GenuineIntel")
            self.assertEqual(rep_wd_only["checks"]["cpu_family"], 6)
            self.assertTrue(rep_wd_only["checks"]["cpu_isa_flags"]["ssse3"])
            self.assertTrue(rep_wd_only["checks"]["cpu_isa_flags"]["sse4_1"])
            self.assertTrue(rep_wd_only["checks"]["cpu_isa_flags"]["sse4_2"])
            self.assertTrue(rep_wd_only["checks"]["cpu_isa_flags"]["popcnt"])
            self.assertTrue(rep_wd_only["checks"]["cpu_isa_flags"]["movbe"])
            self.assertTrue(rep_wd_only["checks"]["cpu_isa_flags"]["teto_fast_bmi2"])
            self.assertTrue(rep_wd_only["checks"]["cpu_isa_flags"]["arm_bridge_isa_ready"])
            self.assertTrue(rep_wd_only["checks"]["cpu_isa_flags"]["libndk_arm32_isa_ready"])
            self.assertTrue(rep_wd_only["checks"]["binfmt_misc"]["in_proc_filesystems"])
            self.assertTrue(rep_wd_only["checks"]["binfmt_misc"]["mounted"])
            self.assertTrue(rep_wd_only["checks"]["binfmt_misc"]["arm64_registered"])
            self.assertFalse(any("adb" in b.lower() for b in rep_wd_only["blockers"]))
            self.assertTrue(any("adb" in n.lower() for n in rep_wd_only["notes"]))

            # Neither waydroid nor adb installed -> MUST be a blocker!
            rep_none = hw_mod.collect(
                timeout=2.0,
                cpuinfo_path=str(cpuinfo),
                filesystems_path=str(filesystems),
                binfmt_dir_path=str(binfmt_dir),
                which_fn=lambda _name: None,
            )
            self.assertTrue(any("neither waydroid" in b.lower() for b in rep_none["blockers"]))

            # Missing required CPU ISA flags on x86_64 -> flagged
            old_cpuinfo = tmp_path / "cpuinfo_old"
            old_cpuinfo.write_text(
                "processor\t: 0\n"
                "vendor_id\t: AuthenticAMD\n"
                "flags\t\t: fpu vme sse2\n",
                encoding="utf-8",
            )
            rep_old_cpu = hw_mod.collect(
                timeout=2.0,
                cpuinfo_path=str(old_cpuinfo),
                filesystems_path=str(filesystems),
                binfmt_dir_path=str(binfmt_dir),
                which_fn=lambda name: "/usr/bin/waydroid" if name == "waydroid" else None,
            )
            self.assertEqual(rep_old_cpu["checks"]["cpu_vendor"], "AuthenticAMD")
            self.assertFalse(rep_old_cpu["checks"]["cpu_isa_flags"]["arm_bridge_isa_ready"])
            self.assertEqual(
                rep_old_cpu["checks"]["cpu_isa_flags"]["missing_arm_bridge_flags"],
                ["ssse3", "sse4_1", "sse4_2", "popcnt"],
            )
            self.assertEqual(
                rep_old_cpu["checks"]["cpu_isa_flags"]["missing_libndk_arm32_flags"],
                ["ssse3", "sse4_1", "sse4_2", "popcnt", "movbe"],
            )

            # AMD Zen 3+ (cpu_family >= 25) fast BMI2 note + missing movbe note
            amd_zen3 = tmp_path / "cpuinfo_zen3"
            amd_zen3.write_text(
                "processor\t: 0\n"
                "vendor_id\t: AuthenticAMD\n"
                "cpu family\t: 25\n"
                "model name\t: AMD Ryzen 5 5600X\n"
                "flags\t\t: fpu ssse3 sse4_1 sse4_2 popcnt bmi1 bmi2 avx2 hypervisor\n",
                encoding="utf-8",
            )
            rep_zen3 = hw_mod.collect(
                timeout=2.0,
                cpuinfo_path=str(amd_zen3),
                filesystems_path=str(filesystems),
                binfmt_dir_path=str(binfmt_dir),
                which_fn=lambda name: "/usr/bin/waydroid" if name == "waydroid" else None,
            )
            self.assertTrue(rep_zen3["checks"]["cpu_isa_flags"]["arm_bridge_isa_ready"])
            self.assertFalse(rep_zen3["checks"]["cpu_isa_flags"]["libndk_arm32_isa_ready"])
            self.assertTrue(rep_zen3["checks"]["cpu_isa_flags"]["teto_fast_bmi2"])
            self.assertTrue(rep_zen3["checks"]["cpu_hypervisor"])
            self.assertTrue(any("movbe" in n for n in rep_zen3["notes"]))
            self.assertTrue(any("Zen 3+" in n for n in rep_zen3["notes"]))

            # Stability runner movbe check for ARM32 libndk + inspect_host_cpu()
            ok_health = _healthy_runtime_health()
            sigill_log = "F libc    : Fatal signal 4 (SIGILL), code 2 in tid 1234 (com.test.app)"
            rc_movbe = runner_mod.classify_crash_root_cause(
                "armeabi-v7a",
                ok_health,
                sigill_log,
                package="com.test.app",
                host_cpu_flags=["ssse3", "sse4_1", "sse4_2", "popcnt"],
            )
            assert rc_movbe is not None
            self.assertEqual(rc_movbe["category"], "bridge_crash_during_translation")
            self.assertIn("movbe", rc_movbe["reason"])
            cpu_insp = runner_mod.inspect_host_cpu(str(amd_zen3))
            self.assertEqual(cpu_insp["cpu_family"], 25)
            self.assertTrue(cpu_insp["teto_fast_bmi2"])
            self.assertFalse(cpu_insp["libndk_arm32_isa_ready"])

    def test_activity_render_rejects_foreign_focused_window_and_settle_check(self) -> None:
        # Foreign app holds focus while target appears only in background display dump -> FAIL
        fake_bg_focus = FakeAdb(
            window_out=(
                "mCurrentFocus=Window{999 u0 com.android.launcher3/.Launcher}\n"
                "mFocusedApp=ActivityRecord{999 u0 com.android.launcher3/.Launcher}\n"
                "TaskRecord{123 com.test.app}"
            ),
        )
        rep = runner_mod.run_suite(
            arm64_package="com.test.app",
            runner=fake_bg_focus,
            adb_path_resolver=lambda _: "/usr/bin/adb",
        )
        render_row = [r for r in rep["results"] if r["abi"] == "arm64-v8a" and r["row_id"] == "activity_render"][0]
        self.assertEqual(render_row["status"], "FAIL")

        # Settle check captures async monkey startup (first pidof empty, second pidof alive)
        pid_replies = iter(["", "5555", "5555", "5555", "5555", "5555", "5555", "5555", "5555", "5555", "5555", "5555", "5555", "5555"])

        class AsyncFakeAdb(FakeAdb):
            def __call__(self, argv: Sequence[str], timeout: float) -> Tuple[int, str, str, bool]:
                if "pidof" in argv:
                    self.calls.append(list(argv))
                    nxt = next(pid_replies, "5555")
                    return (0, nxt + "\n", "", False) if nxt else (1, "", "", False)
                return super().__call__(argv, timeout)

        fake_async = AsyncFakeAdb(
            cpu_line="5555 u0_a100 20 0 1G 120M 80M S 3.0 1.0 0:01.00 com.test.app",
        )
        rep_async = runner_mod.run_suite(
            arm64_package="com.test.app",
            settle_seconds=0.01,
            runner=fake_async,
            adb_path_resolver=lambda _: "/usr/bin/adb",
        )
        cold_row = [r for r in rep_async["results"] if r["abi"] == "arm64-v8a" and r["row_id"] == "cold_launch"][0]
        self.assertEqual(cold_row["status"], "PASS")
        self.assertEqual(cold_row["metrics"]["pid"], "5555")

    def test_mai_arm_test_bash_syntax_and_help(self) -> None:
        cli_path = ROOT / "os" / "arch-base" / "profiles" / "desktop" / "airootfs" / "usr" / "local" / "bin" / "mai-arm-test"
        res_syntax = subprocess.run(["bash", "-n", str(cli_path)], capture_output=True, text=True, check=False)
        self.assertEqual(res_syntax.returncode, 0, res_syntax.stderr)
        res_help = subprocess.run(["bash", str(cli_path), "--help"], capture_output=True, text=True, check=False)
        self.assertEqual(res_help.returncode, 0, res_help.stderr)
        self.assertIn("--transport", res_help.stdout)
        self.assertIn("--soak-seconds", res_help.stdout)
        self.assertIn("--text-out", res_help.stdout)

    def test_dollar_component_is_shell_quoted_for_adb_and_reports_split_arm32_arm64(self) -> None:
        fake_adb = FakeAdb()
        report = runner_mod.run_suite(
            arm32_package="com.test.app",
            arm32_component="com.test.app/com.test.app.Outer$Inner",
            arm64_package="com.test.app64",
            arm64_component="com.test.app64/.MainActivity",
            runner=fake_adb,
            adb_path_resolver=lambda _: "/usr/bin/adb",
        )
        # 1. Verify `$` component was shlex-quoted cleanly for adb shell -c
        am_calls = [c for c in fake_adb.calls if c[:3] == ["/usr/bin/adb", "shell", "am"] and "start" in c]
        self.assertTrue(any("'com.test.app/com.test.app.Outer$Inner'" in c for c in am_calls), am_calls)
        self.assertTrue(any("com.test.app64/.MainActivity" in c for c in am_calls), am_calls)

        # 2. Verify dedicated arm32_report and arm64_report top-level sections + text formatter
        self.assertEqual(report["arm32_report"]["abi"], "armeabi-v7a")
        self.assertEqual(report["arm32_report"]["target_package"], "com.test.app")
        self.assertEqual(len(report["arm32_report"]["results"]), len(runner_mod.MATRIX_ROWS))
        self.assertEqual(report["arm64_report"]["abi"], "arm64-v8a")
        self.assertEqual(report["arm64_report"]["target_package"], "com.test.app64")
        self.assertEqual(len(report["arm64_report"]["results"]), len(runner_mod.MATRIX_ROWS))

        # 3. Waydroid-shell direct execvp keeps `$` unquoted without extra wrapping quotes
        fake_wd = FakeAdb(adb_connected=False)
        runner_mod.run_suite(
            arm32_package="com.test.app",
            arm32_component="com.test.app/com.test.app.Outer$Inner",
            runner=fake_wd,
            adb_path_resolver=lambda name: "/usr/bin/waydroid" if name == "waydroid" else None,
            transport="waydroid-shell",
        )
        wd_am = [c for c in fake_wd.calls if c[:3] == ["/usr/bin/waydroid", "shell", "--"] and "start" in c]
        self.assertTrue(any("com.test.app/com.test.app.Outer$Inner" in c for c in wd_am), wd_am)

        txt = runner_mod.format_text_report(report)
        self.assertIn("ARM32 (armeabi-v7a)", txt)
        self.assertIn("ARM64 (arm64-v8a)", txt)

    def test_classify_crash_root_cause_respects_bridge_exec64_enabled_false(self) -> None:
        # Regression test: omitting bridge_exec64_enabled previously caused _abi_exec_enabled
        # to fall back to bridge_exec_enabled=True when vendor_bridge_exec64_enabled=None.
        health = runner_mod.RuntimeHealth(
            adb_available=True,
            device_connected=True,
            boot_completed=True,
            abilist=["x86_64", "x86", "arm64-v8a", "armeabi-v7a", "armeabi"],
            native_bridge_prop="libndk_translation.so",
            libndk_present=True,
            supports_arm32=True,
            supports_arm64=True,
            errors=[],
            libndk_arm32_present=True,
            libndk_arm64_present=True,
            bridge_exec_enabled=True,
            bridge_exec64_enabled=False,
            vendor_bridge_exec_enabled=True,
            vendor_bridge_exec64_enabled=None,
            bridge_ready_arm32=True,
            bridge_ready_arm64=False,
        )
        rc = runner_mod.classify_crash_root_cause("arm64-v8a", health, "")
        assert rc is not None
        self.assertEqual(rc["category"], "no_bridge")
        self.assertIn("exec64=False", rc["evidence"])

    def test_jni_crash_patterns_linker_namespace_elf_mismatch_and_teto_health(self) -> None:
        ok_health = _healthy_runtime_health()

        # Harmless CheckJNI boot banner must NOT trigger false positive
        benign_log = "I art     : Late-enabling -Xcheck:jni\nD art     : CheckJNI is ON\n"
        self.assertEqual(runner_mod.detect_jni_errors(benign_log, package="com.test.app"), [])

        # Real JNI errors scoped to package/PID
        jni_log = "\n".join([
            "12-24 10:00:01.000  1234  1234 F art     : JNI DETECTED ERROR IN APPLICATION: jni GetStringUTFChars called with pending exception",
            "12-24 10:00:01.001  1234  1234 F art     : CheckJNI: aborting due to invalid jclass",
            "12-24 10:00:01.002  1234  1234 E art     : PendingException: java.lang.NoSuchMethodError",
            "12-24 10:00:01.003  1234  1234 E art     : RegisterNatives failed for 'com.test.app.NativeBridge'; aborting",
            "12-24 10:00:01.004  9999  9999 F art     : JNI DETECTED ERROR IN APPLICATION: in com.other.app",
        ])
        hits = runner_mod.detect_jni_errors(jni_log, package="com.test.app", pids=["1234"])
        self.assertEqual(len(hits), 4)

        # Full runner catches JNI DETECTED ERROR IN APPLICATION without Fatal signal in native_crash_check
        fake_jni = FakeAdb(
            logcat=(
                "12-24 10:00:01.000  1234  1234 F art     : JNI DETECTED ERROR IN APPLICATION: "
                "bad jobject (com.test.app)\n"
            ),
        )
        rep_jni = runner_mod.run_suite(
            arm64_package="com.test.app",
            runner=fake_jni,
            adb_path_resolver=lambda _: "/usr/bin/adb",
        )
        arm64_rows = {r["row_id"]: r for r in rep_jni["arm64_report"]["results"]}
        self.assertEqual(arm64_rows["native_crash_check"]["status"], "CRASH")
        self.assertEqual(rep_jni["arm64_report"]["root_cause"]["category"], "app_specific_crash")

        # Linker namespace / RegisterNatives / wrong ELF class / nbpoke root causes
        rc_elf = runner_mod.classify_crash_root_cause(
            "arm64-v8a", ok_health, 'E linker  : dlopen failed: "/data/app/libx.so" wrong ELF class: ELFCLASS32'
        )
        assert rc_elf is not None
        self.assertEqual(rc_elf["category"], "abi_unsupported")

        rc_ns = runner_mod.classify_crash_root_cause(
            "arm64-v8a", ok_health, 'E linker  : library "libfoo.so" is not permitted for the namespace "sphal"'
        )
        assert rc_ns is not None
        self.assertEqual(rc_ns["category"], "linker_error")

        rc_nbpoke = runner_mod.classify_crash_root_cause(
            "arm64-v8a", ok_health, "E nbpoke  : error: failed to locate RegisterNatives in ART JNI table"
        )
        assert rc_nbpoke is not None
        self.assertEqual(rc_nbpoke["category"], "bridge_failed_to_load")

        # Teto runtime health (ARM64-only, exec=0/exec64=0, libberberis_arm64.so present)
        fake_teto = FakeAdb(
            abilist="x86_64,arm64-v8a,x86",
            nb_prop="libberberis_arm64.so",
            bridge_exec="0",
            bridge_exec64="0",
            vendor_exec="",
            vendor_exec64="",
            isa_arm="",
            libndk_arm32=False,
            libndk_arm64=False,
            libberberis_arm64=True,
            binfmt_entries={"arm_exe": False, "arm_dyn": False, "arm64_exe": False, "arm64_dyn": False},
        )
        rep_teto = runner_mod.run_suite(
            arm32_package="com.test.app",
            arm64_package="com.test.app",
            runner=fake_teto,
            adb_path_resolver=lambda _: "/usr/bin/adb",
        )
        self.assertFalse(rep_teto["runtime_health"]["bridge_ready_arm32"])
        self.assertTrue(rep_teto["runtime_health"]["bridge_ready_arm64"])
        self.assertEqual(rep_teto["summary"]["by_abi"]["armeabi-v7a"]["BRIDGE_UNAVAILABLE"], 12)
        self.assertEqual(rep_teto["summary"]["by_abi"]["arm64-v8a"]["PASS"], 11)

        # Normal Teto startup + Vulkan 1.4 stub logs must NOT trigger CRASH or hijack app_specific_crash
        teto_healthy_logs = "\n".join([
            "I nbpoke  : shim ready, Teto version 8",
            "I nbpoke  : initialize called",
            "I berberis: Initialized Berberis (aarch64)",
            "I nbpoke  : JNI table found ...",
            "I nbpoke  : patched table count: 3",
            "I nbpoke  : RegisterNatives hook installed",
            "W nbpoke  : Vulkan 1.4 entry point vkCmdBindDescriptorSets2 is not available on this host",
            "nbpoke  : Vulkan 1.4 entry point vkCmdSetRenderingAttachmentLocations is not available on this host",
        ])
        self.assertEqual(runner_mod.detect_native_bridge_errors(teto_healthy_logs), [])
        fake_teto_healthy = FakeAdb(
            abilist="x86_64,arm64-v8a,x86",
            nb_prop="libberberis_arm64.so",
            bridge_exec="0",
            bridge_exec64="0",
            vendor_exec="",
            vendor_exec64="",
            isa_arm="",
            libndk_arm32=False,
            libndk_arm64=False,
            libberberis_arm64=True,
            logcat=teto_healthy_logs,
        )
        rep_teto_ok = runner_mod.run_suite(
            arm64_package="com.test.app",
            runner=fake_teto_healthy,
            adb_path_resolver=lambda _: "/usr/bin/adb",
        )
        arm64_ok_rows = {r["row_id"]: r["status"] for r in rep_teto_ok["arm64_report"]["results"]}
        self.assertEqual(arm64_ok_rows["native_bridge_load_check"], "PASS")
        self.assertIsNone(rep_teto_ok["arm64_report"]["root_cause"])

        # App Java crash alongside healthy Teto logs must classify as app_specific_crash, NOT bridge crash
        app_crash_plus_teto_ok = "\n".join([
            teto_healthy_logs,
            "E AndroidRuntime: FATAL EXCEPTION: main",
            "E AndroidRuntime: Process: com.test.app, PID: 1234",
            "E AndroidRuntime: java.lang.NullPointerException: app bug",
        ])
        rc_app_only = runner_mod.classify_crash_root_cause(
            "arm64-v8a", ok_health, app_crash_plus_teto_ok, package="com.test.app"
        )
        assert rc_app_only is not None
        self.assertEqual(rc_app_only["category"], "app_specific_crash")

        # Genuine [EF] berberis / nbpoke : error crash lines MUST classify as bridge_crash_during_translation
        for genuine_crash in (
            "E berberis: failed to translate ARM64 instruction",
            "F/berberis: aborting inside translation cache",
            "E nbpoke  : error: guest trampoline SIGSEGV",
        ):
            self.assertEqual(len(runner_mod.detect_native_bridge_errors(genuine_crash)), 1, genuine_crash)
            rc_teto_crash = runner_mod.classify_crash_root_cause(
                "arm64-v8a", ok_health, genuine_crash, package="com.test.app"
            )
            assert rc_teto_crash is not None
            self.assertEqual(rc_teto_crash["category"], "bridge_crash_during_translation", genuine_crash)

    def test_binfmt_misc_entries_tombstone_and_dmesg_seccomp_diagnostics(self) -> None:
        # 1. Crash triggers automatic tombstone + dmesg seccomp read-only diagnostics
        tomb_body = (
            "*** *** *** *** *** *** *** ***\n"
            "pid: 1234, tid: 1234, name: main  >>> com.test.app <<<\n"
            "signal 31 (SIGSYS), code 1 (SYS_SECCOMP)\n"
        )
        fake_crash = FakeAdb(
            binfmt_entries={"arm_exe": True, "arm_dyn": True, "arm64_exe": True, "arm64_dyn": True},
            logcat="12-24 10:00:02.000  1234  1234 F libc    : Fatal signal 31 (SIGSYS), code 1 in tid 1234 (com.test.app)\n",
            tombstones={"tombstone_02.pb": "binary", "tombstone_01": tomb_body},
            dmesg_out="[123.45] audit: type=1326 audit(1:2): auid=0 pid=1234 sig=31 syscall=278 seccomp\n",
            dmesg_rc=0,
        )
        rep = runner_mod.run_suite(
            arm64_package="com.test.app",
            runner=fake_crash,
            adb_path_resolver=lambda _: "/usr/bin/adb",
        )
        self.assertEqual(
            rep["runtime_health"]["binfmt_misc_entries"],
            {"arm_exe": True, "arm_dyn": True, "arm64_exe": True, "arm64_dyn": True},
        )
        diag = rep["arm64_report"]["crash_diagnostics"]
        self.assertEqual(diag["tombstone_status"], "matched")
        self.assertEqual(diag["matched_tombstone"], "tombstone_01")
        self.assertIn("SYS_SECCOMP", diag["tombstone_tail"])
        self.assertEqual(diag["seccomp_dmesg_status"], "ok")
        self.assertEqual(len(diag["seccomp_dmesg"]), 1)

        # 2. dmesg permission denied falls back gracefully when --collect-crash-artifacts is used
        fake_eperm = FakeAdb(
            dmesg_out="dmesg: read kernel buffer failed: Permission denied",
            dmesg_rc=1,
        )
        rep_perm = runner_mod.run_suite(
            arm64_package="com.test.app",
            runner=fake_eperm,
            adb_path_resolver=lambda _: "/usr/bin/adb",
            collect_crash_artifacts=True,
        )
        self.assertEqual(rep_perm["overall_status"], "PARTIAL")
        diag_perm = rep_perm["arm64_report"]["crash_diagnostics"]
        self.assertEqual(diag_perm["seccomp_dmesg_status"], "permission_denied")

    def test_mark_waydroid_configure_syncs_multi_windows_without_clobbering_native_bridge(self) -> None:
        configure_bin = (
            ROOT / "os" / "arch-base" / "profiles" / "desktop" / "airootfs"
            / "usr" / "local" / "bin" / "mark-waydroid-configure"
        )
        with tempfile.TemporaryDirectory() as tmp:
            work = Path(tmp)
            dri = work / "dri"
            sys_drm = work / "sys-drm"
            wd = work / "waydroid"
            dri.mkdir()
            sys_drm.mkdir()
            wd.mkdir()
            (wd / "waydroid.cfg").write_text(
                "[waydroid]\nmount_overlays = True\n\n"
                "[properties]\nro.dalvik.vm.native.bridge = libndk_translation.so\n"
                "ndk_translation.mode = light-translate-or-interpret\n",
                encoding="utf-8",
            )
            (wd / "waydroid_base.prop").write_text(
                "ro.build.version.release=13\n"
                "ro.dalvik.vm.native.bridge=libndk_translation.so\n"
                "ndk_translation.mode=light-translate-or-interpret\n",
                encoding="utf-8",
            )
            proc = subprocess.run(
                [
                    "bash", str(configure_bin), "--apply",
                    "--waydroid-dir", str(wd),
                    "--dri-dir", str(dri),
                    "--sys-drm-dir", str(sys_drm),
                ],
                capture_output=True,
                text=True,
                check=False,
            )
            self.assertEqual(proc.returncode, 0, proc.stderr)
            cfg_txt = (wd / "waydroid.cfg").read_text(encoding="utf-8")
            base_txt = (wd / "waydroid_base.prop").read_text(encoding="utf-8")
            self.assertIn("persist.waydroid.multi_windows = true", cfg_txt)
            self.assertIn("persist.waydroid.multi_windows=true", base_txt)
            self.assertIn("ro.dalvik.vm.native.bridge = libndk_translation.so", cfg_txt)
            self.assertIn("ro.dalvik.vm.native.bridge=libndk_translation.so", base_txt)
            self.assertIn("ndk_translation.mode=light-translate-or-interpret", base_txt)

    def test_brokerd_allowlist_includes_berberis_and_odm_abilist_props(self) -> None:
        brokerd_path = (
            ROOT / "os" / "arch-base" / "profiles" / "desktop" / "airootfs"
            / "usr" / "local" / "libexec" / "mark-waydroid-brokerd"
        )
        loader = importlib.machinery.SourceFileLoader("mark_waydroid_brokerd", str(brokerd_path))
        spec = importlib.util.spec_from_loader("mark_waydroid_brokerd", loader)
        assert spec and spec.loader
        broker_mod = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(broker_mod)
        for prop in (
            "ro.berberis.flags",
            "ro.odm.product.cpu.abilist",
            "ro.odm.product.cpu.abilist32",
            "ro.odm.product.cpu.abilist64",
        ):
            self.assertIn(prop, broker_mod.ALLOWED_PROPS)


if __name__ == "__main__":
    unittest.main()
