#!/usr/bin/env python3
"""Automated Linux network-namespace integration tests for Waydroid networking.

Tests `mark-waydroid-net-setup`, `mark-waydroid-net-check`, `mai-network-test`,
and all Mark Linux Waydroid networking persistence configs strictly inside
isolated `unshare -rn` network namespaces and temporary directories under
`builds/tmp/` with zero changes to host networking or user firewall rules.
"""

from __future__ import annotations

import json
import os
import pathlib
import re
import shutil
import stat
import subprocess
import sys
import tempfile
import unittest

ROOT = pathlib.Path(__file__).resolve().parents[1]
AIROOTFS = ROOT / "os/arch-base/profiles/desktop/airootfs"
SETUP = AIROOTFS / "usr/local/bin/mark-waydroid-net-setup"
CHECK = AIROOTFS / "usr/local/bin/mark-waydroid-net-check"
MAI_NET_TEST = AIROOTFS / "usr/local/bin/mai-network-test"
SYSCTL_CONF = AIROOTFS / "etc/sysctl.d/90-marklinux-waydroid-net.conf"
NM_CONF = AIROOTFS / "etc/NetworkManager/conf.d/90-marklinux-waydroid-unmanaged.conf"
NM_DISPATCHER = AIROOTFS / "etc/NetworkManager/dispatcher.d/90-marklinux-waydroid-net"
UDEV_RULES = AIROOTFS / "etc/udev/rules.d/90-marklinux-waydroid-net.rules"
NET_UNIT = AIROOTFS / "etc/systemd/system/mark-waydroid-net.service"
CONTAINER_DROPIN = AIROOTFS / "etc/systemd/system/waydroid-container.service.d/10-marklinux.conf"
SLEEP_HOOK = AIROOTFS / "usr/lib/systemd/system-sleep/50-mark-waydroid"

REPO_TMP = ROOT / "builds/tmp"
REPO_TMP.mkdir(parents=True, exist_ok=True)


def _write_executable(path: pathlib.Path, content: str) -> None:
    path.write_text(content, encoding="utf-8")
    path.chmod(path.stat().st_mode | stat.S_IXUSR | stat.S_IXGRP | stat.S_IXOTH)


def _has_netns_and_nft() -> bool:
    if not (shutil.which("unshare") and shutil.which("ip") and shutil.which("nft")):
        return False
    proc = subprocess.run(
        ["unshare", "-rn", "sh", "-c", "ip link set lo up && nft list ruleset"],
        capture_output=True,
        text=True,
        check=False,
    )
    return proc.returncode == 0


def _has_multi_netns() -> bool:
    if not (_has_netns_and_nft() and shutil.which("nsenter") and shutil.which("ping")):
        return False
    proc = subprocess.run(
        [
            "unshare",
            "-rn",
            "bash",
            "-c",
            "unshare -n sleep 2 & p=$!; sleep 0.1; nsenter -t $p -n ip link show lo >/dev/null; kill $p 2>/dev/null || true",
        ],
        capture_output=True,
        text=True,
        check=False,
    )
    return proc.returncode == 0


def _run_in_netns(script: str, timeout: int = 30) -> subprocess.CompletedProcess[str]:
    return subprocess.run(
        ["unshare", "-rn", "bash", "-c", script],
        capture_output=True,
        text=True,
        timeout=timeout,
        check=False,
    )


class WaydroidNetworkingStaticTests(unittest.TestCase):
    def test_config_files_present_and_well_formed(self) -> None:
        # 1. sysctl.d drop-in
        sysctl_text = SYSCTL_CONF.read_text(encoding="utf-8")
        self.assertIn("net.ipv4.ip_forward = 1", sysctl_text)
        self.assertIn("net.ipv4.conf.all.forwarding = 1", sysctl_text)
        self.assertIn("net.ipv4.conf.default.forwarding = 1", sysctl_text)
        self.assertIn("-net.bridge.bridge-nf-call-iptables = 0", sysctl_text)

        # 2. NetworkManager unmanaged config uses isolated [device-*] section
        nm_text = NM_CONF.read_text(encoding="utf-8")
        self.assertIn("[device-marklinux-waydroid]", nm_text)
        self.assertIn("match-device=interface-name:waydroid0;interface-name:veth*", nm_text)
        self.assertIn("managed=0", nm_text)
        self.assertIsNone(re.search(r"(?m)^\s*\[keyfile\]\s*$", nm_text))

        # 3. NetworkManager dispatcher script
        disp_text = NM_DISPATCHER.read_text(encoding="utf-8")
        self.assertIn("set -euo pipefail", disp_text)
        for token in (
            "waydroid0|veth*",
            "up|dhcp4-change|connectivity-change|vpn-up|vpn-down",
            "/sys/class/net/waydroid0",
            "systemctl start --no-block mark-waydroid-net.service",
            "mark-waydroid-net-setup --apply --yes --if-present --reconcile-guest",
        ):
            self.assertIn(token, disp_text)

        # 4. udev rules
        udev_text = UDEV_RULES.read_text(encoding="utf-8")
        self.assertIn(
            'ACTION=="add|change", SUBSYSTEM=="net", KERNEL=="waydroid0", TAG+="systemd", ENV{SYSTEMD_WANTS}+="mark-waydroid-net.service"',
            udev_text,
        )
        self.assertIn('KERNEL=="veth*"', udev_text)
        self.assertIn("systemctl start --no-block mark-waydroid-net.service", udev_text)
        if shutil.which("udevadm"):
            v = subprocess.run(
                ["udevadm", "verify", str(UDEV_RULES)],
                capture_output=True,
                text=True,
                check=False,
            )
            self.assertEqual(v.returncode, 0, v.stdout + "\n" + v.stderr)

        # 5. mark-waydroid-net.service (re-triggerable oneshot; never tears down NAT on container stop)
        unit_text = NET_UNIT.read_text(encoding="utf-8")
        self.assertIn("Type=oneshot", unit_text)
        self.assertIn(
            "ExecStart=/usr/local/bin/mark-waydroid-net-setup --apply --yes --if-present --wait 15 --reconcile-guest",
            unit_text,
        )
        self.assertNotIn("ConditionPathExists=", unit_text)
        self.assertNotIn("ExecStop=", unit_text)
        self.assertNotIn("RemainAfterExit=", unit_text)
        self.assertNotIn("PartOf=", unit_text)

        # 6. waydroid-container.service.d/10-marklinux.conf
        dropin_text = CONTAINER_DROPIN.read_text(encoding="utf-8")
        self.assertIn("After=mark-binderfs.service network.target", dropin_text)
        self.assertNotIn("network-online.target", dropin_text)
        self.assertNotIn("network-online.target", unit_text)
        self.assertIn("ExecStartPre=-/usr/local/bin/mark-waydroid-configure --apply", dropin_text)
        self.assertIn(
            "ExecStartPost=-/usr/local/bin/mark-waydroid-net-setup --apply --yes --if-present --wait 10 --reconcile-guest",
            dropin_text,
        )

        # 7. Sleep hook post-resume non-blocking trigger
        sleep_text = SLEEP_HOOK.read_text(encoding="utf-8")
        self.assertIn("systemctl start --no-block mark-waydroid-net.service", sleep_text)

        # 8. bash -n syntax validation across all shell scripts
        for script in (SETUP, CHECK, MAI_NET_TEST, NM_DISPATCHER, SLEEP_HOOK):
            res = subprocess.run(["bash", "-n", str(script)], capture_output=True, text=True, check=False)
            self.assertEqual(res.returncode, 0, f"bash -n failed for {script}: {res.stderr}")

        # 9. Never hardcode host-specific NICs or subnets
        forbidden = re.compile(r"enp7s0|192\.168\.1\.|192\.168\.240\.")
        for path in (
            SETUP,
            CHECK,
            MAI_NET_TEST,
            SYSCTL_CONF,
            NM_CONF,
            NM_DISPATCHER,
            UDEV_RULES,
            NET_UNIT,
            CONTAINER_DROPIN,
            SLEEP_HOOK,
        ):
            self.assertIsNone(
                forbidden.search(path.read_text(encoding="utf-8")),
                f"Forbidden hardcoded NIC/subnet literal found in {path}",
            )

    def test_rejects_invalid_interface_and_table_names(self) -> None:
        bad_if = subprocess.run(
            ["bash", str(SETUP), "--check", "--bridge", "bad;rm -rf /"],
            capture_output=True,
            text=True,
            check=False,
        )
        self.assertEqual(bad_if.returncode, 2)
        bad_tbl = subprocess.run(
            ["bash", str(SETUP), "--check", "--nft-table", "bad-table;drop"],
            capture_output=True,
            text=True,
            check=False,
        )
        self.assertEqual(bad_tbl.returncode, 2)
        bad_cidr = subprocess.run(
            ["bash", str(SETUP), "--check", "--subnet", "not-a-cidr"],
            capture_output=True,
            text=True,
            check=False,
        )
        self.assertEqual(bad_cidr.returncode, 2)
        bad_wait = subprocess.run(
            ["bash", str(SETUP), "--check", "--wait", "-5"],
            capture_output=True,
            text=True,
            check=False,
        )
        self.assertEqual(bad_wait.returncode, 2)
        bad_backend = subprocess.run(
            ["bash", str(SETUP), "--check", "--backend", "pf"],
            capture_output=True,
            text=True,
            check=False,
        )
        self.assertEqual(bad_backend.returncode, 2)
        bad_chk_if = subprocess.run(
            ["bash", str(CHECK), "--bridge", "bad;id"],
            capture_output=True,
            text=True,
            check=False,
        )
        self.assertEqual(bad_chk_if.returncode, 2)

    def test_dry_run_apply_does_not_mutate_and_requires_yes_otherwise(self) -> None:
        proc = subprocess.run(
            ["bash", str(SETUP), "--apply", "--egress", "eth0", "--subnet", "10.99.0.0/24"],
            capture_output=True,
            text=True,
            check=False,
        )
        self.assertEqual(proc.returncode, 2)
        self.assertIn("--yes", proc.stderr)

        wrap = subprocess.run(
            ["bash", str(MAI_NET_TEST), "--apply"],
            capture_output=True,
            text=True,
            check=False,
        )
        self.assertEqual(wrap.returncode, 2)
        self.assertIn("--yes", wrap.stderr)

    def test_nm_dispatcher_ignores_waydroid_veth_and_non_trigger_actions(self) -> None:
        for args in (["waydroid0", "up"], ["veth99abc", "up"], ["wlan0", "down"], ["", "pre-down"]):
            proc = subprocess.run(
                ["bash", str(NM_DISPATCHER), *args],
                capture_output=True,
                text=True,
                check=False,
            )
            self.assertEqual(proc.returncode, 0, f"dispatcher failed for {args}: {proc.stderr}")


class WaydroidNetworkingMockBackendTests(unittest.TestCase):
    def setUp(self) -> None:
        self.tmpdir = pathlib.Path(tempfile.mkdtemp(prefix="mark-waydroid-mock-", dir=str(REPO_TMP)))
        self.fake_bin = self.tmpdir / "bin"
        self.fake_bin.mkdir()

    def tearDown(self) -> None:
        shutil.rmtree(self.tmpdir, ignore_errors=True)

    def test_iptables_backend_apply_check_stale_prune_and_rollback(self) -> None:
        rules_db = self.tmpdir / "iptables_state.json"
        # Seed a user rule that must survive AND two stale/illegal marklinux-waydroid rules
        # (including an illegal `-i waydroid0` in POSTROUTING and an old subnet rule).
        initial_state = {
            "filter": {
                "INPUT": [
                    ["-i", "lo", "-j", "ACCEPT"],
                    [
                        "-i",
                        "waydroid0",
                        "-s",
                        "10.88.0.0/24",
                        "-m",
                        "comment",
                        "--comment",
                        "marklinux-waydroid",
                        "-j",
                        "ACCEPT",
                    ],
                ],
                "FORWARD": [
                    ["-i", "eth0", "-o", "eth1", "-j", "ACCEPT"],
                    [
                        "-i",
                        "waydroid0",
                        "-o",
                        "oldwan0",
                        "-s",
                        "10.88.0.0/24",
                        "-m",
                        "comment",
                        "--comment",
                        "marklinux-waydroid",
                        "-j",
                        "ACCEPT",
                    ],
                ],
                "DOCKER-USER": [],
            },
            "nat": {
                "POSTROUTING": [
                    ["-s", "10.77.0.0/24", "-j", "MASQUERADE"],
                    [
                        "-i",
                        "waydroid0",
                        "-o",
                        "oldwan0",
                        "-s",
                        "10.88.0.0/24",
                        "-m",
                        "comment",
                        "--comment",
                        "marklinux-waydroid",
                        "-j",
                        "MASQUERADE",
                    ],
                ]
            },
        }
        rules_db.write_text(json.dumps(initial_state), encoding="utf-8")

        fake_iptables = self.fake_bin / "iptables"
        _write_executable(
            fake_iptables,
            f"""#!{sys.executable}
import json, pathlib, shlex, sys

db_path = pathlib.Path({str(rules_db)!r})
state = json.loads(db_path.read_text(encoding="utf-8"))
args = sys.argv[1:]
table = "filter"
if len(args) >= 2 and args[0] == "-t":
    table = args[1]
    args = args[2:]

op = args[0]
chain = args[1]
rest = args[2:]

# Enforce real Linux kernel constraint: -i is illegal in POSTROUTING on -A/-I/-C.
if table == "nat" and chain == "POSTROUTING" and op in ("-A", "-I", "-C") and "-i" in rest:
    print("iptables: Can't use -i with POSTROUTING", file=sys.stderr)
    sys.exit(2)

chains = state.setdefault(table, {{}})
if op == "-S":
    if chain not in chains:
        sys.exit(1)
    print(f"-P {{chain}} ACCEPT")
    for rule in chains[chain]:
        # Quote comment value like real iptables-save / iptables -S
        rendered = []
        for idx, tok in enumerate(rule):
            if idx > 0 and rule[idx - 1] == "--comment":
                rendered.append(f'"{{tok}}"')
            else:
                rendered.append(tok)
        print(f"-A {{chain}} " + " ".join(rendered))
    sys.exit(0)

if op == "-C":
    sys.exit(0 if rest in chains.get(chain, []) else 1)

if op == "-A":
    chains.setdefault(chain, []).append(rest)
    db_path.write_text(json.dumps(state), encoding="utf-8")
    sys.exit(0)

if op == "-I":
    pos = 0
    if rest and rest[0].isdigit():
        pos = max(0, int(rest[0]) - 1)
        rest = rest[1:]
    chains.setdefault(chain, []).insert(pos, rest)
    db_path.write_text(json.dumps(state), encoding="utf-8")
    sys.exit(0)

if op == "-D":
    if rest in chains.get(chain, []):
        chains[chain].remove(rest)
        db_path.write_text(json.dumps(state), encoding="utf-8")
        sys.exit(0)
    sys.exit(1)

sys.exit(2)
""",
        )

        env = os.environ.copy()
        env["PATH"] = f"{self.fake_bin}:{env.get('PATH', '/usr/bin:/bin')}"

        # 1. Pre-apply --check must FAIL (stale/illegal rules only).
        pre_chk = subprocess.run(
            [
                "bash",
                str(SETUP),
                "--check",
                "--no-sysctl",
                "--backend",
                "iptables",
                "--egress",
                "wan0",
                "--subnet",
                "172.31.44.0/24",
                "--state-dir",
                str(self.tmpdir / "state"),
            ],
            env=env,
            capture_output=True,
            text=True,
            check=False,
        )
        self.assertNotEqual(pre_chk.returncode, 0)

        # 2. Apply twice: prunes stale/illegal rules and installs exact 6 egress-agnostic rules idempotently.
        for _ in range(2):
            app = subprocess.run(
                [
                    "bash",
                    str(SETUP),
                    "--apply",
                    "--yes",
                    "--no-sysctl",
                    "--backend",
                    "iptables",
                    "--egress",
                    "wan0",
                    "--subnet",
                    "172.31.44.0/24",
                    "--state-dir",
                    str(self.tmpdir / "state"),
                ],
                env=env,
                capture_output=True,
                text=True,
                check=False,
            )
            self.assertEqual(app.returncode, 0, app.stdout + "\n" + app.stderr)

        after_apply = json.loads(rules_db.read_text(encoding="utf-8"))
        # User rules preserved!
        self.assertIn(["-i", "lo", "-j", "ACCEPT"], after_apply["filter"]["INPUT"])
        self.assertIn(["-i", "eth0", "-o", "eth1", "-j", "ACCEPT"], after_apply["filter"]["FORWARD"])
        self.assertIn(["-s", "10.77.0.0/24", "-j", "MASQUERADE"], after_apply["nat"]["POSTROUTING"])
        # Exact egress-agnostic POSTROUTING rule without illegal -i!
        nat_tagged = [r for r in after_apply["nat"]["POSTROUTING"] if "marklinux-waydroid" in r]
        self.assertEqual(len(nat_tagged), 1, nat_tagged)
        self.assertNotIn("-i", nat_tagged[0])
        self.assertEqual(
            nat_tagged[0],
            [
                "!",
                "-o",
                "waydroid0",
                "-s",
                "172.31.44.0/24",
                "!",
                "-d",
                "172.31.44.0/24",
                "-m",
                "comment",
                "--comment",
                "marklinux-waydroid",
                "-j",
                "MASQUERADE",
            ],
        )

        # 3. Post-apply --check must PASS!
        post_chk = subprocess.run(
            [
                "bash",
                str(SETUP),
                "--check",
                "--no-sysctl",
                "--backend",
                "iptables",
                "--egress",
                "wan0",
                "--subnet",
                "172.31.44.0/24",
                "--state-dir",
                str(self.tmpdir / "state"),
            ],
            env=env,
            capture_output=True,
            text=True,
            check=False,
        )
        self.assertEqual(post_chk.returncode, 0, post_chk.stdout + "\n" + post_chk.stderr)

        # 4. Rollback removes ONLY marklinux-waydroid rules and preserves user rules 100%!
        rb = subprocess.run(
            [
                "bash",
                str(SETUP),
                "--rollback",
                "--yes",
                "--no-sysctl",
                "--backend",
                "iptables",
                "--state-dir",
                str(self.tmpdir / "state"),
            ],
            env=env,
            capture_output=True,
            text=True,
            check=False,
        )
        self.assertEqual(rb.returncode, 0, rb.stdout + "\n" + rb.stderr)
        after_rb = json.loads(rules_db.read_text(encoding="utf-8"))
        self.assertEqual(after_rb["filter"]["INPUT"], [["-i", "lo", "-j", "ACCEPT"]])
        self.assertEqual(after_rb["filter"]["FORWARD"], [["-i", "eth0", "-o", "eth1", "-j", "ACCEPT"]])
        self.assertEqual(after_rb["filter"]["DOCKER-USER"], [])
        self.assertEqual(after_rb["nat"]["POSTROUTING"], [["-s", "10.77.0.0/24", "-j", "MASQUERADE"]])

    def test_docker_user_coexistence_detected_applied_and_rolled_back(self) -> None:
        rules_db = self.tmpdir / "docker_user_iptables.json"
        rules_db.write_text(
            json.dumps(
                {
                    "filter": {
                        "INPUT": [],
                        "FORWARD": [],
                        "DOCKER-USER": [["-j", "RETURN"]],
                    },
                    "nat": {"POSTROUTING": []},
                }
            ),
            encoding="utf-8",
        )
        _write_executable(
            self.fake_bin / "iptables",
            f"""#!{sys.executable}
import json, pathlib, sys
db = pathlib.Path({str(rules_db)!r})
state = json.loads(db.read_text(encoding="utf-8"))
args = sys.argv[1:]
table = "filter"
if len(args) >= 2 and args[0] == "-t":
    table = args[1]
    args = args[2:]
op, chain, rest = args[0], args[1], args[2:]
chains = state.setdefault(table, {{}})
if op == "-S":
    if chain not in chains:
        sys.exit(1)
    print(f"-P {{chain}} ACCEPT")
    for r in chains[chain]:
        out = [f'"{{tok}}"' if idx > 0 and r[idx - 1] == "--comment" else tok for idx, tok in enumerate(r)]
        print(f"-A {{chain}} " + " ".join(out))
    sys.exit(0)
if op == "-C":
    sys.exit(0 if rest in chains.get(chain, []) else 1)
if op == "-A":
    chains.setdefault(chain, []).append(rest)
    db.write_text(json.dumps(state), encoding="utf-8")
    sys.exit(0)
if op == "-I":
    pos = max(0, int(rest[0]) - 1) if rest and rest[0].isdigit() else 0
    if rest and rest[0].isdigit():
        rest = rest[1:]
    chains.setdefault(chain, []).insert(pos, rest)
    db.write_text(json.dumps(state), encoding="utf-8")
    sys.exit(0)
if op == "-D":
    if rest in chains.get(chain, []):
        chains[chain].remove(rest)
        db.write_text(json.dumps(state), encoding="utf-8")
        sys.exit(0)
    sys.exit(1)
sys.exit(2)
""",
        )
        env = os.environ.copy()
        env["PATH"] = f"{self.fake_bin}:{env.get('PATH', '/usr/bin:/bin')}"

        # Pre-check detects missing iptables/DOCKER-USER rules
        pre = subprocess.run(
            [
                "bash",
                str(SETUP),
                "--check",
                "--no-sysctl",
                "--backend",
                "iptables",
                "--egress",
                "wan0",
                "--subnet",
                "172.31.45.0/24",
                "--state-dir",
                str(self.tmpdir / "du_state"),
            ],
            env=env,
            capture_output=True,
            text=True,
            check=False,
        )
        self.assertNotEqual(pre.returncode, 0)

        # Apply twice -> exactly 2 tagged DOCKER-USER rules + original RETURN preserved
        for _ in range(2):
            app = subprocess.run(
                [
                    "bash",
                    str(SETUP),
                    "--apply",
                    "--yes",
                    "--no-sysctl",
                    "--backend",
                    "iptables",
                    "--egress",
                    "wan0",
                    "--subnet",
                    "172.31.45.0/24",
                    "--state-dir",
                    str(self.tmpdir / "du_state"),
                ],
                env=env,
                capture_output=True,
                text=True,
                check=False,
            )
            self.assertEqual(app.returncode, 0, app.stdout + "\n" + app.stderr)
        st = json.loads(rules_db.read_text(encoding="utf-8"))
        du_tagged = [r for r in st["filter"]["DOCKER-USER"] if "marklinux-waydroid-coexist" in r]
        self.assertEqual(len(du_tagged), 2, st["filter"]["DOCKER-USER"])
        self.assertIn(["-j", "RETURN"], st["filter"]["DOCKER-USER"])

        chk = subprocess.run(
            [
                "bash",
                str(SETUP),
                "--check",
                "--no-sysctl",
                "--backend",
                "iptables",
                "--egress",
                "wan0",
                "--subnet",
                "172.31.45.0/24",
                "--state-dir",
                str(self.tmpdir / "du_state"),
            ],
            env=env,
            capture_output=True,
            text=True,
            check=False,
        )
        self.assertEqual(chk.returncode, 0, chk.stdout + "\n" + chk.stderr)

        # Simulate drift ONLY in DOCKER-USER (primary INPUT/FORWARD/POSTROUTING intact):
        # --check must catch DOCKER-USER drift specifically!
        st["filter"]["DOCKER-USER"] = [["-j", "RETURN"]]
        rules_db.write_text(json.dumps(st), encoding="utf-8")
        drift_chk = subprocess.run(
            [
                "bash",
                str(SETUP),
                "--check",
                "--no-sysctl",
                "--backend",
                "iptables",
                "--egress",
                "wan0",
                "--subnet",
                "172.31.45.0/24",
                "--state-dir",
                str(self.tmpdir / "du_state"),
            ],
            env=env,
            capture_output=True,
            text=True,
            check=False,
        )
        self.assertNotEqual(drift_chk.returncode, 0)
        self.assertIn("DOCKER-USER", drift_chk.stdout + drift_chk.stderr)

        # Re-apply restores DOCKER-USER and passes check again
        reapp = subprocess.run(
            [
                "bash",
                str(SETUP),
                "--apply",
                "--yes",
                "--no-sysctl",
                "--backend",
                "iptables",
                "--egress",
                "wan0",
                "--subnet",
                "172.31.45.0/24",
                "--state-dir",
                str(self.tmpdir / "du_state"),
            ],
            env=env,
            capture_output=True,
            text=True,
            check=False,
        )
        self.assertEqual(reapp.returncode, 0, reapp.stdout + "\n" + reapp.stderr)

        rb = subprocess.run(
            [
                "bash",
                str(SETUP),
                "--rollback",
                "--yes",
                "--no-sysctl",
                "--backend",
                "iptables",
                "--state-dir",
                str(self.tmpdir / "du_state"),
            ],
            env=env,
            capture_output=True,
            text=True,
            check=False,
        )
        self.assertEqual(rb.returncode, 0, rb.stdout + "\n" + rb.stderr)
        st_after = json.loads(rules_db.read_text(encoding="utf-8"))
        self.assertEqual(st_after["filter"]["DOCKER-USER"], [["-j", "RETURN"]])

    def test_mai_network_test_rejects_unknown_and_unguarded_flags(self) -> None:
        for bad_args in (
            ["--apply", "--yes", "--rollback"],
            ["--bogus-flag"],
            ["--wait", "5"],
        ):
            res = subprocess.run(
                ["bash", str(MAI_NET_TEST), *bad_args],
                capture_output=True,
                text=True,
                check=False,
            )
            self.assertEqual(res.returncode, 2, f"args={bad_args}: {res.stdout}\n{res.stderr}")

    def test_reconcile_guest_bounces_broken_eth0_and_skips_healthy_or_stopped(self) -> None:
        state_file = self.tmpdir / "guest_state.json"
        log_file = self.tmpdir / "waydroid_calls.log"
        # Fake lxc-info + fake waydroid + fake iptables (so we don't need netns nft privileges here)
        _write_executable(
            self.fake_bin / "lxc-info",
            f"""#!{sys.executable}
import json, pathlib
st = json.loads(pathlib.Path({str(state_file)!r}).read_text(encoding="utf-8"))
print("State:          " + st["container_state"])
""",
        )
        _write_executable(
            self.fake_bin / "waydroid",
            f"""#!{sys.executable}
import json, pathlib, sys
p = pathlib.Path({str(state_file)!r})
log = pathlib.Path({str(log_file)!r})
st = json.loads(p.read_text(encoding="utf-8"))
args = sys.argv[1:]
with log.open("a", encoding="utf-8") as fh:
    fh.write(" ".join(args) + "\\n")
if args == ["status"]:
    print("Container:\\t" + st["container_state"])
    sys.exit(0)
if args[:2] == ["shell", "--"]:
    cmd = args[2:]
    if cmd == ["ip", "-4", "-o", "addr", "show", "eth0"]:
        if st["guest_ip"]:
            print("2: eth0    inet " + st["guest_ip"] + " brd 172.31.55.255 scope global eth0")
        sys.exit(0)
    if cmd == ["ip", "-4", "route", "get", "1.1.1.1"]:
        if st["guest_route"]:
            print(st["guest_route"])
            sys.exit(0)
        sys.exit(2)
    if cmd == ["ip", "-4", "route", "show", "table", "all", "default"]:
        if st["guest_route"]:
            print("default via 172.31.55.1 dev eth0 table eth0")
        sys.exit(0)
    if cmd[:1] == ["getprop"]:
        if cmd[1] == "net.dns1" and st["guest_dns"]:
            print(st["guest_dns"])
        sys.exit(0)
    if cmd[:2] == ["sh", "-c"] and "ip link set eth0 down && ip link set eth0 up" in cmd[2]:
        # Simulate Android DHCP succeeding after eth0 bounce!
        st["guest_ip"] = "172.31.55.42/24"
        st["guest_route"] = "1.1.1.1 via 172.31.55.1 dev eth0 table eth0 src 172.31.55.42"
        st["guest_dns"] = "172.31.55.1"
        st["bounced"] = st.get("bounced", 0) + 1
        p.write_text(json.dumps(st), encoding="utf-8")
        sys.exit(0)
sys.exit(0)
""",
        )
        # Minimal no-op iptables stub for --backend iptables
        _write_executable(
            self.fake_bin / "iptables",
            f"""#!{sys.executable}
import sys
if "-S" in sys.argv:
    sys.exit(0)
sys.exit(0)
""",
        )

        env = os.environ.copy()
        env["PATH"] = f"{self.fake_bin}:{env.get('PATH', '/usr/bin:/bin')}"

        # Case 1: Container STOPPED -> safe no-op, zero waydroid shell calls.
        state_file.write_text(
            json.dumps({"container_state": "STOPPED", "guest_ip": "", "guest_route": "", "guest_dns": ""}),
            encoding="utf-8",
        )
        r1 = subprocess.run(
            [
                "bash",
                str(SETUP),
                "--apply",
                "--yes",
                "--no-sysctl",
                "--backend",
                "iptables",
                "--egress",
                "wan0",
                "--subnet",
                "172.31.55.0/24",
                "--state-dir",
                str(self.tmpdir / "st"),
                "--reconcile-guest",
            ],
            env=env,
            capture_output=True,
            text=True,
            check=False,
        )
        self.assertEqual(r1.returncode, 0, r1.stdout + "\n" + r1.stderr)
        self.assertIn("not RUNNING", r1.stdout)
        self.assertFalse(log_file.exists())

        # Case 2: Container RUNNING with missing route -> bounces eth0 and recovers!
        state_file.write_text(
            json.dumps(
                {
                    "container_state": "RUNNING",
                    "guest_ip": "172.31.55.42/24",
                    "guest_route": "",
                    "guest_dns": "",
                    "bounced": 0,
                }
            ),
            encoding="utf-8",
        )
        r2 = subprocess.run(
            [
                "bash",
                str(SETUP),
                "--apply",
                "--yes",
                "--no-sysctl",
                "--backend",
                "iptables",
                "--egress",
                "wan0",
                "--subnet",
                "172.31.55.0/24",
                "--state-dir",
                str(self.tmpdir / "st"),
                "--reconcile-guest",
            ],
            env=env,
            capture_output=True,
            text=True,
            check=False,
        )
        self.assertEqual(r2.returncode, 0, r2.stdout + "\n" + r2.stderr)
        self.assertIn("recovered after DHCP renewal", r2.stdout)
        after = json.loads(state_file.read_text(encoding="utf-8"))
        self.assertEqual(after["bounced"], 1)

        # Case 3: Container RUNNING & healthy -> does NOT bounce again!
        r3 = subprocess.run(
            [
                "bash",
                str(SETUP),
                "--apply",
                "--yes",
                "--no-sysctl",
                "--backend",
                "iptables",
                "--egress",
                "wan0",
                "--subnet",
                "172.31.55.0/24",
                "--state-dir",
                str(self.tmpdir / "st"),
                "--reconcile-guest",
            ],
            env=env,
            capture_output=True,
            text=True,
            check=False,
        )
        self.assertEqual(r3.returncode, 0, r3.stdout + "\n" + r3.stderr)
        self.assertIn("are healthy", r3.stdout)
        after2 = json.loads(state_file.read_text(encoding="utf-8"))
        self.assertEqual(after2["bounced"], 1)

    def test_check_fixes_fw_mgr_none_ufw_and_handles_android_netd_tables(self) -> None:
        # Mock systemctl (firewalld inactive, ufw active), ufw, nmcli, lxc-info, waydroid
        _write_executable(
            self.fake_bin / "systemctl",
            """#!/usr/bin/env bash
if [[ "$1" == "is-active" && "$2" == "--quiet" && "$3" == "ufw" ]]; then
  exit 0
fi
exit 3
""",
        )
        _write_executable(
            self.fake_bin / "ufw",
            """#!/usr/bin/env bash
echo "Status: active"
echo "53 on waydroid0 ALLOW IN Anywhere"
""",
        )
        _write_executable(
            self.fake_bin / "nmcli",
            """#!/usr/bin/env bash
if [[ "$*" == *"general"* ]]; then
  echo "running"
  exit 0
fi
echo "waydroid0:unmanaged"
""",
        )
        _write_executable(
            self.fake_bin / "lxc-info",
            """#!/usr/bin/env bash
echo "State:          RUNNING"
""",
        )
        _write_executable(
            self.fake_bin / "waydroid",
            """#!/usr/bin/env bash
if [[ "$1" == "status" ]]; then
  echo "Container: RUNNING"
  exit 0
fi
shift 2 # shell --
if [[ "$*" == "ip -4 -o addr show eth0" ]]; then
  echo "2: eth0 inet 172.31.66.20/24 scope global eth0"
  exit 0
fi
if [[ "$*" == "ip -4 route get 1.1.1.1" ]]; then
  echo "1.1.1.1 via 172.31.66.1 dev eth0 table eth0 src 172.31.66.20"
  exit 0
fi
if [[ "$1" == "ping" ]]; then
  exit 0
fi
if [[ "$1" == "sh" && "$2" == "-c" ]]; then
  echo "PING archlinux.org (95.217.163.246) 56(84) bytes of data."
  exit 0
fi
exit 0
""",
        )

        out_json = self.tmpdir / "check_ufw.json"
        env = os.environ.copy()
        env["PATH"] = f"{self.fake_bin}:{env.get('PATH', '/usr/bin:/bin')}"
        subprocess.run(
            ["bash", str(CHECK), "--bridge", "waydroid0", "--json-out", str(out_json)],
            env=env,
            capture_output=True,
            text=True,
            check=False,
        )
        report = json.loads(out_json.read_text(encoding="utf-8"))
        by_layer = {c["layer"]: c for c in report["checks"]}
        self.assertEqual(by_layer["firewall_manager"]["status"], "PASS")
        self.assertEqual(by_layer["firewall_manager"]["detail"], "active=ufw")
        self.assertNotIn("none,ufw", by_layer["firewall_manager"]["detail"])
        self.assertEqual(by_layer["guest_eth0_ip"]["status"], "PASS")
        self.assertEqual(by_layer["guest_default_route"]["status"], "PASS")
        self.assertIn("via=172.31.66.1", by_layer["guest_default_route"]["detail"])
        self.assertEqual(by_layer["guest_dns"]["status"], "PASS")


@unittest.skipUnless(_has_netns_and_nft(), "requires unshare -rn + nft")
class WaydroidNetworkingNetnsTests(unittest.TestCase):
    def setUp(self) -> None:
        self.tmpdir = pathlib.Path(tempfile.mkdtemp(prefix="mark-waydroid-netns-", dir=str(REPO_TMP)))

    def tearDown(self) -> None:
        shutil.rmtree(self.tmpdir, ignore_errors=True)

    def test_missing_bridge_and_missing_route_fail_closed(self) -> None:
        out_json = self.tmpdir / "missing_route.json"
        res = _run_in_netns(f"""
set -euo pipefail
ip link set lo up
bash '{SETUP}' --check --no-sysctl --state-dir '{self.tmpdir}/s' --json-out '{out_json}'
""")
        self.assertNotEqual(res.returncode, 0)
        report = json.loads(out_json.read_text(encoding="utf-8"))
        self.assertEqual(report["status"], "FAIL")
        self.assertIn("default route", report["detail"])

        out_json2 = self.tmpdir / "missing_bridge.json"
        res2 = _run_in_netns(f"""
set -euo pipefail
ip link set lo up
ip link add eth9 type dummy
ip addr add 10.123.0.2/24 dev eth9
ip link set eth9 up
ip route add default via 10.123.0.1 dev eth9
bash '{SETUP}' --check --no-sysctl --state-dir '{self.tmpdir}/s' --json-out '{out_json2}'
""")
        self.assertNotEqual(res2.returncode, 0)
        report2 = json.loads(out_json2.read_text(encoding="utf-8"))
        self.assertEqual(report2["status"], "FAIL")
        self.assertIn("waydroid0", report2["detail"])

    def test_if_present_exits_zero_when_bridge_absent(self) -> None:
        out_json = self.tmpdir / "if_present.json"
        res = _run_in_netns(f"""
set -euo pipefail
ip link set lo up
bash '{SETUP}' --apply --yes --if-present --no-sysctl --nft-table ml_ifp_wd --state-dir '{self.tmpdir}/s' --json-out '{out_json}'
if nft list table inet ml_ifp_wd >/dev/null 2>&1; then
  echo "ERROR: nft table unexpectedly created when waydroid0 absent" >&2
  exit 1
fi
""")
        self.assertEqual(res.returncode, 0, res.stdout + "\n" + res.stderr)
        report = json.loads(out_json.read_text(encoding="utf-8"))
        self.assertEqual(report["status"], "SKIPPED")
        self.assertIn("--if-present", report["detail"])

    def test_wait_brings_down_bridge_up_and_polls_for_delayed_ip(self) -> None:
        res = _run_in_netns(f"""
set -euo pipefail
ip link set lo up
ip link add waydroid0 type bridge
# Deliberately leave waydroid0 DOWN and without IPv4 initially
ip link add uplink0 type dummy
ip addr add 10.205.0.2/24 dev uplink0
ip link set uplink0 up
ip route add default via 10.205.0.1 dev uplink0

(sleep 0.6; ip addr add 172.29.88.1/24 dev waydroid0) &
bg=$!
bash '{SETUP}' --apply --yes --no-sysctl --wait 5 --nft-table ml_wait_wd --state-dir '{self.tmpdir}/ws'
wait "$bg"

# Bridge must now be administratively UP and checks must pass!
ip -o link show dev waydroid0 | grep -q 'UP'
bash '{SETUP}' --check --no-sysctl --nft-table ml_wait_wd --state-dir '{self.tmpdir}/ws'
bash '{SETUP}' --rollback --yes --no-sysctl --nft-table ml_wait_wd --state-dir '{self.tmpdir}/ws'
echo "WAIT_AND_UP=OK"
""")
        self.assertEqual(res.returncode, 0, res.stdout + "\n" + res.stderr)
        self.assertIn("WAIT_AND_UP=OK", res.stdout)

    def test_mai_network_test_separates_setup_only_flags(self) -> None:
        out_json = self.tmpdir / "mai_wrap.json"
        res = _run_in_netns(f"""
set -euo pipefail
ip link set lo up
ip link add waydroid0 type bridge
ip addr add 172.29.60.1/24 dev waydroid0
ip link set waydroid0 up
ip link add wan0 type dummy
ip addr add 10.206.0.2/24 dev wan0
ip link set wan0 up
ip route add default via 10.206.0.1 dev wan0

# Run wrapper with setup-only flags (--wait, --no-sysctl, --if-present, --state-dir);
# mark-waydroid-net-check must NOT fail with rc=2 (unknown option)!
rc=0
bash '{MAI_NET_TEST}' --apply --yes --no-sysctl --wait 2 --if-present \
  --bridge waydroid0 --nft-table ml_wrap_wd --state-dir '{self.tmpdir}/wrap' \
  --json-out '{out_json}' || rc=$?
echo "WRAP_RC=$rc"
test "$rc" != "2"
bash '{SETUP}' --rollback --yes --no-sysctl --nft-table ml_wrap_wd --state-dir '{self.tmpdir}/wrap'
""")
        self.assertEqual(res.returncode, 0, res.stdout + "\n" + res.stderr)
        report = json.loads(out_json.read_text(encoding="utf-8"))
        by_layer = {c["layer"]: c["status"] for c in report["checks"]}
        self.assertEqual(by_layer["nat_and_forward"], "PASS")
        self.assertEqual(by_layer["firewall_coexistence"], "PASS")

    def test_dynamic_subnet_idempotency_nat_check_and_safe_rollback(self) -> None:
        state_dir = self.tmpdir / "state"
        check_json = self.tmpdir / "check.json"
        res = _run_in_netns(f"""
set -euo pipefail
ip link set lo up
ip link add waydroid0 type bridge
ip addr add 172.29.77.1/24 dev waydroid0
ip link set waydroid0 up
ip link add uplink0 type dummy
ip addr add 10.201.0.2/24 dev uplink0
ip link set uplink0 up
ip route add default via 10.201.0.1 dev uplink0

# Seed an unrelated user firewall table that must survive apply & rollback.
nft -f - <<'NFT'
table inet user_custom_fw {{
  chain input {{
    type filter hook input priority 0; policy accept;
    counter packets 0 bytes 0 comment "user-keep-rule"
  }}
}}
NFT

# Before apply: check must detect missing NAT/FORWARD rules!
if bash '{CHECK}' --bridge waydroid0 --nft-table ml_test_wd --json-out '{check_json}'; then
  echo "ERROR: check unexpectedly passed before apply" >&2
  exit 1
fi

# Apply twice: must be strictly idempotent (6 tagged rules, no duplicates!)
bash '{SETUP}' --apply --yes --no-sysctl --nft-table ml_test_wd --state-dir '{state_dir}'
bash '{SETUP}' --apply --yes --no-sysctl --nft-table ml_test_wd --state-dir '{state_dir}'
count="$(nft list table inet ml_test_wd | grep -c 'marklinux-waydroid-')"
echo "RULE_COUNT=$count"
test "$count" = "6"

# Verify egress-agnostic rules & non-default subnet matched cleanly (no static oifname "uplink0")
table_txt="$(nft list table inet ml_test_wd)"
grep -Fq 'ip saddr 172.29.77.0/24 ip daddr != 172.29.77.0/24 oifname != {{ "lo", "waydroid0" }} masquerade' <<< "$table_txt"
if grep -Fq 'oifname "uplink0"' <<< "$table_txt"; then
  echo "ERROR: rules should be egress-agnostic, not pinned to uplink0" >&2
  exit 1
fi
bash '{SETUP}' --check --no-sysctl --nft-table ml_test_wd --state-dir '{state_dir}'

# Simulate bridge teardown & recreate (container restart recovery)
ip link del waydroid0
ip link add waydroid0 type bridge
ip addr add 172.29.77.1/24 dev waydroid0
ip link set waydroid0 up
bash '{SETUP}' --apply --yes --no-sysctl --nft-table ml_test_wd --state-dir '{state_dir}'
count2="$(nft list table inet ml_test_wd | grep -c 'marklinux-waydroid-')"
echo "RULE_COUNT_AFTER_RESTART=$count2"
test "$count2" = "6"

# Rollback must remove only ml_test_wd and leave user_custom_fw intact!
bash '{SETUP}' --rollback --yes --no-sysctl --nft-table ml_test_wd --state-dir '{state_dir}'
if nft list table inet ml_test_wd >/dev/null 2>&1; then
  echo "ERROR: ml_test_wd was not removed on rollback" >&2
  exit 1
fi
nft list table inet user_custom_fw | grep -q 'user-keep-rule'
echo "NETNS_INTEGRATION=PASS"
""")
        self.assertEqual(res.returncode, 0, res.stdout + "\n" + res.stderr)
        self.assertIn("RULE_COUNT=6", res.stdout)
        self.assertIn("RULE_COUNT_AFTER_RESTART=6", res.stdout)
        self.assertIn("NETNS_INTEGRATION=PASS", res.stdout)
        pre_report = json.loads(check_json.read_text(encoding="utf-8"))
        self.assertEqual(pre_report["overall"], "FAIL")
        by_layer = {c["layer"]: c["status"] for c in pre_report["checks"]}
        self.assertEqual(by_layer["host_default_route"], "PASS")
        self.assertEqual(by_layer["waydroid_bridge"], "PASS")
        self.assertEqual(by_layer["nat_and_forward"], "FAIL")
        self.assertEqual(by_layer["dnsmasq_process"], "FAIL")
        self.assertEqual(by_layer["guest_container"], "SKIP")

    def test_veth_forwarding_between_bridge_and_simulated_wan(self) -> None:
        res = _run_in_netns(f"""
set -euo pipefail
ip link set lo up
ip link add waydroid0 type bridge
ip addr add 172.29.95.1/24 dev waydroid0
ip link set waydroid0 up
ip link add veth-host type veth peer name veth-guest
ip link set veth-host master waydroid0
ip link set veth-host up
ip addr add 172.29.95.10/24 dev veth-guest
ip link set veth-guest up
ip link add wan0 type dummy
ip addr add 10.202.0.2/24 dev wan0
ip link set wan0 up
ip route add default via 10.202.0.1 dev wan0

bash '{SETUP}' --apply --yes --no-sysctl --nft-table ml_veth_wd --state-dir '{self.tmpdir}/vs'
ping -c1 -W1 172.29.95.10 >/dev/null
echo "VETH_BRIDGE_PING=OK"
bash '{SETUP}' --rollback --yes --no-sysctl --nft-table ml_veth_wd --state-dir '{self.tmpdir}/vs'
""")
        self.assertEqual(res.returncode, 0, res.stdout + "\n" + res.stderr)
        self.assertIn("VETH_BRIDGE_PING=OK", res.stdout)

    def test_rollback_respects_persistent_sysctl_conf_unless_restore_sysctl(self) -> None:
        res = _run_in_netns(f"""
set -euo pipefail
ip link set lo up
sysctl -w net.ipv4.ip_forward=0 >/dev/null
ip link add waydroid0 type bridge
ip addr add 172.29.71.1/24 dev waydroid0
ip link set waydroid0 up
ip link add wan0 type dummy
ip addr add 10.204.0.2/24 dev wan0
ip link set wan0 up
ip route add default via 10.204.0.1 dev wan0

bash '{SETUP}' --apply --yes --nft-table ml_sys_wd --state-dir '{self.tmpdir}/sys' --sysctl-conf '{SYSCTL_CONF}'
test "$(sysctl -n net.ipv4.ip_forward)" = "1"

# Default rollback preserves ip_forward=1 when sysctl.d mandates it.
bash '{SETUP}' --rollback --yes --nft-table ml_sys_wd --state-dir '{self.tmpdir}/sys' --sysctl-conf '{SYSCTL_CONF}'
test "$(sysctl -n net.ipv4.ip_forward)" = "1"
echo "PRESERVED_SYSCTL=OK"

# Explicit --restore-sysctl overrides persistent sysctl.d and restores 0.
bash '{SETUP}' --rollback --yes --nft-table ml_sys_wd --state-dir '{self.tmpdir}/sys' --sysctl-conf '{SYSCTL_CONF}' --restore-sysctl
test "$(sysctl -n net.ipv4.ip_forward)" = "0"
echo "RESTORED_SYSCTL=OK"
""")
        self.assertEqual(res.returncode, 0, res.stdout + "\n" + res.stderr)
        self.assertIn("PRESERVED_SYSCTL=OK", res.stdout)
        self.assertIn("RESTORED_SYSCTL=OK", res.stdout)

    @unittest.skipUnless(_has_multi_netns(), "requires nested unshare -n + nsenter + ping")
    def test_real_routed_nat_and_egress_agnostic_uplink_switch(self) -> None:
        """Real multi-netns routed connectivity + NAT proof surviving wan0 -> wan1 switch without re-running setup."""
        post_check_json = self.tmpdir / "post_switch_check.json"
        res = _run_in_netns(f"""
set -euo pipefail
ip link set lo up
sysctl -w net.ipv4.ip_forward=1 >/dev/null

# Spawn 3 isolated peer netns: guest (behind waydroid0), ext0 (behind wan0), ext1 (behind wan1)
unshare -n sleep 30 &
guest_pid=$!
unshare -n sleep 30 &
ext0_pid=$!
unshare -n sleep 30 &
ext1_pid=$!
trap 'kill "$guest_pid" "$ext0_pid" "$ext1_pid" 2>/dev/null || true' EXIT
sleep 0.2

# Router bridge + guest veth
ip link add waydroid0 type bridge
ip addr add 172.30.88.1/24 dev waydroid0
ip link set waydroid0 up
ip link add veth-wd0 type veth peer name eth0
ip link set veth-wd0 master waydroid0
ip link set veth-wd0 up
ip link set eth0 netns "$guest_pid"

# Primary uplink wan0 <-> ext0 (NO return route to 172.30.88.0/24!)
ip link add wan0 type veth peer name ext0
ip addr add 198.51.100.2/24 dev wan0
ip link set wan0 up
ip link set ext0 netns "$ext0_pid"

# Secondary uplink wan1 <-> ext1 (NO return route to 172.30.88.0/24!)
ip link add wan1 type veth peer name ext1
ip addr add 203.0.113.2/24 dev wan1
ip link set wan1 up
ip link set ext1 netns "$ext1_pid"

ip route add default via 198.51.100.1 dev wan0

nsenter -t "$guest_pid" -n bash -c '
  ip link set lo up
  ip addr add 172.30.88.50/24 dev eth0
  ip link set eth0 up
  ip route add default via 172.30.88.1 dev eth0
'
nsenter -t "$ext0_pid" -n bash -c '
  ip link set lo up
  ip addr add 198.51.100.1/24 dev ext0
  ip link set ext0 up
'
nsenter -t "$ext1_pid" -n bash -c '
  ip link set lo up
  ip addr add 203.0.113.1/24 dev ext1
  ip link set ext1 up
'

# Before setup: guest CANNOT reach ext0 because ext0 has no route back to 172.30.88.0/24.
if nsenter -t "$guest_pid" -n ping -c1 -W1 198.51.100.1 >/dev/null 2>&1; then
  echo "ERROR: ping succeeded before NAT setup" >&2
  exit 1
fi
echo "PRE_APPLY_BLOCKED=OK"

# Apply ONCE while default route is wan0.
bash '{SETUP}' --apply --yes --no-sysctl --nft-table ml_nat_wd --state-dir '{self.tmpdir}/ns'

# Verify real routed connectivity + real NAT source rewrite on wan0!
nsenter -t "$guest_pid" -n ping -c1 -W2 198.51.100.1 >/dev/null
nsenter -t "$ext0_pid" -n python3 -B -c '
import socket
s = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
s.settimeout(5)
s.bind(("198.51.100.1", 19001))
data, addr = s.recvfrom(1024)
s.sendto(f"SEEN={{addr[0]}}".encode(), addr)
' &
srv0=$!
sleep 0.15
seen0="$(nsenter -t "$guest_pid" -n python3 -B -c '
import socket
s = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
s.settimeout(5)
s.sendto(b"hi-wan0", ("198.51.100.1", 19001))
print(s.recvfrom(1024)[0].decode())
')"
wait "$srv0"
echo "WAN0_${{seen0}}"
test "$seen0" = "SEEN=198.51.100.2"

# Switch uplink from wan0 -> wan1 WITHOUT re-running mark-waydroid-net-setup!
ip link set wan0 down
ip route replace default via 203.0.113.1 dev wan1

# Guest must IMMEDIATELY route + masquerade over wan1 without re-running setup!
nsenter -t "$guest_pid" -n ping -c1 -W2 203.0.113.1 >/dev/null
nsenter -t "$ext1_pid" -n python3 -B -c '
import socket
s = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
s.settimeout(5)
s.bind(("203.0.113.1", 19002))
data, addr = s.recvfrom(1024)
s.sendto(f"SEEN={{addr[0]}}".encode(), addr)
' &
srv1=$!
sleep 0.15
seen1="$(nsenter -t "$guest_pid" -n python3 -B -c '
import socket
s = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
s.settimeout(5)
s.sendto(b"hi-wan1", ("203.0.113.1", 19002))
print(s.recvfrom(1024)[0].decode())
')"
wait "$srv1"
echo "WAN1_${{seen1}}"
test "$seen1" = "SEEN=203.0.113.2"

# Host check still passes immediately after uplink switch!
bash '{SETUP}' --check --no-sysctl --nft-table ml_nat_wd --state-dir '{self.tmpdir}/ns'
bash '{CHECK}' --bridge waydroid0 --nft-table ml_nat_wd --json-out '{post_check_json}' || true
bash '{SETUP}' --rollback --yes --no-sysctl --nft-table ml_nat_wd --state-dir '{self.tmpdir}/ns'
""")
        self.assertEqual(res.returncode, 0, res.stdout + "\n" + res.stderr)
        self.assertIn("PRE_APPLY_BLOCKED=OK", res.stdout)
        self.assertIn("WAN0_SEEN=198.51.100.2", res.stdout)
        self.assertIn("WAN1_SEEN=203.0.113.2", res.stdout)
        report = json.loads(post_check_json.read_text(encoding="utf-8"))
        by_layer = {c["layer"]: c for c in report["checks"]}
        self.assertEqual(by_layer["host_default_route"]["detail"], "egress=wan1")
        self.assertEqual(by_layer["waydroid_bridge_veth"]["status"], "PASS")
        self.assertEqual(by_layer["nat_and_forward"]["status"], "PASS")

    @unittest.skipUnless(_has_multi_netns(), "requires nested unshare -n + nsenter + ping")
    def test_coexisting_policy_drop_user_fw_verified_and_rollback_preserves_user_fw(self) -> None:
        """Coexisting `table inet user_fw` with `policy drop` passes traffic after apply and is 100% preserved on rollback."""
        pre_chk_json = self.tmpdir / "drop_pre.json"
        post_chk_json = self.tmpdir / "drop_post.json"
        res = _run_in_netns(f"""
set -euo pipefail
ip link set lo up
sysctl -w net.ipv4.ip_forward=1 >/dev/null

unshare -n sleep 30 &
guest_pid=$!
unshare -n sleep 30 &
ext_pid=$!
trap 'kill "$guest_pid" "$ext_pid" 2>/dev/null || true' EXIT
sleep 0.2

ip link add waydroid0 type bridge
ip addr add 172.30.99.1/24 dev waydroid0
ip link set waydroid0 up
ip link add veth-wd0 type veth peer name eth0
ip link set veth-wd0 master waydroid0
ip link set veth-wd0 up
ip link set eth0 netns "$guest_pid"

ip link add wan0 type veth peer name ext0
ip addr add 198.51.100.10/24 dev wan0
ip link set wan0 up
ip link set ext0 netns "$ext_pid"
ip route add default via 198.51.100.1 dev wan0

nsenter -t "$guest_pid" -n bash -c '
  ip link set lo up
  ip addr add 172.30.99.40/24 dev eth0
  ip link set eth0 up
  ip route add default via 172.30.99.1 dev eth0
'
nsenter -t "$ext_pid" -n bash -c '
  ip link set lo up
  ip addr add 198.51.100.1/24 dev ext0
  ip link set ext0 up
'

# Install a strict default-drop user firewall table!
nft -f - <<'NFT'
table inet user_fw {{
  chain input {{
    type filter hook input priority 0; policy drop;
    iifname "lo" accept comment "user-keep-input"
  }}
  chain forward {{
    type filter hook forward priority 0; policy drop;
    counter packets 0 bytes 0 comment "user-keep-fwd"
  }}
}}
NFT

# Before apply: both gateway ping and external ping are blocked by user_fw policy drop!
if nsenter -t "$guest_pid" -n ping -c1 -W1 172.30.99.1 >/dev/null 2>&1; then
  echo "ERROR: gateway ping unexpectedly succeeded under policy drop" >&2
  exit 1
fi
if nsenter -t "$guest_pid" -n ping -c1 -W1 198.51.100.1 >/dev/null 2>&1; then
  echo "ERROR: external ping unexpectedly succeeded under policy drop" >&2
  exit 1
fi
bash '{CHECK}' --bridge waydroid0 --nft-table ml_drop_wd --json-out '{pre_chk_json}' || true

# Apply twice: idempotent coexistence rules inserted into user_fw drop chains (5 coexist rules total).
bash '{SETUP}' --apply --yes --no-sysctl --nft-table ml_drop_wd --state-dir '{self.tmpdir}/ds'
bash '{SETUP}' --apply --yes --no-sysctl --nft-table ml_drop_wd --state-dir '{self.tmpdir}/ds'
coexist_cnt="$(nft list table inet user_fw | grep -c 'marklinux-waydroid-coexist-')"
echo "COEXIST_COUNT=$coexist_cnt"
test "$coexist_cnt" = "5"

# Now BOTH gateway ping AND routed NAT external ping MUST SUCCEED through user_fw policy drop!
nsenter -t "$guest_pid" -n ping -c1 -W2 172.30.99.1 >/dev/null
nsenter -t "$guest_pid" -n ping -c1 -W2 198.51.100.1 >/dev/null
echo "DROP_COEXIST_PING=OK"

# Host checks confirm coexistence satisfied!
bash '{SETUP}' --check --no-sysctl --nft-table ml_drop_wd --state-dir '{self.tmpdir}/ds'
bash '{CHECK}' --bridge waydroid0 --nft-table ml_drop_wd --json-out '{post_chk_json}' || true

# Rollback MUST remove ml_drop_wd AND all coexist rules while preserving user_fw 100%!
bash '{SETUP}' --rollback --yes --no-sysctl --nft-table ml_drop_wd --state-dir '{self.tmpdir}/ds'
if nft list table inet ml_drop_wd >/dev/null 2>&1; then
  echo "ERROR: ml_drop_wd not removed" >&2
  exit 1
fi
after_user_fw="$(nft list table inet user_fw)"
if grep -q 'marklinux-waydroid' <<< "$after_user_fw"; then
  echo "ERROR: leftover marklinux-waydroid rule in user_fw" >&2
  exit 1
fi
grep -Fq 'policy drop;' <<< "$after_user_fw"
grep -Fq 'comment "user-keep-input"' <<< "$after_user_fw"
grep -Fq 'comment "user-keep-fwd"' <<< "$after_user_fw"

# After rollback, user_fw policy drop blocks guest external traffic again!
if nsenter -t "$guest_pid" -n ping -c1 -W1 198.51.100.1 >/dev/null 2>&1; then
  echo "ERROR: traffic still allowed after rollback" >&2
  exit 1
fi
echo "ROLLBACK_PRESERVED_USER_FW=OK"
""")
        self.assertEqual(res.returncode, 0, res.stdout + "\n" + res.stderr)
        self.assertIn("COEXIST_COUNT=5", res.stdout)
        self.assertIn("DROP_COEXIST_PING=OK", res.stdout)
        self.assertIn("ROLLBACK_PRESERVED_USER_FW=OK", res.stdout)

        pre = {c["layer"]: c["status"] for c in json.loads(pre_chk_json.read_text(encoding="utf-8"))["checks"]}
        post = {c["layer"]: c["status"] for c in json.loads(post_chk_json.read_text(encoding="utf-8"))["checks"]}
        self.assertEqual(pre["firewall_coexistence"], "FAIL")
        self.assertEqual(post["firewall_coexistence"], "PASS")
        self.assertEqual(post["nat_and_forward"], "PASS")

    def test_ufw_active_still_protects_inet_filter_policy_drop_table(self) -> None:
        fake_bin = self.tmpdir / "ufw_bin"
        fake_bin.mkdir()
        _write_executable(
            fake_bin / "ufw",
            """#!/usr/bin/env bash
if [[ "${1:-}" == "status" ]]; then
  echo "Status: active"
  echo "Anywhere on waydroid0 ALLOW IN Anywhere"
  exit 0
fi
exit 0
""",
        )
        chk_json = self.tmpdir / "ufw_inet_drop.json"
        res = _run_in_netns(f"""
set -euo pipefail
export PATH="{fake_bin}:$PATH"
ip link set lo up
ip link add waydroid0 type bridge
ip addr add 172.30.98.1/24 dev waydroid0
ip link set waydroid0 up
ip link add wan0 type dummy
ip addr add 10.207.0.2/24 dev wan0
ip link set wan0 up
ip route add default via 10.207.0.1 dev wan0

nft -f - <<'NFT'
table inet filter {{
  chain input {{
    type filter hook input priority 0; policy drop;
    iifname "lo" accept
  }}
  chain forward {{
    type filter hook forward priority 0; policy drop;
  }}
}}
NFT

# Even though ufw is active, table inet filter (family=inet, not ip) must NOT be skipped!
if bash '{SETUP}' --check --no-sysctl --nft-table ml_ufw_inet --state-dir '{self.tmpdir}/ufws'; then
  echo "ERROR: expected check to fail on unhandled inet filter drop chains" >&2
  exit 1
fi
bash '{SETUP}' --apply --yes --no-sysctl --nft-table ml_ufw_inet --state-dir '{self.tmpdir}/ufws'
coexist_cnt="$(nft list table inet filter | grep -c 'marklinux-waydroid-coexist-')"
test "$coexist_cnt" = "5"
bash '{SETUP}' --check --no-sysctl --nft-table ml_ufw_inet --state-dir '{self.tmpdir}/ufws'
bash '{CHECK}' --bridge waydroid0 --nft-table ml_ufw_inet --json-out '{chk_json}' || true
bash '{SETUP}' --rollback --yes --no-sysctl --nft-table ml_ufw_inet --state-dir '{self.tmpdir}/ufws'
""")
        self.assertEqual(res.returncode, 0, res.stdout + "\n" + res.stderr)
        by_layer = {c["layer"]: c for c in json.loads(chk_json.read_text(encoding="utf-8"))["checks"]}
        self.assertEqual(by_layer["firewall_coexistence"]["status"], "PASS")
        self.assertEqual(by_layer["nat_and_forward"]["status"], "PASS")


if __name__ == "__main__":
    unittest.main()
