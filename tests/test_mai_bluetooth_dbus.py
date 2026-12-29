"""Integration tests for android/mai-bluetooth-bridge (real dbus-daemon + mock gdbus).

Verifies:
1. Rust unit tests pass via `rustc --edition=2024 --test` on `src/lib.rs`.
2. Binary `--health` against a real isolated `dbus-daemon --session` (via
   DBUS_SYSTEM_BUS_ADDRESS) reports dbus_reachable=True, bluez_owned=False, exit 3.
3. Real BlueZ 5.88 GVariant parsing traps (ManufacturerData uint16 keys,
   AdvertisingData byte keys, GLib b'...' byte strings with spaces/}/</octal,
   UTF-8 device aliases like Karl’s AirPods Pro, @a{sv} {}, @as [], (),
   GattDescriptor1, Bonded/Trusted/ServicesResolved).
4. > 64 KiB stdout pipe-deadlock regression test.
5. End-to-end CLI (`--health`, `--status`, `--list-devices`, `--list-bonded`,
   `--discover`, `--transport`, `--bluetoothctl-bin`, `--gatt`, `--ipc-stdio`,
   `--deny-host-access`) and strict exit-2 CLI argument validation.
6. Discovery cleanup (StopDiscovery always runs even if list_devices fails),
   ephemeral BlueZ StopDiscovery tolerance, BLE unpaired connect vs Classic
   unpaired rejection, AlreadyExists/AlreadyConnected idempotency, transient BLE
   disconnect purge fallback, read-only retry policy, and accurate D-Bus error mapping.
7. Security hardening: oversized IPC line OOM DoS protection, sanitized guest
   JSON errors (no raw stderr or host paths leaked), duplicate JSON key and
   trailing comma rejection, expanded UNRESTRICTED_HOST_DBUS_FORBIDDEN ops, and
   host-side policy enforcement (`--deny-host-access`).
8. `mai-bluetooth-test` fail-closed behavior when `mai-bluetooth-bridge` is missing.
"""

from __future__ import annotations

import importlib.machinery
import importlib.util
import json
import os
import shutil
import socket
import stat
import subprocess
import sys
import tempfile
import textwrap
import time
import unittest
from pathlib import Path
from unittest import mock

ROOT = Path(__file__).resolve().parents[1]
CRATE_DIR = ROOT / "android" / "mai-bluetooth-bridge"
RUSTC = ROOT / "builds" / "toolchains" / "rust-1.89.0" / "bin" / "rustc"
MAI_BLUETOOTH_TEST = (
    ROOT
    / "os"
    / "arch-base"
    / "profiles"
    / "desktop"
    / "airootfs"
    / "usr"
    / "local"
    / "bin"
    / "mai-bluetooth-test"
)

SAMPLE_MANAGED_OBJECTS = (
    "({objectpath '/org/bluez': {'org.bluez.AgentManager1': {}}, "
    "'/org/bluez/hci0': {'org.bluez.Adapter1': {'Address': <'AA:BB:CC:DD:EE:FF'>, "
    "'Powered': <true>, 'Discovering': <false>, 'Class': <uint32 0x7c010c>, "
    "'Roles': <['central', 'peripheral']>}, "
    "'org.bluez.GattManager1': {}, 'org.bluez.LEAdvertisingManager1': {}}, "
    "'/org/bluez/hci0/dev_11_22_33_44_55_66': {'org.bluez.Device1': "
    "{'Address': <'11:22:33:44:55:66'>, 'Alias': <'WH-1000XM5'>, 'Class': <uint32 0x240404>, "
    "'Paired': <false>, 'Bonded': <false>, 'Trusted': <false>, 'ServicesResolved': <false>, "
    "'Connected': <false>, 'RSSI': <int16 -52>, "
    "'UUIDs': <['0000110b-0000-1000-8000-00805f9b34fb']>}}, "
    "'/org/bluez/hci0/dev_22_33_44_55_66_77': {'org.bluez.Device1': "
    "{'Address': <'22:33:44:55:66:77'>, 'Name': <'HR Sensor'>, 'AddressType': <'random'>, "
    "'Paired': <false>, 'Bonded': <false>, 'Trusted': <false>, 'ServicesResolved': <true>, "
    "'Connected': <false>, 'RSSI': <int16 -67>, "
    "'UUIDs': <['0000180d-0000-1000-8000-00805f9b34fb']>}}, "
    "'/org/bluez/hci0/dev_22_33_44_55_66_77/service0001': {'org.bluez.GattService1': "
    "{'UUID': <'0000180d-0000-1000-8000-00805f9b34fb'>, 'Primary': <true>, "
    "'Device': <objectpath '/org/bluez/hci0/dev_22_33_44_55_66_77'>}}, "
    "'/org/bluez/hci0/dev_22_33_44_55_66_77/service0001/char0002': "
    "{'org.bluez.GattCharacteristic1': {'UUID': <'00002a37-0000-1000-8000-00805f9b34fb'>, "
    "'Service': <objectpath '/org/bluez/hci0/dev_22_33_44_55_66_77/service0001'>, "
    "'Flags': <['notify', 'read']>}}, "
    "'/org/bluez/hci0/dev_22_33_44_55_66_77/service0001/char0002/desc0003': "
    "{'org.bluez.GattDescriptor1': {'UUID': <'00002902-0000-1000-8000-00805f9b34fb'>, "
    "'Characteristic': <objectpath '/org/bluez/hci0/dev_22_33_44_55_66_77/service0001/char0002'>}}},)"
)


def _make_exec(path: Path, content: str) -> None:
    path.write_text(content, encoding="utf-8")
    os.chmod(path, stat.S_IRWXU | stat.S_IRGRP | stat.S_IXGRP | stat.S_IROTH | stat.S_IXOTH)


def _write_fake_gdbus(
    dest: Path,
    log_file: Path,
    state_file: Path,
    *,
    sleep_secs: float = 0.0,
    payload: str = SAMPLE_MANAGED_OBJECTS,
    stop_no_discovery: bool = False,
    fail_get_objects_on_call: int = 0,
    custom_error: dict[str, str] | None = None,
    purge_ble_on_disconnect: bool = False,
) -> None:
    custom_error = custom_error or {}
    script = textwrap.dedent(
        f"""\
        #!/usr/bin/env python3
        import json, pathlib, sys, time

        args = sys.argv[1:]
        log_path = pathlib.Path({str(log_file)!r})
        state_path = pathlib.Path({str(state_file)!r})
        with log_path.open("a", encoding="utf-8") as fh:
            fh.write(json.dumps(args) + "\\n")

        if {sleep_secs!r} > 0:
            time.sleep({sleep_secs!r})

        state = json.loads(state_path.read_text(encoding="utf-8"))
        method = args[args.index("--method") + 1] if "--method" in args else ""
        obj = args[args.index("--object-path") + 1] if "--object-path" in args else ""
        custom_errors = {custom_error!r}

        if method in custom_errors:
            sys.stderr.write(custom_errors[method] + "\\n")
            raise SystemExit(1)

        if method == "org.freedesktop.DBus.NameHasOwner":
            print("(true,)")
            raise SystemExit(0)
        if method == "org.freedesktop.DBus.ObjectManager.GetManagedObjects":
            count = state.get("get_objects_count", 0) + 1
            state["get_objects_count"] = count
            state_path.write_text(json.dumps(state), encoding="utf-8")
            if {fail_get_objects_on_call!r} and count == {fail_get_objects_on_call!r}:
                sys.stderr.write("Error: GDBus.Error:org.bluez.Error.Failed: simulated list failure\\n")
                raise SystemExit(1)
            out = {payload!r}
            if state.get("paired_11"):
                out = out.replace(
                    "'Alias': <'WH-1000XM5'>, 'Class': <uint32 0x240404>, 'Paired': <false>, 'Bonded': <false>",
                    "'Alias': <'WH-1000XM5'>, 'Class': <uint32 0x240404>, 'Paired': <true>, 'Bonded': <true>",
                )
            if state.get("connected_11"):
                out = out.replace(
                    "'Paired': <true>, 'Bonded': <true>, 'Trusted': <false>, 'ServicesResolved': <false>, 'Connected': <false>",
                    "'Paired': <true>, 'Bonded': <true>, 'Trusted': <false>, 'ServicesResolved': <false>, 'Connected': <true>",
                )
            if state.get("connected_22"):
                out = out.replace(
                    "'Name': <'HR Sensor'>, 'AddressType': <'random'>, 'Paired': <false>, 'Bonded': <false>, 'Trusted': <false>, 'ServicesResolved': <true>, 'Connected': <false>",
                    "'Name': <'HR Sensor'>, 'AddressType': <'random'>, 'Paired': <false>, 'Bonded': <false>, 'Trusted': <false>, 'ServicesResolved': <true>, 'Connected': <true>",
                )
            if state.get("purged_22"):
                marker = "'/org/bluez/hci0/dev_22_33_44_55_66_77': "
                idx = out.find(marker)
                if idx != -1:
                    end_idx = out.find("'/org/bluez/hci0/dev_22_33_44_55_66_77/service0001':", idx)
                    if end_idx != -1:
                        out = out[:idx] + out[end_idx:]
            if state.get("removed_11"):
                marker = "'/org/bluez/hci0/dev_11_22_33_44_55_66': "
                idx = out.find(marker)
                if idx != -1:
                    end_idx = out.find("'/org/bluez/hci0/dev_22_33_44_55_66_77':", idx)
                    if end_idx != -1:
                        out = out[:idx] + out[end_idx:]
            print(out)
            raise SystemExit(0)
        if method in ("org.bluez.Adapter1.StartDiscovery", "org.bluez.Adapter1.SetDiscoveryFilter"):
            print("()")
            raise SystemExit(0)
        if method == "org.bluez.Adapter1.StopDiscovery":
            if {stop_no_discovery!r}:
                sys.stderr.write("Error: GDBus.Error:org.bluez.Error.Failed: No discovery started\\n")
                raise SystemExit(1)
            print("()")
            raise SystemExit(0)
        if method == "org.bluez.Device1.Pair" and obj.endswith("dev_11_22_33_44_55_66"):
            if state.get("paired_11"):
                sys.stderr.write("Error: GDBus.Error:org.bluez.Error.AlreadyExists: Already Exists\\n")
                raise SystemExit(1)
            state["paired_11"] = True
            state_path.write_text(json.dumps(state), encoding="utf-8")
            print("()")
            raise SystemExit(0)
        if method == "org.bluez.Device1.Connect" and obj.endswith("dev_11_22_33_44_55_66"):
            if state.get("connected_11"):
                sys.stderr.write("Error: GDBus.Error:org.bluez.Error.AlreadyConnected: Already Connected\\n")
                raise SystemExit(1)
            state["connected_11"] = True
            state_path.write_text(json.dumps(state), encoding="utf-8")
            print("()")
            raise SystemExit(0)
        if method == "org.bluez.Device1.Connect" and obj.endswith("dev_22_33_44_55_66_77"):
            state["connected_22"] = True
            state_path.write_text(json.dumps(state), encoding="utf-8")
            print("()")
            raise SystemExit(0)
        if method == "org.bluez.Device1.Disconnect" and obj.endswith("dev_11_22_33_44_55_66"):
            state["connected_11"] = False
            state_path.write_text(json.dumps(state), encoding="utf-8")
            print("()")
            raise SystemExit(0)
        if method == "org.bluez.Device1.Disconnect" and obj.endswith("dev_22_33_44_55_66_77"):
            state["connected_22"] = False
            if {purge_ble_on_disconnect!r}:
                state["purged_22"] = True
            state_path.write_text(json.dumps(state), encoding="utf-8")
            print("()")
            raise SystemExit(0)
        if method == "org.bluez.Device1.CancelPairing":
            print("()")
            raise SystemExit(0)
        if method == "org.bluez.Adapter1.RemoveDevice":
            state["removed_11"] = True
            state_path.write_text(json.dumps(state), encoding="utf-8")
            print("()")
            raise SystemExit(0)

        sys.stderr.write(f"Error: unexpected gdbus call: {{args}}\\n")
        raise SystemExit(1)
        """
    )
    _make_exec(dest, script)


def _load_mai_bluetooth_test_module():
    loader = importlib.machinery.SourceFileLoader("mai_bluetooth_test_mod", str(MAI_BLUETOOTH_TEST))
    spec = importlib.util.spec_from_loader(loader.name, loader)
    assert spec is not None
    mod = importlib.util.module_from_spec(spec)
    loader.exec_module(mod)
    return mod


class MaiBluetoothDbusTests(unittest.TestCase):
    tmp_dir: tempfile.TemporaryDirectory[str]
    lib_rlib: Path
    bin_path: Path

    @classmethod
    def setUpClass(cls) -> None:
        if not RUSTC.is_file():
            raise unittest.SkipTest(f"Bundled rustc missing at {RUSTC}")
        cls.tmp_dir = tempfile.TemporaryDirectory(prefix="mai-bt-test-")
        tmp = Path(cls.tmp_dir.name)
        cls.lib_rlib = tmp / "libmai_bluetooth_bridge.rlib"
        cls.bin_path = tmp / "mai-bluetooth-bridge"
        subprocess.run(
            [
                str(RUSTC),
                "--edition=2024",
                "--crate-type=lib",
                "--crate-name=mai_bluetooth_bridge",
                str(CRATE_DIR / "src" / "lib.rs"),
                "-o",
                str(cls.lib_rlib),
            ],
            check=True,
            timeout=30,
        )
        subprocess.run(
            [
                str(RUSTC),
                "--edition=2024",
                "--crate-name=mai_bluetooth_bridge_cli",
                str(CRATE_DIR / "src" / "main.rs"),
                "--extern",
                f"mai_bluetooth_bridge={cls.lib_rlib}",
                "-o",
                str(cls.bin_path),
            ],
            check=True,
            timeout=30,
        )

    @classmethod
    def tearDownClass(cls) -> None:
        cls.tmp_dir.cleanup()

    def test_rust_unit_tests_pass(self) -> None:
        with tempfile.TemporaryDirectory(prefix="mai-bt-unit-") as udir:
            unit_bin = Path(udir) / "mai_bt_unit_test"
            subprocess.run(
                [
                    str(RUSTC),
                    "--edition=2024",
                    "--test",
                    str(CRATE_DIR / "src" / "lib.rs"),
                    "-o",
                    str(unit_bin),
                ],
                check=True,
                timeout=30,
            )
            res = subprocess.run(
                [str(unit_bin)],
                capture_output=True,
                text=True,
                timeout=30,
                check=False,
            )
            self.assertEqual(res.returncode, 0, res.stdout + res.stderr)
            self.assertIn("test result: ok.", res.stdout)

    def test_real_dbus_daemon_reports_bluez_unowned_without_false_pass(self) -> None:
        dbus_daemon = shutil.which("dbus-daemon")
        gdbus = shutil.which("gdbus")
        if not dbus_daemon or not gdbus:
            self.skipTest("dbus-daemon or gdbus unavailable")
        with tempfile.TemporaryDirectory(prefix="mai-dbus-bus-") as bdir:
            sock = Path(bdir) / "system_bus_socket"
            addr = f"unix:path={sock}"
            proc = subprocess.Popen(
                [dbus_daemon, "--session", f"--address={addr}", "--nofork"],
                stdout=subprocess.DEVNULL,
                stderr=subprocess.PIPE,
            )
            try:
                import time

                for _ in range(40):
                    if sock.exists():
                        break
                    time.sleep(0.05)
                self.assertTrue(sock.exists(), "dbus-daemon socket did not appear")
                env = dict(os.environ)
                env["DBUS_SYSTEM_BUS_ADDRESS"] = addr
                res = subprocess.run(
                    [str(self.bin_path), "--health", "--timeout-secs", "3"],
                    env=env,
                    capture_output=True,
                    text=True,
                    timeout=10,
                    check=False,
                )
                self.assertEqual(res.returncode, 3, res.stderr + res.stdout)
                health = json.loads(res.stdout)
                self.assertTrue(health["gdbus_available"])
                self.assertTrue(health["dbus_reachable"])
                self.assertFalse(health["bluez_owned"])
                self.assertFalse(health["adapter_present"])
            finally:
                proc.terminate()
                proc.wait(timeout=5)
                if proc.stderr is not None:
                    proc.stderr.close()

    def test_bluez_588_gvariant_traps_end_to_end(self) -> None:
        bluez_588_payload = (
            "({objectpath '/org/bluez': {'org.bluez.AgentManager1': {}}, "
            "'/org/bluez/hci0': {'org.bluez.Adapter1': {'Address': <'AA:BB:CC:DD:EE:FF'>, "
            "'Powered': <boolean true>, 'Discovering': <false>, 'Class': <uint32 0x7c010c>, "
            "'Roles': <['central', 'peripheral']>, 'ExperimentalFeatures': <@as []>, "
            "'EmptyMap': <@a{sv} {}>, 'EmptyTuple': <()>, 'Sig': <signature 'a{sv}'>, "
            "'Fd': <handle 0>, 'Maybe': <just string 'ready'>}, "
            "'org.bluez.GattManager1': {}, 'org.bluez.LEAdvertisingManager1': {}}, "
            "'/org/bluez/hci0/dev_33_44_55_66_77_88': {'org.bluez.Device1': {"
            "'Address': <'33:44:55:66:77:88'>, 'Alias': <'Karl\u2019s AirPods Pro'>, "
            "'AddressType': <'public'>, 'Appearance': <uint16 961>, "
            "'Paired': <true>, 'Bonded': <true>, 'Trusted': <true>, 'ServicesResolved': <true>, "
            "'Connected': <true>, 'RSSI': <int16 -49>, "
            "'ManufacturerData': <{uint16 76: <[byte 0x10, 0x05, 0x01]>}>, "
            "'AdvertisingData': <{byte 0x16: <b'\\001 }>' >}>, "
            "'UUIDs': <['0000180d-0000-1000-8000-00805f9b34fb']>}}, "
            "'/org/bluez/hci0/dev_33_44_55_66_77_88/service0001': {'org.bluez.GattService1': {"
            "'UUID': <'0000180d-0000-1000-8000-00805f9b34fb'>, 'Primary': <true>, "
            "'Device': <objectpath '/org/bluez/hci0/dev_33_44_55_66_77_88'>}}, "
            "'/org/bluez/hci0/dev_33_44_55_66_77_88/service0001/char0002': {'org.bluez.GattCharacteristic1': {"
            "'UUID': <'00002a37-0000-1000-8000-00805f9b34fb'>, "
            "'Service': <objectpath '/org/bluez/hci0/dev_33_44_55_66_77_88/service0001'>, "
            "'Flags': <['notify', 'read']>}}, "
            "'/org/bluez/hci0/dev_33_44_55_66_77_88/service0001/char0002/desc0003': {'org.bluez.GattDescriptor1': {"
            "'UUID': <'00002902-0000-1000-8000-00805f9b34fb'>, "
            "'Characteristic': <objectpath '/org/bluez/hci0/dev_33_44_55_66_77_88/service0001/char0002'>}}},)"
        )
        with tempfile.TemporaryDirectory(prefix="mai-bt-588-") as fdir:
            root = Path(fdir)
            fake_gdbus = root / "gdbus"
            log_file = root / "calls.jsonl"
            state_file = root / "state.json"
            state_file.write_text("{}", encoding="utf-8")
            _write_fake_gdbus(fake_gdbus, log_file, state_file, payload=bluez_588_payload)

            list_res = subprocess.run(
                [str(self.bin_path), "--list-devices", "--gdbus-bin", str(fake_gdbus)],
                capture_output=True,
                text=True,
                timeout=10,
                check=True,
            )
            devs = json.loads(list_res.stdout)
            self.assertEqual(len(devs), 1)
            dev = devs[0]
            self.assertEqual(dev["name"], "Karl\u2019s AirPods Pro")
            self.assertEqual(dev["transport"], "ble")
            self.assertTrue(dev["paired"])
            self.assertTrue(dev["bonded"])
            self.assertTrue(dev["trusted"])
            self.assertTrue(dev["services_resolved"])

            gatt_res = subprocess.run(
                [
                    str(self.bin_path),
                    "--gatt",
                    "33:44:55:66:77:88",
                    "--gdbus-bin",
                    str(fake_gdbus),
                ],
                capture_output=True,
                text=True,
                timeout=10,
                check=True,
            )
            svcs = json.loads(gatt_res.stdout)
            self.assertEqual(len(svcs), 1)
            descs = svcs[0]["characteristics"][0]["descriptors"]
            self.assertEqual(len(descs), 1)
            self.assertEqual(descs[0]["uuid"], "00002902-0000-1000-8000-00805f9b34fb")

    def test_large_stdout_over_64kib_does_not_deadlock(self) -> None:
        # Build > 128 KiB GetManagedObjects payload (well above Linux 64 KiB pipe capacity).
        entries = [
            "objectpath '/org/bluez': {'org.bluez.AgentManager1': {}}",
            "'/org/bluez/hci0': {'org.bluez.Adapter1': {'Address': <'AA:BB:CC:DD:EE:FF'>, "
            "'Powered': <true>, 'Discovering': <false>, 'Roles': <['central', 'peripheral']>}, "
            "'org.bluez.GattManager1': {}}",
        ]
        device_count = 320
        for idx in range(device_count):
            b4 = (idx >> 8) & 0xFF
            b5 = idx & 0xFF
            mac = f"DE:AD:BE:EF:{b4:02X}:{b5:02X}"
            path = f"/org/bluez/hci0/dev_DE_AD_BE_EF_{b4:02X}_{b5:02X}"
            pad = "X" * 240
            entries.append(
                f"'{path}': {{'org.bluez.Device1': {{'Address': <'{mac}'>, "
                f"'Alias': <'Beacon-{idx:03d}-{pad}'>, 'AddressType': <'random'>, "
                f"'Paired': <false>, 'Bonded': <false>, 'Trusted': <false>, "
                f"'ServicesResolved': <false>, 'Connected': <false>, 'RSSI': <int16 -65>, "
                f"'AdvertisingData': <{{byte 0x16: <b'\\001 }}>' >}}>}}}}"
            )
        big_payload = "({" + ", ".join(entries) + "},)"
        self.assertGreater(len(big_payload.encode("utf-8")), 100 * 1024)

        with tempfile.TemporaryDirectory(prefix="mai-bt-pipe-") as fdir:
            root = Path(fdir)
            fake_gdbus = root / "gdbus"
            log_file = root / "calls.jsonl"
            state_file = root / "state.json"
            state_file.write_text("{}", encoding="utf-8")
            _write_fake_gdbus(fake_gdbus, log_file, state_file, payload=big_payload)

            res = subprocess.run(
                [
                    str(self.bin_path),
                    "--list-devices",
                    "--gdbus-bin",
                    str(fake_gdbus),
                    "--timeout-secs",
                    "5",
                ],
                capture_output=True,
                text=True,
                timeout=10,
                check=False,
            )
            self.assertEqual(res.returncode, 0, res.stderr)
            devs = json.loads(res.stdout)
            self.assertEqual(len(devs), device_count)

    def test_cli_and_ipc_lifecycle_with_fake_gdbus(self) -> None:
        with tempfile.TemporaryDirectory(prefix="mai-fake-gdbus-") as fdir:
            root = Path(fdir)
            fake_gdbus = root / "gdbus"
            log_file = root / "calls.jsonl"
            state_file = root / "state.json"
            state_file.write_text("{}", encoding="utf-8")
            _write_fake_gdbus(
                fake_gdbus,
                log_file,
                state_file,
                purge_ble_on_disconnect=True,
            )

            # 1. --health
            h_res = subprocess.run(
                [str(self.bin_path), "--health", "--gdbus-bin", str(fake_gdbus)],
                capture_output=True,
                text=True,
                timeout=10,
                check=False,
            )
            self.assertEqual(h_res.returncode, 0, h_res.stdout + h_res.stderr)
            health = json.loads(h_res.stdout)
            self.assertTrue(health["adapter_powered"])
            self.assertTrue(health["agent_manager_available"])
            self.assertTrue(health["gatt_manager_available"])

            # 2. --discover --transport le calls SetDiscoveryFilter -> StartDiscovery -> StopDiscovery
            d_res = subprocess.run(
                [
                    str(self.bin_path),
                    "--discover",
                    "--transport",
                    "le",
                    "--gdbus-bin",
                    str(fake_gdbus),
                ],
                capture_output=True,
                text=True,
                timeout=10,
                check=True,
            )
            devs = json.loads(d_res.stdout)
            self.assertEqual(len(devs), 2)
            calls = [json.loads(line) for line in log_file.read_text(encoding="utf-8").splitlines()]
            methods = [c[c.index("--method") + 1] for c in calls if "--method" in c]
            self.assertIn("org.bluez.Adapter1.SetDiscoveryFilter", methods)
            self.assertIn("org.bluez.Adapter1.StartDiscovery", methods)
            self.assertIn("org.bluez.Adapter1.StopDiscovery", methods)
            self.assertLess(
                methods.index("org.bluez.Adapter1.SetDiscoveryFilter"),
                methods.index("org.bluez.Adapter1.StartDiscovery"),
            )
            self.assertLess(
                methods.index("org.bluez.Adapter1.StartDiscovery"),
                methods.index("org.bluez.Adapter1.StopDiscovery"),
            )

            # 3. --gatt returns service, characteristics, and descriptors
            g_res = subprocess.run(
                [str(self.bin_path), "--gatt", "22:33:44:55:66:77", "--gdbus-bin", str(fake_gdbus)],
                capture_output=True,
                text=True,
                timeout=10,
                check=True,
            )
            svcs = json.loads(g_res.stdout)
            self.assertEqual(len(svcs), 1)
            self.assertEqual(
                svcs[0]["characteristics"][0]["uuid"],
                "00002a37-0000-1000-8000-00805f9b34fb",
            )
            self.assertEqual(
                svcs[0]["characteristics"][0]["descriptors"][0]["uuid"],
                "00002902-0000-1000-8000-00805f9b34fb",
            )

            # 4. --ipc-stdio enforces dual auth, BLE vs Classic pairing, idempotency, purge fallback, lifecycle
            ipc_lines = [
                # 0: Classic unpaired connect -> rejected
                {"op": "connect", "address": "11:22:33:44:55:66", "host_authorized": True, "android_permissions": ["BLUETOOTH_CONNECT"]},
                # 1: BLE unpaired connect -> allowed!
                {"op": "connect", "address": "22:33:44:55:66:77", "host_authorized": True, "android_permissions": ["BLUETOOTH_CONNECT"]},
                # 2: BLE disconnect when transient BLE device is purged by BlueZ -> falls back cleanly
                {"op": "disconnect", "address": "22:33:44:55:66:77", "host_authorized": True, "android_permissions": ["BLUETOOTH_CONNECT"]},
                # 3: host_authorized=False -> HOST_POLICY_DENIED
                {"op": "pair", "address": "11:22:33:44:55:66", "host_authorized": False, "android_permissions": ["BLUETOOTH_CONNECT"]},
                # 4: MAC injection -> rejected without echoing ";id"
                {"op": "pair", "address": "11:22:33:44:55;id", "host_authorized": True, "android_permissions": ["BLUETOOTH_CONNECT"]},
                # 5: privileged host op -> blocked
                {"op": "raw_dbus_call", "host_authorized": True, "android_permissions": ["BLUETOOTH", "BLUETOOTH_SCAN", "BLUETOOTH_CONNECT", "ACCESS_FINE_LOCATION"]},
                # 6: pair Classic
                {"op": "pair", "address": "11:22:33:44:55:66", "host_authorized": True, "android_permissions": ["BLUETOOTH_CONNECT"]},
                # 7: pair Classic again -> AlreadyExists handled idempotently
                {"op": "pair", "address": "11:22:33:44:55:66", "host_authorized": True, "android_permissions": ["BLUETOOTH_CONNECT"]},
                # 8: list_bonded requires only BLUETOOTH_CONNECT (no scan/location)
                {"op": "list_bonded", "host_authorized": True, "android_permissions": ["BLUETOOTH_CONNECT"]},
                # 9: connect Classic
                {"op": "connect", "address": "11:22:33:44:55:66", "host_authorized": True, "android_permissions": ["BLUETOOTH_CONNECT"]},
                # 10: connect Classic again -> AlreadyConnected handled idempotently
                {"op": "connect", "address": "11:22:33:44:55:66", "host_authorized": True, "android_permissions": ["BLUETOOTH_CONNECT"]},
                # 11: disconnect Classic
                {"op": "disconnect", "address": "11:22:33:44:55:66", "host_authorized": True, "android_permissions": ["BLUETOOTH_CONNECT"]},
                # 12: cancel_pairing
                {"op": "cancel_pairing", "address": "11:22:33:44:55:66", "host_authorized": True, "android_permissions": ["BLUETOOTH_CONNECT"]},
                # 13: remove_device
                {"op": "remove_device", "address": "11:22:33:44:55:66", "host_authorized": True, "android_permissions": ["BLUETOOTH_CONNECT"]},
            ]
            ipc_res = subprocess.run(
                [str(self.bin_path), "--ipc-stdio", "--gdbus-bin", str(fake_gdbus)],
                input="\n".join(json.dumps(x) for x in ipc_lines) + "\n",
                capture_output=True,
                text=True,
                timeout=15,
                check=True,
            )
            resps = [json.loads(line) for line in ipc_res.stdout.splitlines() if line.strip()]
            self.assertEqual(len(resps), len(ipc_lines))

            # 0: Classic unpaired rejected
            self.assertFalse(resps[0]["ok"])
            self.assertEqual(resps[0]["code"], "PAIRING_REQUIRED")
            self.assertIn("must be paired", resps[0]["error"])

            # 1: BLE unpaired allowed
            self.assertTrue(resps[1]["ok"])
            self.assertEqual(resps[1]["data"]["state"], "connected")
            self.assertEqual(resps[1]["data"]["transport"], "ble")
            self.assertFalse(resps[1]["data"]["paired"])

            # 2: BLE disconnect purge fallback returns disconnected device
            self.assertTrue(resps[2]["ok"])
            self.assertEqual(resps[2]["data"]["address"], "22:33:44:55:66:77")
            self.assertEqual(resps[2]["data"]["state"], "disconnected")

            # 3: host policy denied
            self.assertFalse(resps[3]["ok"])
            self.assertEqual(resps[3]["code"], "PERMISSION_DENIED")
            self.assertIn("HOST_POLICY_DENIED", resps[3]["error"])

            # 4: MAC injection rejected without echoing untrusted payload
            self.assertFalse(resps[4]["ok"])
            self.assertEqual(resps[4]["code"], "INVALID_ADDRESS")
            self.assertIn("invalid Bluetooth MAC", resps[4]["error"])
            self.assertNotIn(";id", resps[4]["error"])

            # 5: privileged host op blocked
            self.assertFalse(resps[5]["ok"])
            self.assertEqual(resps[5]["code"], "PERMISSION_DENIED")
            self.assertIn("UNRESTRICTED_HOST_DBUS_FORBIDDEN", resps[5]["error"])

            # 6: pair succeeded
            self.assertTrue(resps[6]["ok"])
            self.assertTrue(resps[6]["data"]["paired"])
            self.assertTrue(resps[6]["data"]["bonded"])

            # 7: duplicate pair AlreadyExists idempotent
            self.assertTrue(resps[7]["ok"])
            self.assertTrue(resps[7]["data"]["paired"])

            # 8: list_bonded returns paired/bonded Classic device only
            self.assertTrue(resps[8]["ok"])
            self.assertEqual(len(resps[8]["data"]), 1)
            self.assertEqual(resps[8]["data"][0]["address"], "11:22:33:44:55:66")

            # 9: connect succeeded
            self.assertTrue(resps[9]["ok"])
            self.assertEqual(resps[9]["data"]["state"], "connected")

            # 10: duplicate connect AlreadyConnected idempotent
            self.assertTrue(resps[10]["ok"])
            self.assertEqual(resps[10]["data"]["state"], "connected")

            # 11: disconnect succeeded
            self.assertTrue(resps[11]["ok"])
            self.assertEqual(resps[11]["data"]["state"], "disconnected")

            # 12: cancel_pairing succeeded
            self.assertTrue(resps[12]["ok"])
            self.assertTrue(resps[12]["data"]["cancelled"])

            # 13: remove_device succeeded
            self.assertTrue(resps[13]["ok"])
            self.assertTrue(resps[13]["data"]["removed"])

    def test_ipc_security_oversized_line_sanitization_dup_keys_and_host_policy(self) -> None:
        with tempfile.TemporaryDirectory(prefix="mai-bt-sec-") as fdir:
            root = Path(fdir)
            fake_gdbus = root / "gdbus"
            log_file = root / "calls.jsonl"
            state_file = root / "state.json"
            state_file.write_text("{}", encoding="utf-8")
            _write_fake_gdbus(
                fake_gdbus,
                log_file,
                state_file,
                custom_error={
                    "org.bluez.Device1.CancelPairing": (
                        "Error: GDBus.Error:org.bluez.Error.Failed: "
                        "/var/lib/bluetooth/secret_host_path internal_bluez_token"
                    ),
                    "org.bluez.Device1.Pair": (
                        "Error: GDBus.Error:org.freedesktop.DBus.Error.NoReply: transient timeout"
                    ),
                },
            )

            oversized_line = '{"op":"adapter_status","pad":"' + ("Z" * (128 * 1024)) + '"}'
            dup_key_line = (
                '{"op":"adapter_status","host_authorized":false,'
                '"host_authorized":true,"android_permissions":["BLUETOOTH"]}'
            )
            trailing_comma_line = (
                '{"op":"adapter_status","host_authorized":true,'
                '"android_permissions":["BLUETOOTH",]}'
            )
            trigger_raw_err = json.dumps(
                {
                    "op": "cancel_pairing",
                    "address": "11:22:33:44:55:66",
                    "host_authorized": True,
                    "android_permissions": ["BLUETOOTH_CONNECT"],
                }
            )
            pair_no_retry = json.dumps(
                {
                    "op": "pair",
                    "address": "11:22:33:44:55:66",
                    "host_authorized": True,
                    "android_permissions": ["BLUETOOTH_CONNECT"],
                }
            )
            valid_after = json.dumps(
                {
                    "op": "adapter_status",
                    "host_authorized": True,
                    "android_permissions": ["BLUETOOTH"],
                }
            )
            stdin_payload = "\n".join(
                [
                    oversized_line,
                    dup_key_line,
                    trailing_comma_line,
                    trigger_raw_err,
                    pair_no_retry,
                    valid_after,
                ]
            ) + "\n"

            res = subprocess.run(
                [str(self.bin_path), "--ipc-stdio", "--gdbus-bin", str(fake_gdbus)],
                input=stdin_payload,
                capture_output=True,
                text=True,
                timeout=15,
                check=True,
            )
            resps = [json.loads(line) for line in res.stdout.splitlines() if line.strip()]
            self.assertEqual(len(resps), 6)

            # 0: oversized line rejected cleanly without echoing payload
            self.assertFalse(resps[0]["ok"])
            self.assertEqual(resps[0]["code"], "INVALID_REQUEST")
            self.assertNotIn("ZZZZ", resps[0]["error"])

            # 1: duplicate JSON key rejected
            self.assertFalse(resps[1]["ok"])
            self.assertEqual(resps[1]["code"], "INVALID_REQUEST")
            self.assertIn("duplicate JSON key", resps[1]["error"])

            # 2: trailing comma rejected
            self.assertFalse(resps[2]["ok"])
            self.assertEqual(resps[2]["code"], "INVALID_REQUEST")
            self.assertIn("trailing comma", resps[2]["error"])

            # 3: sanitized backend error leaks NO host path or raw gdbus stderr to guest
            self.assertFalse(resps[3]["ok"])
            self.assertEqual(resps[3]["code"], "BACKEND_ERROR")
            self.assertNotIn("/var/lib/bluetooth", resps[3]["error"])
            self.assertNotIn("secret_host_path", resps[3]["error"])
            self.assertNotIn("internal_bluez_token", resps[3]["error"])
            self.assertNotIn("GDBus.Error", resps[3]["error"])
            # Raw error IS logged on host stderr for diagnostics
            self.assertIn("secret_host_path", res.stderr)

            # 4: Pair transient error must NOT be retried (exactly 1 Pair call in log)
            self.assertFalse(resps[4]["ok"])
            calls = [json.loads(line) for line in log_file.read_text(encoding="utf-8").splitlines()]
            pair_calls = [c for c in calls if "org.bluez.Device1.Pair" in c]
            self.assertEqual(len(pair_calls), 1, "mutating Pair must never be retried")

            # 5: stream remained synchronized after oversized line
            self.assertTrue(resps[5]["ok"])
            self.assertEqual(resps[5]["data"]["id"], "hci0")

            # Host-side --deny-host-access prevents guest self-escalation
            deny_res = subprocess.run(
                [
                    str(self.bin_path),
                    "--ipc-stdio",
                    "--deny-host-access",
                    "--gdbus-bin",
                    str(fake_gdbus),
                ],
                input=valid_after + "\n",
                capture_output=True,
                text=True,
                timeout=10,
                check=True,
            )
            deny_resp = json.loads(deny_res.stdout.strip())
            self.assertFalse(deny_resp["ok"])
            self.assertEqual(deny_resp["code"], "PERMISSION_DENIED")
            self.assertIn("HOST_POLICY_DENIED", deny_resp["error"])

    def test_discovery_cleanup_on_list_failure_and_bluetoothctl_scan(self) -> None:
        # Part A: StopDiscovery always executes when list_devices() fails
        with tempfile.TemporaryDirectory(prefix="mai-bt-cleanup-") as fdir:
            root = Path(fdir)
            fake_gdbus = root / "gdbus"
            log_file = root / "calls.jsonl"
            state_file = root / "state.json"
            state_file.write_text("{}", encoding="utf-8")
            # Call #1: adapter(), #2: start_discovery() snapshot, #3: list_devices() -> FAIL!
            _write_fake_gdbus(
                fake_gdbus,
                log_file,
                state_file,
                fail_get_objects_on_call=3,
            )
            res = subprocess.run(
                [str(self.bin_path), "--discover", "--gdbus-bin", str(fake_gdbus)],
                capture_output=True,
                text=True,
                timeout=10,
                check=False,
            )
            self.assertEqual(res.returncode, 1)
            calls = [json.loads(line) for line in log_file.read_text(encoding="utf-8").splitlines()]
            methods = [c[c.index("--method") + 1] for c in calls if "--method" in c]
            self.assertIn("org.bluez.Adapter1.StartDiscovery", methods)
            self.assertIn("org.bluez.Adapter1.StopDiscovery", methods)
            self.assertLess(
                methods.index("org.bluez.Adapter1.StartDiscovery"),
                methods.index("org.bluez.Adapter1.StopDiscovery"),
            )

        # Part B: StopDiscovery tolerates BlueZ "No discovery started" / org.bluez.Error.Failed
        with tempfile.TemporaryDirectory(prefix="mai-bt-stop-tol-") as fdir:
            root = Path(fdir)
            fake_gdbus = root / "gdbus"
            log_file = root / "calls.jsonl"
            state_file = root / "state.json"
            state_file.write_text("{}", encoding="utf-8")
            _write_fake_gdbus(fake_gdbus, log_file, state_file, stop_no_discovery=True)
            res = subprocess.run(
                [str(self.bin_path), "--discover", "--gdbus-bin", str(fake_gdbus)],
                capture_output=True,
                text=True,
                timeout=10,
                check=False,
            )
            self.assertEqual(res.returncode, 0, res.stderr)
            self.assertEqual(len(json.loads(res.stdout)), 2)

        # Part C: Optional bluetoothctl persistent scan invoked with --timeout <secs> scan le
        with tempfile.TemporaryDirectory(prefix="mai-bt-btctl-") as fdir:
            root = Path(fdir)
            fake_gdbus = root / "gdbus"
            fake_btctl = root / "bluetoothctl"
            gdbus_log = root / "gdbus.jsonl"
            btctl_log = root / "btctl.jsonl"
            state_file = root / "state.json"
            state_file.write_text("{}", encoding="utf-8")
            _write_fake_gdbus(fake_gdbus, gdbus_log, state_file, stop_no_discovery=True)
            _make_exec(
                fake_btctl,
                textwrap.dedent(
                    f"""\
                    #!/usr/bin/env python3
                    import json, pathlib, sys
                    pathlib.Path({str(btctl_log)!r}).write_text(json.dumps(sys.argv[1:]), encoding="utf-8")
                    raise SystemExit(0)
                    """
                ),
            )
            res = subprocess.run(
                [
                    str(self.bin_path),
                    "--discover",
                    "--transport",
                    "le",
                    "--timeout-secs",
                    "2",
                    "--gdbus-bin",
                    str(fake_gdbus),
                    "--bluetoothctl-bin",
                    str(fake_btctl),
                ],
                capture_output=True,
                text=True,
                timeout=10,
                check=False,
            )
            self.assertEqual(res.returncode, 0, res.stderr)
            btctl_args = json.loads(btctl_log.read_text(encoding="utf-8"))
            self.assertEqual(btctl_args, ["--timeout", "2", "scan", "le"])

    def test_dbus_error_mapping_accuracy(self) -> None:
        # Device DoesNotExist on /org/bluez/hci0/dev_... must map to DeviceNotFound with real MAC
        with tempfile.TemporaryDirectory(prefix="mai-bt-errmap-") as fdir:
            root = Path(fdir)
            fake_gdbus = root / "gdbus"
            log_file = root / "calls.jsonl"
            state_file = root / "state.json"
            state_file.write_text("{}", encoding="utf-8")
            _write_fake_gdbus(
                fake_gdbus,
                log_file,
                state_file,
                custom_error={
                    "org.bluez.Device1.CancelPairing": (
                        "Error: GDBus.Error:org.bluez.Error.DoesNotExist: "
                        "/org/bluez/hci0/dev_11_22_33_44_55_66"
                    ),
                    "org.bluez.Device1.Pair": (
                        "Error: GDBus.Error:org.bluez.Error.AuthenticationRejected: Rejected"
                    ),
                    "org.bluez.Adapter1.RemoveDevice": (
                        "Error: GDBus.Error:org.freedesktop.DBus.Error.AccessDenied: Denied"
                    ),
                },
            )
            reqs = [
                {"op": "cancel_pairing", "address": "11:22:33:44:55:66", "host_authorized": True, "android_permissions": ["BLUETOOTH_CONNECT"]},
                {"op": "pair", "address": "11:22:33:44:55:66", "host_authorized": True, "android_permissions": ["BLUETOOTH_CONNECT"]},
                {"op": "remove_device", "address": "11:22:33:44:55:66", "host_authorized": True, "android_permissions": ["BLUETOOTH_CONNECT"]},
            ]
            res = subprocess.run(
                [str(self.bin_path), "--ipc-stdio", "--gdbus-bin", str(fake_gdbus)],
                input="\n".join(json.dumps(r) for r in reqs) + "\n",
                capture_output=True,
                text=True,
                timeout=10,
                check=True,
            )
            resps = [json.loads(line) for line in res.stdout.splitlines() if line.strip()]
            self.assertEqual(len(resps), 3)
            # DoesNotExist on /dev_ -> DEVICE_NOT_FOUND carrying real MAC (NOT ADAPTER_UNAVAILABLE)
            self.assertEqual(resps[0]["code"], "DEVICE_NOT_FOUND")
            self.assertIn("11:22:33:44:55:66", resps[0]["error"])
            # AuthenticationRejected -> PAIRING_FAILED (NOT BLUEZ_DBUS_POLICY)
            self.assertEqual(resps[1]["code"], "PAIRING_FAILED")
            self.assertNotIn("BLUEZ_DBUS_POLICY", resps[1]["error"])
            # org.freedesktop.DBus.Error.AccessDenied -> PERMISSION_DENIED / BLUEZ_DBUS_POLICY
            self.assertEqual(resps[2]["code"], "PERMISSION_DENIED")
            self.assertIn("BLUEZ_DBUS_POLICY", resps[2]["error"])

    def test_cli_exits_2_on_missing_or_invalid_flag_values(self) -> None:
        bad_invocations = [
            ["--adapter"],
            ["--adapter", "/etc/passwd"],
            ["--adapter", "/org/bluez/hci0/"],
            ["--gdbus-bin"],
            ["--timeout-secs"],
            ["--timeout-secs", "0"],
            ["--timeout-secs", "notanumber"],
            ["--transport"],
            ["--transport", "wifi"],
            ["--gatt"],
            ["--gatt", "not-a-mac"],
            ["--unix-socket"],
            ["--unix-socket", "/tmp/not-a-file/"],
            ["--allow-uid"],
            ["--allow-uid", "notanumber"],
            ["--allow-gid"],
            ["--allow-gid", "-1"],
            ["--max-connections"],
            ["--max-connections", "0"],
            ["--max-requests"],
            ["--max-requests", "0"],
        ]
        for args in bad_invocations:
            with self.subTest(args=args):
                res = subprocess.run(
                    [str(self.bin_path), *args],
                    capture_output=True,
                    text=True,
                    timeout=5,
                    check=False,
                )
                self.assertEqual(res.returncode, 2, f"args={args} stdout={res.stdout} stderr={res.stderr}")

    def test_wall_clock_timeout_kills_hung_gdbus(self) -> None:
        with tempfile.TemporaryDirectory(prefix="mai-hang-gdbus-") as fdir:
            root = Path(fdir)
            fake_gdbus = root / "gdbus"
            log_file = root / "calls.jsonl"
            state_file = root / "state.json"
            state_file.write_text("{}", encoding="utf-8")
            _write_fake_gdbus(fake_gdbus, log_file, state_file, sleep_secs=10.0)

            res = subprocess.run(
                [str(self.bin_path), "--status", "--gdbus-bin", str(fake_gdbus), "--timeout-secs", "1"],
                capture_output=True,
                text=True,
                timeout=8,
                check=False,
            )
            self.assertEqual(res.returncode, 1)
            self.assertIn("timeout", res.stderr.lower())

            # --health must also obey bounded wall-clock timeout
            h_res = subprocess.run(
                [str(self.bin_path), "--health", "--gdbus-bin", str(fake_gdbus), "--timeout-secs", "1"],
                capture_output=True,
                text=True,
                timeout=8,
                check=False,
            )
            self.assertEqual(h_res.returncode, 3)
            health = json.loads(h_res.stdout)
            self.assertIn("timeout", (health.get("error") or "").lower())

    def test_unix_socket_so_peercred_auth_and_explicit_adapter_selection(self) -> None:
        # Part A: Authorized Unix domain socket roundtrip + reconnect + cleanup
        with tempfile.TemporaryDirectory(prefix="mai-bt-sock-") as fdir:
            root = Path(fdir)
            fake_gdbus = root / "gdbus"
            log_file = root / "calls.jsonl"
            state_file = root / "state.json"
            state_file.write_text("{}", encoding="utf-8")
            _write_fake_gdbus(fake_gdbus, log_file, state_file)
            sock_path = root / "bt-bridge.sock"

            proc = subprocess.Popen(
                [
                    str(self.bin_path),
                    "--unix-socket",
                    str(sock_path),
                    "--allow-uid",
                    str(os.geteuid()),
                    "--allow-gid",
                    str(os.getegid()),
                    "--max-connections",
                    "2",
                    "--gdbus-bin",
                    str(fake_gdbus),
                ],
                stdout=subprocess.PIPE,
                stderr=subprocess.PIPE,
                text=True,
            )
            try:
                deadline = time.monotonic() + 5.0
                while not sock_path.exists():
                    if proc.poll() is not None or time.monotonic() > deadline:
                        out, err = proc.communicate(timeout=2)
                        self.fail(f"Unix socket failed to appear: rc={proc.returncode} {out} {err}")
                    time.sleep(0.02)

                self.assertEqual(stat.S_IMODE(sock_path.stat().st_mode), 0o660)

                # Connection 1 & Connection 2 overlapping (s1 kept open while s2 connects & queries!)
                with socket.socket(socket.AF_UNIX, socket.SOCK_STREAM) as s1, s1.makefile("rwb", buffering=0) as f1:
                    s1.settimeout(5.0)
                    s1.connect(str(sock_path))
                    f1.write(
                        (
                            json.dumps(
                                {
                                    "op": "adapter_status",
                                    "host_authorized": True,
                                    "android_permissions": ["BLUETOOTH"],
                                }
                            )
                            + "\n"
                        ).encode("utf-8")
                    )
                    r1 = json.loads(f1.readline().decode("utf-8"))
                    self.assertTrue(r1["ok"], r1)
                    self.assertEqual(r1["data"]["id"], "hci0")

                    # Overlapping Connection 2 while s1 is still connected
                    with socket.socket(socket.AF_UNIX, socket.SOCK_STREAM) as s2, s2.makefile("rwb", buffering=0) as f2:
                        s2.settimeout(5.0)
                        s2.connect(str(sock_path))
                        f2.write(
                            (
                                json.dumps(
                                    {
                                        "op": "adapter_status",
                                        "host_authorized": True,
                                        "android_permissions": ["BLUETOOTH"],
                                    }
                                )
                                + "\n"
                            ).encode("utf-8")
                        )
                        r3 = json.loads(f2.readline().decode("utf-8"))
                        self.assertTrue(r3["ok"], r3)

                    f1.write(
                        (
                            json.dumps(
                                {
                                    "op": "list_devices",
                                    "host_authorized": True,
                                    "android_permissions": [
                                        "BLUETOOTH_SCAN",
                                        "ACCESS_FINE_LOCATION",
                                    ],
                                }
                            )
                            + "\n"
                        ).encode("utf-8")
                    )
                    r2 = json.loads(f1.readline().decode("utf-8"))
                    self.assertTrue(r2["ok"], r2)
                    self.assertEqual(len(r2["data"]), 2)
                out, err = proc.communicate(timeout=5)
                self.assertEqual(proc.returncode, 0, f"{out}\n{err}")
                self.assertFalse(sock_path.exists(), "UnixSocketGuard must unlink socket on clean exit")
            finally:
                if proc.poll() is None:
                    proc.kill()
                    proc.wait(timeout=2)

        # Part B: SO_PEERCRED rejects mismatched UID immediately before executing BlueZ calls
        with tempfile.TemporaryDirectory(prefix="mai-bt-denyuid-") as fdir:
            root = Path(fdir)
            fake_gdbus = root / "gdbus"
            log_file = root / "calls.jsonl"
            state_file = root / "state.json"
            state_file.write_text("{}", encoding="utf-8")
            _write_fake_gdbus(fake_gdbus, log_file, state_file)
            sock_path = root / "bt-deny.sock"

            wrong_uid = os.geteuid() + 1
            proc = subprocess.Popen(
                [
                    str(self.bin_path),
                    "--unix-socket",
                    str(sock_path),
                    "--allow-uid",
                    str(wrong_uid),
                    "--max-connections",
                    "1",
                    "--gdbus-bin",
                    str(fake_gdbus),
                ],
                stdout=subprocess.PIPE,
                stderr=subprocess.PIPE,
                text=True,
            )
            try:
                deadline = time.monotonic() + 5.0
                while not sock_path.exists():
                    if proc.poll() is not None or time.monotonic() > deadline:
                        out, err = proc.communicate(timeout=2)
                        self.fail(f"Unix socket failed to appear: rc={proc.returncode} {out} {err}")
                    time.sleep(0.02)
                self.assertEqual(stat.S_IMODE(sock_path.stat().st_mode), 0o600)

                with socket.socket(socket.AF_UNIX, socket.SOCK_STREAM) as s, s.makefile("rwb", buffering=0) as f:
                    s.settimeout(5.0)
                    s.connect(str(sock_path))
                    f.write(
                        (
                            json.dumps(
                                {
                                    "op": "adapter_status",
                                    "host_authorized": True,
                                    "android_permissions": ["BLUETOOTH"],
                                }
                            )
                            + "\n"
                        ).encode("utf-8")
                    )
                    deny_resp = json.loads(f.readline().decode("utf-8"))
                    self.assertFalse(deny_resp["ok"])
                    self.assertEqual(deny_resp["code"], "UNAUTHORIZED_PEER")
                out, err = proc.communicate(timeout=5)
                self.assertEqual(proc.returncode, 0, f"{out}\n{err}")
                self.assertFalse(log_file.exists(), "rejected peer must never trigger gdbus calls")
            finally:
                if proc.poll() is None:
                    proc.kill()
                    proc.wait(timeout=2)

        # Part C: --deny-host-access over authorized SO_PEERCRED socket refuses spoofed host_authorized=true
        with tempfile.TemporaryDirectory(prefix="mai-bt-denypol-") as fdir:
            root = Path(fdir)
            fake_gdbus = root / "gdbus"
            log_file = root / "calls.jsonl"
            state_file = root / "state.json"
            state_file.write_text("{}", encoding="utf-8")
            _write_fake_gdbus(fake_gdbus, log_file, state_file)
            sock_path = root / "bt-denypol.sock"

            proc = subprocess.Popen(
                [
                    str(self.bin_path),
                    "--unix-socket",
                    str(sock_path),
                    "--deny-host-access",
                    "--max-connections",
                    "1",
                    "--gdbus-bin",
                    str(fake_gdbus),
                ],
                stdout=subprocess.PIPE,
                stderr=subprocess.PIPE,
                text=True,
            )
            try:
                deadline = time.monotonic() + 5.0
                while not sock_path.exists():
                    if proc.poll() is not None or time.monotonic() > deadline:
                        out, err = proc.communicate(timeout=2)
                        self.fail(f"Unix socket failed to appear: rc={proc.returncode} {out} {err}")
                    time.sleep(0.02)

                with socket.socket(socket.AF_UNIX, socket.SOCK_STREAM) as s, s.makefile("rwb", buffering=0) as f:
                    s.settimeout(5.0)
                    s.connect(str(sock_path))
                    f.write(
                        (
                            json.dumps(
                                {
                                    "op": "adapter_status",
                                    "host_authorized": True,
                                    "android_permissions": ["BLUETOOTH"],
                                }
                            )
                            + "\n"
                        ).encode("utf-8")
                    )
                    resp = json.loads(f.readline().decode("utf-8"))
                    self.assertFalse(resp["ok"])
                    self.assertEqual(resp["code"], "PERMISSION_DENIED")
                    self.assertIn("HOST_POLICY_DENIED", resp["error"])
                proc.communicate(timeout=5)
            finally:
                if proc.poll() is None:
                    proc.kill()
                    proc.wait(timeout=2)

        # Part D: Symlinked --unix-socket target fails closed without touching symlink target
        with tempfile.TemporaryDirectory(prefix="mai-bt-sym-") as fdir:
            root = Path(fdir)
            fake_gdbus = root / "gdbus"
            log_file = root / "calls.jsonl"
            state_file = root / "state.json"
            state_file.write_text("{}", encoding="utf-8")
            _write_fake_gdbus(fake_gdbus, log_file, state_file)
            decoy = root / "decoy.txt"
            decoy.write_text("keep", encoding="utf-8")
            sym_sock = root / "sym.sock"
            sym_sock.symlink_to(decoy)

            sym_res = subprocess.run(
                [
                    str(self.bin_path),
                    "--unix-socket",
                    str(sym_sock),
                    "--gdbus-bin",
                    str(fake_gdbus),
                ],
                capture_output=True,
                text=True,
                timeout=5,
                check=False,
            )
            self.assertEqual(sym_res.returncode, 1)
            self.assertEqual(decoy.read_text(encoding="utf-8"), "keep")

        # Part E: Explicit --adapter /org/bluez/hci1 routes discovery via gdbus on hci1 (not default bluetoothctl)
        with tempfile.TemporaryDirectory(prefix="mai-bt-multi-") as fdir:
            root = Path(fdir)
            fake_gdbus = root / "gdbus"
            fake_btctl = root / "bluetoothctl"
            gdbus_log = root / "gdbus.jsonl"
            btctl_marker = root / "btctl_called"
            state_file = root / "state.json"
            state_file.write_text("{}", encoding="utf-8")
            multi_payload = (
                "({'/org/bluez/hci0': {'org.bluez.Adapter1': "
                "{'Address': <'00:11:22:33:44:00'>, 'Powered': <true>, 'Discovering': <false>}}, "
                "'/org/bluez/hci1': {'org.bluez.Adapter1': "
                "{'Address': <'00:11:22:33:44:01'>, 'Powered': <true>, 'Discovering': <false>}}, "
                "'/org/bluez/hci1/dev_AA_BB_CC_DD_EE_FF': {'org.bluez.Device1': "
                "{'Address': <'AA:BB:CC:DD:EE:FF'>, 'Name': <'HCI1 Device'>, 'AddressType': <'random'>, "
                "'Paired': <false>, 'Bonded': <false>, 'Trusted': <false>, 'ServicesResolved': <false>, 'Connected': <false>}}},)"
            )
            _write_fake_gdbus(
                fake_gdbus,
                gdbus_log,
                state_file,
                payload=multi_payload,
                stop_no_discovery=True,
            )
            _make_exec(
                fake_btctl,
                f"#!/usr/bin/env python3\nimport pathlib\npathlib.Path({str(btctl_marker)!r}).write_text('called')\nraise SystemExit(0)\n",
            )
            m_res = subprocess.run(
                [
                    str(self.bin_path),
                    "--discover",
                    "--adapter",
                    "/org/bluez/hci1",
                    "--transport",
                    "le",
                    "--gdbus-bin",
                    str(fake_gdbus),
                    "--bluetoothctl-bin",
                    str(fake_btctl),
                ],
                capture_output=True,
                text=True,
                timeout=10,
                check=False,
            )
            self.assertEqual(m_res.returncode, 0, m_res.stderr)
            self.assertFalse(btctl_marker.exists(), "bluetoothctl must not be used when --adapter or >1 adapter is present")
            devs = json.loads(m_res.stdout)
            self.assertEqual(len(devs), 1)
            self.assertEqual(devs[0]["name"], "HCI1 Device")
            calls = [json.loads(line) for line in gdbus_log.read_text(encoding="utf-8").splitlines()]
            start_calls = [
                c for c in calls if "--method" in c and c[c.index("--method") + 1] == "org.bluez.Adapter1.StartDiscovery"
            ]
            self.assertEqual(len(start_calls), 1)
            self.assertEqual(start_calls[0][start_calls[0].index("--object-path") + 1], "/org/bluez/hci1")

    def test_mai_bluetooth_test_fails_closed_when_bridge_missing(self) -> None:
        # 1. Direct CLI invocation with missing bridge binary
        cli_res = subprocess.run(
            [
                sys.executable,
                str(MAI_BLUETOOTH_TEST),
                "--bridge-bin",
                "/nonexistent/mai-bluetooth-bridge",
                "--timeout",
                "2",
            ],
            capture_output=True,
            text=True,
            timeout=10,
            check=False,
        )
        self.assertEqual(cli_res.returncode, 3, cli_res.stdout + cli_res.stderr)
        cli_report = json.loads(cli_res.stdout)
        self.assertEqual(cli_report["overall_status"], "BLOCKED")
        self.assertFalse(cli_report["tools"]["mai-bluetooth-bridge"])
        self.assertTrue(
            any("mai-bluetooth-bridge" in b for b in cli_report["blockers"]),
            cli_report["blockers"],
        )

        # 2. Even when adapter, bluetoothd, and org.bluez are all healthy, missing bridge MUST NOT PASS!
        mod = _load_mai_bluetooth_test_module()
        with tempfile.TemporaryDirectory(prefix="mai-bt-sysfs-") as sdir:
            bt_dir = Path(sdir)
            (bt_dir / "hci0").mkdir()

            def fake_which(name: str):
                if name in ("gdbus", "systemctl", "bluetoothctl"):
                    return f"/usr/bin/{name}"
                return None

            def fake_run_healthy(argv: list[str], timeout: float):
                if "is-active" in argv:
                    return 0, "active", ""
                if "org.freedesktop.DBus.NameHasOwner" in argv:
                    return 0, "(true,)", ""
                return 127, "", "not found"

            with mock.patch.object(mod.shutil, "which", side_effect=fake_which), mock.patch.object(
                mod, "_run", side_effect=fake_run_healthy
            ):
                rep = mod.collect(2.0, "mai-bluetooth-bridge", bt_dir=bt_dir)
                self.assertEqual(rep["overall_status"], "BLOCKED")
                self.assertTrue(rep["dbus_bluez_owned"])
                self.assertFalse(rep["tools"]["mai-bluetooth-bridge"])
                self.assertTrue(
                    any("mai-bluetooth-bridge" in b for b in rep["blockers"]),
                    rep["blockers"],
                )

            # 3. Strict "(true,)" check + inactive bluetoothd + bridge error recorded in blockers
            def fake_which_all(name: str):
                return f"/usr/bin/{name}"

            def fake_run_degraded(argv: list[str], timeout: float):
                if "is-active" in argv:
                    return 3, "inactive", ""
                if "org.freedesktop.DBus.NameHasOwner" in argv:
                    # Must NOT match loose substring "true"
                    return 0, "(false,) # not true", ""
                if "--health" in argv:
                    return 3, json.dumps({"adapter_powered": False, "error": "adapter rfkill blocked"}), ""
                return 1, "", ""

            with mock.patch.object(mod.shutil, "which", side_effect=fake_which_all), mock.patch.object(
                mod, "_run", side_effect=fake_run_degraded
            ):
                rep2 = mod.collect(2.0, "mai-bluetooth-bridge", bt_dir=bt_dir)
                self.assertEqual(rep2["overall_status"], "BLOCKED")
                self.assertFalse(rep2["bluetoothd_active"])
                self.assertFalse(rep2["dbus_bluez_owned"])
                self.assertTrue(any("bluetooth.service" in b for b in rep2["blockers"]))
                self.assertTrue(any("no owner" in b for b in rep2["blockers"]))
                self.assertTrue(any("adapter rfkill blocked" in b for b in rep2["blockers"]))

            # 4. Full PASS when adapter, bluetoothd, org.bluez="(true,)", and bridge adapter_powered=True
            def fake_run_pass(argv: list[str], timeout: float):
                if "is-active" in argv:
                    return 0, "active", ""
                if "org.freedesktop.DBus.NameHasOwner" in argv:
                    return 0, "(true,)", ""
                if "--health" in argv:
                    return 0, json.dumps({"adapter_powered": True, "error": None}), ""
                return 0, "", ""

            with mock.patch.object(mod.shutil, "which", side_effect=fake_which_all), mock.patch.object(
                mod, "_run", side_effect=fake_run_pass
            ):
                rep3 = mod.collect(2.0, "mai-bluetooth-bridge", bt_dir=bt_dir)
                self.assertEqual(rep3["overall_status"], "PASS", rep3)
                self.assertEqual(rep3["blockers"], [])


if __name__ == "__main__":
    unittest.main()
