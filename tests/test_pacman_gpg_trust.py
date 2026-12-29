#!/usr/bin/env python3
"""Automated regression tests for Pacman GPG trust chain, keyring bootstrap,
independent [marklinux-custom] trust, and anti-downgrade enforcement.

Covers all 9 required security and reliability scenarios strictly inside
builds/tmp/ (never touches /tmp, host /etc, or creates production signing keys):
  1. Official Arch package signature validation
  2. Unknown maintainer key handling (must fail as unknown trust)
  3. Missing keyring detection (fail-closed)
  4. Stale / unpopulated keyring and clock-skew detection (fail-closed)
  5. Clean keyring bootstrap via official Arch + Mark Linux distribution keyrings
  6. Custom repository ([marklinux-custom]) cryptographic signature verification
  7. Simultaneous official Arch + [marklinux-custom] repository policy & trust
  8. Package installation with strict signature checking enabled (native Arch)
  9. Installed target system keyring persistence & anti-SigLevel-downgrade guards
"""

from __future__ import annotations

import os
import pathlib
import re
import shutil
import subprocess
import sys
import unittest


ROOT = pathlib.Path(__file__).resolve().parents[1]
REPO_TMP = ROOT / "builds/tmp"
AIROOTFS = ROOT / "os/arch-base/profiles/desktop/airootfs"
BASE_AIROOTFS = ROOT / "os/arch-base/profiles/base/airootfs"
REPAIR_OVERLAY = AIROOTFS / "usr/local/bin/mark-pacman-keyring-repair"
REPAIR_MAINT = ROOT / "scripts/maintenance/repair-pacman-keyring.sh"
CUSTOM_REPO_DIR = ROOT / "builds/custom-repo/x86_64"
CUSTOM_KEYRING_DIR = AIROOTFS / "usr/share/pacman/keyrings"

sys.path.insert(0, str(ROOT / "installer/core"))
import install as installer_mod  # noqa: E402

HAS_PACMAN_KEY = shutil.which("pacman-key") is not None and shutil.which("pacman") is not None
HAS_ARCH_SYSTEM_KEYRING = (
    pathlib.Path("/usr/share/pacman/keyrings/archlinux.gpg").is_file()
    and pathlib.Path("/usr/share/pacman/keyrings/archlinux-trusted").is_file()
)


def _strip_comments(text: str) -> str:
    return "\n".join(
        line.split("#", 1)[0].strip()
        for line in text.splitlines()
        if line.split("#", 1)[0].strip()
    )


def _gpg_kill(homedir: pathlib.Path) -> None:
    if homedir.is_dir() and shutil.which("gpgconf"):
        subprocess.run(
            ["gpgconf", "--homedir", str(homedir), "--kill", "all"],
            capture_output=True,
            check=False,
        )


def _generate_ephemeral_test_key(homedir: pathlib.Path, name: str, email: str) -> str:
    """Create a disposable local-only test GPG key inside builds/tmp (never a release key)."""
    homedir.mkdir(parents=True, exist_ok=True)
    try:
        homedir.chmod(0o700)
    except OSError:
        pass
    batch = (
        "%echo Generating disposable test key\n"
        "%no-protection\n"
        "Key-Type: EDDSA\n"
        "Key-Curve: ed25519\n"
        "Key-Usage: cert,sign\n"
        f"Name-Real: {name}\n"
        f"Name-Email: {email}\n"
        "Expire-Date: 30d\n"
        "%commit\n"
    )
    proc = subprocess.run(
        ["gpg", "--homedir", str(homedir), "--batch", "--no-tty", "--gen-key"],
        input=batch,
        text=True,
        capture_output=True,
        check=False,
    )
    if proc.returncode != 0:
        raise AssertionError(f"Failed generating ephemeral test key: {proc.stderr}")
    colons = subprocess.check_output(
        ["gpg", "--homedir", str(homedir), "--batch", "--no-tty", "--with-colons", "--list-keys"],
        text=True,
    )
    for line in colons.splitlines():
        if line.startswith("fpr:"):
            return line.split(":")[9].upper()
    raise AssertionError("No fingerprint found for generated ephemeral test key")


class PacmanGpgTrustRegressionTests(unittest.TestCase):
    def setUp(self) -> None:
        # Keep homedir paths short (<80 bytes) so AF_UNIX S.gpg-agent sockets never exceed UNIX_PATH_MAX (108).
        short_id = self._testMethodName[:7]
        self.work = REPO_TMP / f"pg-{os.getpid()}-{short_id}"
        if self.work.exists():
            shutil.rmtree(self.work)
        self.work.mkdir(parents=True)
        self._gpg_dirs: list[pathlib.Path] = []

    def tearDown(self) -> None:
        for gd in self._gpg_dirs:
            _gpg_kill(gd)
        if self.work.exists():
            shutil.rmtree(self.work)

    def _make_valid_pacman_conf(self, *, with_custom_repo: bool = False) -> pathlib.Path:
        conf = self.work / "pacman.conf"
        lines = [
            "[options]",
            "Architecture = x86_64",
            "SigLevel = Required DatabaseOptional",
            "LocalFileSigLevel = Optional",
            "",
            "[core]",
            f"Include = {self.work / 'mirrorlist'}",
            "",
            "[extra]",
            f"Include = {self.work / 'mirrorlist'}",
            "",
        ]
        if with_custom_repo:
            lines += [
                "[marklinux-custom]",
                "SigLevel = Required DatabaseRequired",
                f"Server = file://{CUSTOM_REPO_DIR}",
                "",
            ]
        conf.write_text("\n".join(lines), encoding="utf-8")
        (self.work / "mirrorlist").write_text(
            "Server = https://geo.mirror.pkgbuild.com/$repo/os/$arch\n",
            encoding="utf-8",
        )
        return conf

    def _run_repair(self, *args: str) -> subprocess.CompletedProcess[str]:
        env = os.environ.copy()
        env["TMPDIR"] = str(REPO_TMP)
        return subprocess.run(
            ["bash", str(REPAIR_OVERLAY), *args],
            env=env,
            capture_output=True,
            text=True,
            check=False,
        )

    def _make_synthetic_keyrings_dir(self) -> tuple[pathlib.Path, str, str, pathlib.Path]:
        """Build isolated synthetic Arch-like + MarkLinux-like public keyrings (zero host side effects)."""
        src_dir = self.work / "keyrings"
        src_dir.mkdir(parents=True)

        # Master key certifies a maintainer key (synthetic Arch Web-of-Trust).
        master_home = self.work / "gen-master"
        self._gpg_dirs.append(master_home)
        master_fpr = _generate_ephemeral_test_key(master_home, "Test Arch Master", "master@test.invalid")

        maint_home = self.work / "gen-maint"
        self._gpg_dirs.append(maint_home)
        maint_fpr = _generate_ephemeral_test_key(maint_home, "Test Maintainer", "maint@test.invalid")
        maint_pub = subprocess.check_output(
            ["gpg", "--homedir", str(maint_home), "--batch", "--export", maint_fpr]
        )
        # Import maintainer pub into master_home and sign it with master key.
        subprocess.run(
            ["gpg", "--homedir", str(master_home), "--batch", "--import"],
            input=maint_pub,
            check=True,
            capture_output=True,
        )
        subprocess.run(
            [
                "gpg", "--homedir", str(master_home), "--batch", "--yes", "--no-tty",
                "--quick-sign-key", maint_fpr,
            ],
            check=True,
            capture_output=True,
        )
        arch_pub_bundle = subprocess.check_output(
            ["gpg", "--homedir", str(master_home), "--batch", "--export", master_fpr, maint_fpr]
        )
        (src_dir / "archlinux.gpg").write_bytes(arch_pub_bundle)
        (src_dir / "archlinux-trusted").write_text(f"{master_fpr}:5:\n", encoding="utf-8")
        (src_dir / "archlinux-revoked").write_text("", encoding="utf-8")

        # Independent custom repo key (NOT signed by Arch master!).
        if (CUSTOM_KEYRING_DIR / "marklinux.gpg").is_file() and (CUSTOM_KEYRING_DIR / "marklinux-trusted").is_file():
            shutil.copy2(CUSTOM_KEYRING_DIR / "marklinux.gpg", src_dir / "marklinux.gpg")
            shutil.copy2(CUSTOM_KEYRING_DIR / "marklinux-trusted", src_dir / "marklinux-trusted")
            (src_dir / "marklinux-revoked").write_text("", encoding="utf-8")
        return src_dir, master_fpr, maint_fpr, maint_home

    # --- Scenario 9 & Security Guard: Anti-SigLevel-Downgrade & Zero Private Keys ---
    def test_01_anti_downgrade_guards_and_parity_across_all_files(self) -> None:
        self.assertTrue(REPAIR_OVERLAY.is_file())
        self.assertTrue(REPAIR_MAINT.is_file())
        self.assertEqual(
            REPAIR_OVERLAY.read_bytes(),
            REPAIR_MAINT.read_bytes(),
            "repair-pacman-keyring.sh diverged from mark-pacman-keyring-repair",
        )
        syntax = subprocess.run(["bash", "-n", str(REPAIR_OVERLAY)], capture_output=True, text=True, check=False)
        self.assertEqual(syntax.returncode, 0, syntax.stderr)

        # Ensure repair tool and installer NEVER disable signature checks or blind-import/lsign unknown keys.
        repair_code = _strip_comments(REPAIR_OVERLAY.read_text(encoding="utf-8"))
        for forbidden in ("--skippgpcheck", "--recv-keys", "--lsign-key", "SigLevel = Never", "SigLevel=Never"):
            self.assertNotIn(forbidden, repair_code, f"Forbidden bypass token {forbidden!r} in repair tool")

        install_code = (ROOT / "installer/core/install.py").read_text(encoding="utf-8")
        self.assertEqual(
            (ROOT / "installer/core/install.py").read_bytes(),
            (AIROOTFS / "usr/share/marklinux/installer/install.py").read_bytes(),
        )
        self.assertNotIn("--skippgpcheck", install_code)
        self.assertNotIn("--recv-keys", install_code)

        # Desktop and base profiles must enable pacman-init.service and ship active HTTPS mirrors,
        # while NEVER containing a pre-initialized /etc/pacman.d/gnupg directory.
        for profile_root in (AIROOTFS, BASE_AIROOTFS):
            self.assertFalse(
                (profile_root / "etc/pacman.d/gnupg").exists(),
                f"Pre-initialized gnupg directory must never exist in {profile_root}",
            )
            unit = profile_root / "etc/systemd/system/pacman-init.service"
            link = profile_root / "etc/systemd/system/multi-user.target.wants/pacman-init.service"
            ml = profile_root / "etc/pacman.d/mirrorlist"
            self.assertTrue(unit.is_file(), f"missing {unit}")
            self.assertTrue(link.is_symlink(), f"missing {link}")
            self.assertEqual(os.readlink(link), "/etc/systemd/system/pacman-init.service")
            self.assertRegex(ml.read_text(encoding="utf-8"), r"(?m)^Server\s*=\s*https://")

    def test_02_repair_tool_rejects_disabled_or_weakened_siglevel_and_clock_skew(self) -> None:
        src_dir, _, _, _ = self._make_synthetic_keyrings_dir()
        gpgdir = self.work / "gnupg-policy"
        gpgdir.mkdir()

        for label, bad_text in (
            ("global_never", "[options]\nSigLevel = Never\n[core]\nInclude = /etc/pacman.d/mirrorlist\n"),
            ("global_trustall", "[options]\nSigLevel = Optional TrustAll\n[core]\nInclude = /etc/pacman.d/mirrorlist\n"),
            ("pkg_trustall", "[options]\nSigLevel = Required PackageTrustAll\n[core]\nInclude = /etc/pacman.d/mirrorlist\n"),
            ("db_trustall", "[options]\nSigLevel = Required DatabaseTrustAll\n[core]\nInclude = /etc/pacman.d/mirrorlist\n"),
            ("pkg_never", "[options]\nSigLevel = Required PackageNever\n[core]\nInclude = /etc/pacman.d/mirrorlist\n"),
            ("db_never", "[options]\nSigLevel = Required DatabaseNever\n[core]\nInclude = /etc/pacman.d/mirrorlist\n"),
            ("local_never", "[options]\nSigLevel = Required DatabaseOptional\nLocalFileSigLevel = Never\n"),
            ("local_pkg_never", "[options]\nSigLevel = Required DatabaseOptional\nLocalFileSigLevel = PackageNever\n"),
            ("missing_required", "[options]\nSigLevel = Optional\n"),
            ("last_wins_downgrade", "[options]\nSigLevel = Required DatabaseOptional\nSigLevel = Optional\n"),
            ("repo_downgrade", "[options]\nSigLevel = Required DatabaseOptional\n[core]\nSigLevel = Optional\n"),
            (
                "weak_custom",
                "[options]\nSigLevel = Required DatabaseOptional\n"
                "[marklinux-custom]\nSigLevel = Required DatabaseOptional\n",
            ),
            (
                "custom_pkg_trustall",
                "[options]\nSigLevel = Required DatabaseOptional\n"
                "[marklinux-custom]\nSigLevel = Required DatabaseRequired PackageTrustAll\n",
            ),
        ):
            with self.subTest(label=label):
                bad_conf = self.work / f"pacman-{label}.conf"
                bad_conf.write_text(bad_text, encoding="utf-8")
                res = self._run_repair(
                    "--verify-only",
                    "--gpgdir", str(gpgdir),
                    "--pacman-conf", str(bad_conf),
                    "--keyrings-dir", str(src_dir),
                    "--skip-root-check",
                    "--skip-clock-sync",
                )
                self.assertEqual(res.returncode, 10, f"expected exit 10 for {label}, got {res.returncode}: {res.stderr}")

        # Clock skew detection: require min_epoch in distant future (year 2100) -> must fail closed (exit 11).
        good_conf = self._make_valid_pacman_conf(with_custom_repo=True)
        res_clock = self._run_repair(
            "--verify-only",
            "--gpgdir", str(gpgdir),
            "--pacman-conf", str(good_conf),
            "--keyrings-dir", str(src_dir),
            "--min-epoch", "4102444800",
            "--skip-root-check",
            "--skip-clock-sync",
        )
        self.assertEqual(res_clock.returncode, 11, res_clock.stderr)
        self.assertIn("clock", res_clock.stderr.lower())

        # Private key block inside source keyrings dir -> must fail closed (exit 13).
        bad_kr = self.work / "keyrings-with-priv"
        shutil.copytree(src_dir, bad_kr)
        (bad_kr / "marklinux.gpg").write_text("-----BEGIN PGP PRIVATE KEY BLOCK-----\n", encoding="utf-8")
        res_priv = self._run_repair(
            "--verify-only",
            "--gpgdir", str(gpgdir),
            "--pacman-conf", str(good_conf),
            "--keyrings-dir", str(bad_kr),
            "--skip-root-check",
            "--skip-clock-sync",
        )
        self.assertEqual(res_priv.returncode, 13, res_priv.stderr)

        # Binary secret-key export inside marklinux.gpg -> must fail closed (exit 13).
        bad_bin_kr = self.work / "keyrings-bin-sec"
        shutil.copytree(src_dir, bad_bin_kr)
        sec_home = self.work / "gen-sec"
        self._gpg_dirs.append(sec_home)
        sec_fpr = _generate_ephemeral_test_key(sec_home, "Leak Test", "leak@test.invalid")
        sec_blob = subprocess.check_output(
            ["gpg", "--homedir", str(sec_home), "--batch", "--export-secret-keys", sec_fpr]
        )
        (bad_bin_kr / "marklinux.gpg").write_bytes(sec_blob)
        res_bin = self._run_repair(
            "--verify-only",
            "--gpgdir", str(gpgdir),
            "--pacman-conf", str(good_conf),
            "--keyrings-dir", str(bad_bin_kr),
            "--skip-root-check",
            "--skip-clock-sync",
        )
        self.assertEqual(res_bin.returncode, 13, res_bin.stderr)

        # Trust-domain fingerprint overlap between archlinux-trusted and marklinux-trusted -> exit 13!
        overlap_kr = self.work / "keyrings-overlap"
        shutil.copytree(src_dir, overlap_kr)
        master_line = (overlap_kr / "archlinux-trusted").read_text(encoding="utf-8").splitlines()[0]
        (overlap_kr / "marklinux-trusted").write_text(master_line + "\n", encoding="utf-8")
        res_overlap = self._run_repair(
            "--verify-only",
            "--gpgdir", str(gpgdir),
            "--pacman-conf", str(good_conf),
            "--keyrings-dir", str(overlap_kr),
            "--skip-root-check",
            "--skip-clock-sync",
        )
        self.assertEqual(res_overlap.returncode, 13, res_overlap.stderr)
        self.assertIn("overlap", res_overlap.stderr.lower())

        # safe_reset_gpgdir must refuse dangerous paths (/etc) and symlinks -> exit 5!
        if shutil.which("pacman-key"):
            res_unsafe = self._run_repair(
                "--force-reinit",
                "--gpgdir", "/etc",
                "--pacman-conf", str(good_conf),
                "--keyrings-dir", str(src_dir),
                "--skip-root-check",
                "--skip-clock-sync",
            )
            self.assertEqual(res_unsafe.returncode, 5, res_unsafe.stderr)
            sym_gpg = self.work / "sym-gpg"
            sym_gpg.symlink_to(gpgdir)
            res_sym = self._run_repair(
                "--force-reinit",
                "--gpgdir", str(sym_gpg),
                "--pacman-conf", str(good_conf),
                "--keyrings-dir", str(src_dir),
                "--skip-root-check",
                "--skip-clock-sync",
            )
            self.assertEqual(res_sym.returncode, 5, res_sym.stderr)

    # --- Scenario 3 & 4: Missing Keyring & Stale/Unpopulated Keyring Detection ---
    def test_03_missing_and_stale_unpopulated_keyring_detection(self) -> None:
        src_dir, _, _, _ = self._make_synthetic_keyrings_dir()
        conf = self._make_valid_pacman_conf(with_custom_repo=True)

        # 3a. Missing /etc/pacman.d/gnupg -> exit 20
        missing_gpgdir = self.work / "does-not-exist-gnupg"
        res_missing = self._run_repair(
            "--verify-only",
            "--gpgdir", str(missing_gpgdir),
            "--pacman-conf", str(conf),
            "--keyrings-dir", str(src_dir),
            "--skip-root-check",
            "--skip-clock-sync",
        )
        self.assertEqual(res_missing.returncode, 20, res_missing.stderr)

        # 3b. Auto-created gnupg with imported public key but NO local secret key -> exit 22
        uninit_gpgdir = self.work / "uninit-gnupg"
        self._gpg_dirs.append(uninit_gpgdir)
        uninit_gpgdir.mkdir()
        subprocess.run(
            ["gpg", "--homedir", str(uninit_gpgdir), "--batch", "--import", str(src_dir / "archlinux.gpg")],
            check=True,
            capture_output=True,
        )
        subprocess.run(
            ["gpg", "--homedir", str(uninit_gpgdir), "--batch", "--check-trustdb"],
            check=True,
            capture_output=True,
        )
        res_uninit = self._run_repair(
            "--verify-only",
            "--gpgdir", str(uninit_gpgdir),
            "--pacman-conf", str(conf),
            "--keyrings-dir", str(src_dir),
            "--skip-root-check",
            "--skip-clock-sync",
        )
        self.assertEqual(res_uninit.returncode, 22, res_uninit.stderr)

        # 4. Stale / initialized-but-unpopulated keyring (exact 'unknown trust' state!):
        # Local master key exists, maintainer key imported, Arch master keys NOT populated/trusted -> exit 23!
        stale_gpgdir = self.work / "stale-gnupg"
        self._gpg_dirs.append(stale_gpgdir)
        _generate_ephemeral_test_key(stale_gpgdir, "Pacman Local Master", "pacman@localhost")
        subprocess.run(
            ["gpg", "--homedir", str(stale_gpgdir), "--batch", "--import", str(src_dir / "archlinux.gpg")],
            check=True,
            capture_output=True,
        )
        subprocess.run(
            ["gpg", "--homedir", str(stale_gpgdir), "--batch", "--check-trustdb"],
            check=True,
            capture_output=True,
        )
        res_stale = self._run_repair(
            "--verify-only",
            "--gpgdir", str(stale_gpgdir),
            "--pacman-conf", str(conf),
            "--keyrings-dir", str(src_dir),
            "--skip-root-check",
            "--skip-clock-sync",
        )
        self.assertEqual(res_stale.returncode, 23, res_stale.stderr)
        self.assertIn("not locally trusted", res_stale.stderr)

    # --- Scenario 2: Unknown Maintainer Key Handling (Must NOT be trusted!) ---
    def test_04_unknown_maintainer_signature_is_rejected_even_with_valid_keyring(self) -> None:
        src_dir, master_fpr, maint_fpr, maint_home = self._make_synthetic_keyrings_dir()
        # Generate an unknown uncertified signer key (NOT signed by Arch master, NOT in marklinux-trusted).
        rogue_home = self.work / "gen-rogue"
        self._gpg_dirs.append(rogue_home)
        rogue_fpr = _generate_ephemeral_test_key(rogue_home, "Unknown Rogue Maintainer", "rogue@untrusted.invalid")

        payload = self.work / "sample.pkg.tar.zst"
        payload.write_bytes(b"synthetic-package-payload-v1")
        rogue_sig = self.work / "sample.pkg.tar.zst.sig"
        subprocess.run(
            [
                "gpg", "--homedir", str(rogue_home), "--batch", "--yes", "--no-tty",
                "--detach-sign", "--output", str(rogue_sig), str(payload),
            ],
            check=True,
            capture_output=True,
        )
        good_sig = self.work / "sample-good.pkg.tar.zst.sig"
        subprocess.run(
            [
                "gpg", "--homedir", str(maint_home), "--batch", "--yes", "--no-tty",
                "--detach-sign", "--output", str(good_sig), str(payload),
            ],
            check=True,
            capture_output=True,
        )

        # Build a trusted verification keyring containing ONLY local master + locally signed Arch master + Arch keys.
        verify_gpg = self.work / "verify-gpg"
        self._gpg_dirs.append(verify_gpg)
        _generate_ephemeral_test_key(verify_gpg, "Local Trust Anchor", "local@marklinux")
        subprocess.run(
            ["gpg", "--homedir", str(verify_gpg), "--batch", "--import", str(src_dir / "archlinux.gpg")],
            check=True,
            capture_output=True,
        )
        subprocess.run(
            [
                "gpg", "--homedir", str(verify_gpg), "--batch", "--yes", "--no-tty",
                "--quick-lsign-key", master_fpr,
            ],
            check=True,
            capture_output=True,
        )
        subprocess.run(
            ["gpg", "--homedir", str(verify_gpg), "--batch", "--import-ownertrust"],
            input=f"{master_fpr}:5:\n",
            text=True,
            check=True,
            capture_output=True,
        )
        # Also import rogue public key WITHOUT certifying it (simulates WKD/on-demand import of unknown key!).
        rogue_pub = subprocess.check_output(["gpg", "--homedir", str(rogue_home), "--batch", "--export", rogue_fpr])
        subprocess.run(
            ["gpg", "--homedir", str(verify_gpg), "--batch", "--import"],
            input=rogue_pub,
            check=True,
            capture_output=True,
        )
        subprocess.run(
            ["gpg", "--homedir", str(verify_gpg), "--batch", "--check-trustdb"],
            check=True,
            capture_output=True,
        )

        # Certified maintainer signature MUST reach TRUST_FULLY.
        good_proc = subprocess.run(
            ["gpg", "--homedir", str(verify_gpg), "--batch", "--status-fd=1", "--verify", str(good_sig), str(payload)],
            capture_output=True,
            text=True,
            check=False,
        )
        self.assertEqual(good_proc.returncode, 0, good_proc.stderr)
        self.assertIn("[GNUPG:] TRUST_FULLY", good_proc.stdout)

        # Unknown maintainer signature MUST stay TRUST_UNDEFINED (unknown trust) and NEVER TRUST_FULLY!
        rogue_proc = subprocess.run(
            ["gpg", "--homedir", str(verify_gpg), "--batch", "--status-fd=1", "--verify", str(rogue_sig), str(payload)],
            capture_output=True,
            text=True,
            check=False,
        )
        self.assertIn("[GNUPG:] TRUST_UNDEFINED", rogue_proc.stdout)
        self.assertNotIn("[GNUPG:] TRUST_FULLY", rogue_proc.stdout)
        self.assertNotIn("[GNUPG:] TRUST_ULTIMATE", rogue_proc.stdout)

    def test_04b_trust_domain_isolation_and_stale_maintainer_negative_paths(self) -> None:
        """Exercise fail-closed exits 24 (0 trusted maintainers), 25 (untrusted custom key),
        and 26 (Arch-master cross-signed custom key) cleanly offline on any host."""
        conf = self._make_valid_pacman_conf(with_custom_repo=True)

        # Build isolated Arch master, Arch maintainer, and separate Mark Linux custom key.
        m_home = self.work / "m"
        self._gpg_dirs.append(m_home)
        master_fpr = _generate_ephemeral_test_key(m_home, "Iso Arch Master", "imaster@test.invalid")

        k_home = self.work / "k"
        self._gpg_dirs.append(k_home)
        maint_fpr = _generate_ephemeral_test_key(k_home, "Iso Arch Maint", "imaint@test.invalid")
        maint_pub = subprocess.check_output(["gpg", "--homedir", str(k_home), "--batch", "--export", maint_fpr])

        c_home = self.work / "c"
        self._gpg_dirs.append(c_home)
        custom_fpr = _generate_ephemeral_test_key(c_home, "Iso Custom Key", "icustom@test.invalid")
        custom_pub = subprocess.check_output(["gpg", "--homedir", str(c_home), "--batch", "--export", custom_fpr])

        # Case A (exit 24): Arch master trusted, ZERO maintainers certified by master!
        kr_no_maint = self.work / "kr-nomaint"
        kr_no_maint.mkdir()
        master_pub = subprocess.check_output(["gpg", "--homedir", str(m_home), "--batch", "--export", master_fpr])
        (kr_no_maint / "archlinux.gpg").write_bytes(master_pub + maint_pub)
        (kr_no_maint / "archlinux-trusted").write_text(f"{master_fpr}:5:\n", encoding="utf-8")
        (kr_no_maint / "archlinux-revoked").write_text("", encoding="utf-8")

        g24 = self.work / "g24"
        self._gpg_dirs.append(g24)
        _generate_ephemeral_test_key(g24, "Local Anchor 24", "local24@test.invalid")
        subprocess.run(["gpg", "--homedir", str(g24), "--batch", "--import", str(kr_no_maint / "archlinux.gpg")], check=True, capture_output=True)
        subprocess.run(["gpg", "--homedir", str(g24), "--batch", "--yes", "--no-tty", "--quick-lsign-key", master_fpr], check=True, capture_output=True)
        subprocess.run(["gpg", "--homedir", str(g24), "--batch", "--import-ownertrust"], input=f"{master_fpr}:5:\n", text=True, check=True, capture_output=True)
        subprocess.run(["gpg", "--homedir", str(g24), "--batch", "--check-trustdb"], check=True, capture_output=True)

        r24 = self._run_repair(
            "--verify-only", "--gpgdir", str(g24), "--pacman-conf", str(conf),
            "--keyrings-dir", str(kr_no_maint), "--skip-root-check", "--skip-clock-sync",
        )
        self.assertEqual(r24.returncode, 24, r24.stderr)

        # Now certify maintainer with Arch master for Cases B & C.
        subprocess.run(["gpg", "--homedir", str(m_home), "--batch", "--import"], input=maint_pub, check=True, capture_output=True)
        subprocess.run(["gpg", "--homedir", str(m_home), "--batch", "--yes", "--no-tty", "--quick-sign-key", maint_fpr], check=True, capture_output=True)
        certified_arch = subprocess.check_output(["gpg", "--homedir", str(m_home), "--batch", "--export", master_fpr, maint_fpr])

        # Case B (exit 25): Arch keyring fully valid, Mark Linux custom key NOT imported/trusted!
        kr_ml = self.work / "kr-ml"
        kr_ml.mkdir()
        (kr_ml / "archlinux.gpg").write_bytes(certified_arch)
        (kr_ml / "archlinux-trusted").write_text(f"{master_fpr}:5:\n", encoding="utf-8")
        (kr_ml / "archlinux-revoked").write_text("", encoding="utf-8")
        (kr_ml / "marklinux.gpg").write_bytes(custom_pub)
        (kr_ml / "marklinux-trusted").write_text(f"{custom_fpr}:4:\n", encoding="utf-8")
        (kr_ml / "marklinux-revoked").write_text("", encoding="utf-8")

        g25 = self.work / "g25"
        self._gpg_dirs.append(g25)
        _generate_ephemeral_test_key(g25, "Local Anchor 25", "local25@test.invalid")
        subprocess.run(["gpg", "--homedir", str(g25), "--batch", "--import", str(kr_ml / "archlinux.gpg")], check=True, capture_output=True)
        subprocess.run(["gpg", "--homedir", str(g25), "--batch", "--yes", "--no-tty", "--quick-lsign-key", master_fpr], check=True, capture_output=True)
        subprocess.run(["gpg", "--homedir", str(g25), "--batch", "--import-ownertrust"], input=f"{master_fpr}:5:\n", text=True, check=True, capture_output=True)
        subprocess.run(["gpg", "--homedir", str(g25), "--batch", "--check-trustdb"], check=True, capture_output=True)

        r25 = self._run_repair(
            "--verify-only", "--gpgdir", str(g25), "--pacman-conf", str(conf),
            "--keyrings-dir", str(kr_ml), "--skip-root-check", "--skip-clock-sync",
        )
        self.assertEqual(r25.returncode, 25, r25.stderr)

        # Case C (exit 26): Mark Linux custom key cross-signed by Arch master -> trust domain violation!
        subprocess.run(["gpg", "--homedir", str(m_home), "--batch", "--import"], input=custom_pub, check=True, capture_output=True)
        subprocess.run(["gpg", "--homedir", str(m_home), "--batch", "--yes", "--no-tty", "--quick-sign-key", custom_fpr], check=True, capture_output=True)
        cross_custom_pub = subprocess.check_output(["gpg", "--homedir", str(m_home), "--batch", "--export", custom_fpr])
        (kr_ml / "marklinux.gpg").write_bytes(cross_custom_pub)
        subprocess.run(["gpg", "--homedir", str(g25), "--batch", "--import", str(kr_ml / "marklinux.gpg")], check=True, capture_output=True)
        subprocess.run(["gpg", "--homedir", str(g25), "--batch", "--yes", "--no-tty", "--quick-lsign-key", custom_fpr], check=True, capture_output=True)
        subprocess.run(["gpg", "--homedir", str(g25), "--batch", "--check-trustdb"], check=True, capture_output=True)

        r26 = self._run_repair(
            "--verify-only", "--gpgdir", str(g25), "--pacman-conf", str(conf),
            "--keyrings-dir", str(kr_ml), "--skip-root-check", "--skip-clock-sync",
        )
        self.assertEqual(r26.returncode, 26, r26.stderr)
        self.assertIn("cross-signed", r26.stderr.lower())

    # --- Scenarios 1, 5, 6, 7, 8 (Native Arch pacman-key + real Arch + real [marklinux-custom]) ---
    @unittest.skipUnless(
        HAS_PACMAN_KEY and HAS_ARCH_SYSTEM_KEYRING,
        "Requires native Arch Linux pacman-key + /usr/share/pacman/keyrings/archlinux.gpg",
    )
    def test_05_native_arch_bootstrap_dual_repo_trust_and_signed_install(self) -> None:
        # Stage combined source keyrings dir containing real official Arch keyring + real Mark Linux public keyring.
        src_keyrings = self.work / "combined-keyrings"
        src_keyrings.mkdir(parents=True)
        for name in ("archlinux.gpg", "archlinux-trusted", "archlinux-revoked"):
            shutil.copy2(pathlib.Path("/usr/share/pacman/keyrings") / name, src_keyrings / name)
        for name in ("marklinux.gpg", "marklinux-trusted", "marklinux-revoked"):
            shutil.copy2(CUSTOM_KEYRING_DIR / name, src_keyrings / name)

        conf = self._make_valid_pacman_conf(with_custom_repo=True)
        gpgdir = self.work / "live-gnupg"
        self._gpg_dirs.append(gpgdir)

        # 5a. Initial --verify-only must fail closed (missing gpgdir).
        pre = self._run_repair(
            "--verify-only",
            "--gpgdir", str(gpgdir),
            "--pacman-conf", str(conf),
            "--keyrings-dir", str(src_keyrings),
            "--skip-root-check",
            "--skip-clock-sync",
        )
        self.assertEqual(pre.returncode, 20)

        # 5b. Run --boot-init to bootstrap official Arch + independent Mark Linux custom keyring.
        boot1 = self._run_repair(
            "--boot-init",
            "--gpgdir", str(gpgdir),
            "--pacman-conf", str(conf),
            "--keyrings-dir", str(src_keyrings),
            "--skip-root-check",
            "--skip-clock-sync",
        )
        self.assertEqual(boot1.returncode, 0, f"stdout={boot1.stdout}\nstderr={boot1.stderr}")
        self.assertIn("TRUST_VERIFIED", boot1.stdout)
        self.assertIn("marklinux_enabled=1", boot1.stdout)

        # 5c. Second --boot-init must be a fast idempotent no-op.
        boot2 = self._run_repair(
            "--boot-init",
            "--gpgdir", str(gpgdir),
            "--pacman-conf", str(conf),
            "--keyrings-dir", str(src_keyrings),
            "--skip-root-check",
            "--skip-clock-sync",
        )
        self.assertEqual(boot2.returncode, 0, boot2.stderr)
        self.assertIn("skipping re-init", boot2.stdout)

        # 5d. Verify Jan Alexander Steffens (heftig) official Arch signing key reaches FULL trust!
        heftig_fpr = "83BC8889351B5DEBBB68416EB8AC08600F108CDF"
        heftig_colons = subprocess.check_output(
            ["gpg", "--homedir", str(gpgdir), "--batch", "--no-tty", "--with-colons", "--list-keys", heftig_fpr],
            text=True,
        )
        self.assertTrue(
            any(line.startswith("pub:f:") for line in heftig_colons.splitlines()),
            f"Expected heftig ({heftig_fpr}) to have FULL validity (pub:f:), got:\n{heftig_colons}",
        )

        # 5e. Verify Mark Linux custom signing key reaches FULL trust AND real [marklinux-custom] DB/pkg sigs verify!
        ml_fpr = "CBEFE99BB25746A8D6B19D7338E5507BA2570E73"
        ml_colons = subprocess.check_output(
            ["gpg", "--homedir", str(gpgdir), "--batch", "--no-tty", "--with-colons", "--list-keys", ml_fpr],
            text=True,
        )
        self.assertTrue(
            any(line.startswith("pub:f:") for line in ml_colons.splitlines()),
            f"Expected Mark Linux key ({ml_fpr}) to have FULL validity (pub:f:), got:\n{ml_colons}",
        )
        db_verify = subprocess.run(
            [
                "gpg", "--homedir", str(gpgdir), "--batch", "--no-tty", "--status-fd=1",
                "--verify",
                str(CUSTOM_REPO_DIR / "marklinux-custom.db.tar.zst.sig"),
                str(CUSTOM_REPO_DIR / "marklinux-custom.db.tar.zst"),
            ],
            capture_output=True,
            text=True,
            check=False,
        )
        self.assertEqual(db_verify.returncode, 0, db_verify.stderr)
        self.assertIn("[GNUPG:] VALIDSIG", db_verify.stdout)
        self.assertIn("[GNUPG:] TRUST_FULLY", db_verify.stdout)

        # 5f. Real pacman isolated DB sync + signature-enforced install from [marklinux-custom] (SigLevel=Required DatabaseRequired)!
        iso_root = self.work / "pacman-root"
        iso_db = iso_root / "var/lib/pacman"
        iso_cache = iso_root / "var/cache/pacman/pkg"
        iso_db.mkdir(parents=True)
        iso_cache.mkdir(parents=True)
        custom_only_conf = self.work / "pacman-custom-only.conf"
        custom_only_conf.write_text(
            "[options]\n"
            "Architecture = x86_64\n"
            "SigLevel = Required DatabaseOptional\n"
            "LocalFileSigLevel = Required\n"
            "DisableSandbox\n"
            "\n"
            "[marklinux-custom]\n"
            "SigLevel = Required DatabaseRequired\n"
            f"Server = file://{CUSTOM_REPO_DIR}\n",
            encoding="utf-8",
        )
        sync_proc = subprocess.run(
            [
                "pacman",
                "--config", str(custom_only_conf),
                "--root", str(iso_root),
                "--dbpath", str(iso_db),
                "--cachedir", str(iso_cache),
                "--gpgdir", str(gpgdir),
                "--noconfirm",
                "-Sy",
            ],
            capture_output=True,
            text=True,
            check=False,
        )
        self.assertEqual(sync_proc.returncode, 0, f"pacman -Sy failed:\n{sync_proc.stdout}\n{sync_proc.stderr}")

        # Install ttf-readex-pro (pure font pkg with zero deps) with Required DatabaseRequired signature enforcement!
        inst_proc = subprocess.run(
            [
                "pacman",
                "--config", str(custom_only_conf),
                "--root", str(iso_root),
                "--dbpath", str(iso_db),
                "--cachedir", str(iso_cache),
                "--gpgdir", str(gpgdir),
                "--noconfirm",
                "-S", "ttf-readex-pro",
            ],
            capture_output=True,
            text=True,
            check=False,
        )
        self.assertEqual(inst_proc.returncode, 0, f"pacman -S ttf-readex-pro failed:\n{inst_proc.stdout}\n{inst_proc.stderr}")
        q_proc = subprocess.run(
            ["pacman", "--dbpath", str(iso_db), "-Q", "ttf-readex-pro"],
            capture_output=True,
            text=True,
            check=False,
        )
        self.assertEqual(q_proc.returncode, 0, q_proc.stderr)
        self.assertIn("ttf-readex-pro", q_proc.stdout)

        # 5g. Tampering 1 byte in-place (preserving exact byte length) MUST fail pacman PGP signature verification!
        tampered_repo = self.work / "tampered-repo"
        shutil.copytree(CUSTOM_REPO_DIR, tampered_repo, symlinks=True)
        pkg_path = next(tampered_repo.glob("ttf-readex-pro-*.pkg.tar.zst"))
        raw_bytes = bytearray(pkg_path.read_bytes())
        raw_bytes[-1] ^= 0xFF
        pkg_path.write_bytes(bytes(raw_bytes))
        tampered_conf = self.work / "pacman-tampered.conf"
        tampered_conf.write_text(
            custom_only_conf.read_text(encoding="utf-8").replace(str(CUSTOM_REPO_DIR), str(tampered_repo)),
            encoding="utf-8",
        )
        t_root = self.work / "pacman-tampered-root"
        t_db = t_root / "var/lib/pacman"
        t_cache = t_root / "var/cache/pacman/pkg"
        t_db.mkdir(parents=True)
        t_cache.mkdir(parents=True)
        bad_inst = subprocess.run(
            [
                "pacman",
                "--config", str(tampered_conf),
                "--root", str(t_root),
                "--dbpath", str(t_db),
                "--cachedir", str(t_cache),
                "--gpgdir", str(gpgdir),
                "--noconfirm",
                "-Sy", "ttf-readex-pro",
            ],
            capture_output=True,
            text=True,
            check=False,
        )
        self.assertNotEqual(bad_inst.returncode, 0, "Tampered package MUST be rejected by pacman GPG verification!")
        self.assertRegex(
            bad_inst.stdout + bad_inst.stderr,
            r"(invalid or corrupted package|PGP signature|signature)",
        )


if __name__ == "__main__":
    unittest.main()
