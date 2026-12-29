#!/usr/bin/env python3
"""Comprehensive verification and fail-closed negative tests for the Native Arch x86_64 handoff.

Operates strictly inside builds/tmp/ (zero /tmp writes, zero GPG private key generation,
zero host modifications, zero network access).
"""

from __future__ import annotations

import hashlib
import importlib.util
import json
import os
import pathlib
import shutil
import subprocess
import sys
import unittest


ROOT = pathlib.Path(__file__).resolve().parents[1]
REAL_HANDOFF = ROOT / "builds/handoff/native-arch-x86_64"
VALIDATOR_PY = ROOT / "scripts/build/verify_native_arch_handoff.py"
VALIDATOR_SH = ROOT / "scripts/build/verify-native-arch-handoff.sh"
KEYRING_HELPER_SH = REAL_HANDOFF / "signing/operator-keyring-helper.sh"
VERIFY_ISO_SH = REAL_HANDOFF / "iso/verify-built-iso.sh"
REPO_TMP = ROOT / "builds/tmp"


def load_validator_module():
    spec = importlib.util.spec_from_file_location("verify_native_arch_handoff", VALIDATOR_PY)
    assert spec and spec.loader
    mod = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(mod)
    return mod


VALIDATOR = load_validator_module()


def refresh_bundle_digests(handoff_dir: pathlib.Path) -> None:
    """Recompute HANDOFF_MANIFEST.json bundle_files and SHA256SUMS for a mutated negative-test copy."""
    manifest_path = handoff_dir / "HANDOFF_MANIFEST.json"
    if manifest_path.is_file():
        manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
        bundle_files = []
        for p in sorted(handoff_dir.rglob("*")):
            if not p.is_file():
                continue
            rel = p.relative_to(handoff_dir).as_posix()
            if rel in ("HANDOFF_MANIFEST.json", "SHA256SUMS"):
                continue
            bundle_files.append(
                {
                    "path": rel,
                    "size_bytes": p.stat().st_size,
                    "sha256": VALIDATOR.sha256_file(p),
                }
            )
        manifest["bundle_files"] = bundle_files
        manifest_path.write_text(json.dumps(manifest, indent=2) + "\n", encoding="utf-8")

    sha_lines = []
    for p in sorted(handoff_dir.rglob("*")):
        if not p.is_file():
            continue
        rel = p.relative_to(handoff_dir).as_posix()
        if rel == "SHA256SUMS":
            continue
        sha_lines.append(f"{VALIDATOR.sha256_file(p)}  {rel}")
    (handoff_dir / "SHA256SUMS").write_text("\n".join(sha_lines) + "\n", encoding="utf-8")


class NativeArchHandoffValidationTests(unittest.TestCase):
    _base_snapshot: dict[str, bytes] = {}
    _base_digests: dict[str, str] = {}

    @classmethod
    def setUpClass(cls) -> None:
        REPO_TMP.mkdir(parents=True, exist_ok=True)
        cls._shared_dir = REPO_TMP / f"test-handoff-shared-{os.getpid()}"
        if cls._shared_dir.exists():
            shutil.rmtree(cls._shared_dir)
        shutil.copytree(REAL_HANDOFF, cls._shared_dir)
        lock_path = cls._shared_dir / "dependency-lock.json"
        lock = json.loads(lock_path.read_text(encoding="utf-8"))
        lock["project_artifacts"] = [
            a for a in lock["project_artifacts"] if a["name"] != "archlinux-bootstrap-cache"
        ]
        lock["counts"]["project_artifacts"] = len(lock["project_artifacts"])
        lock_path.write_text(json.dumps(lock, indent=2) + "\n", encoding="utf-8")
        refresh_bundle_digests(cls._shared_dir)
        VALIDATOR.validate_handoff(ROOT, cls._shared_dir)
        cls._base_snapshot = {
            p.relative_to(cls._shared_dir).as_posix(): p.read_bytes()
            for p in sorted(cls._shared_dir.rglob("*"))
            if p.is_file()
        }
        cls._base_digests = {
            rel: hashlib.sha256(blob).hexdigest()
            for rel, blob in cls._base_snapshot.items()
        }

    @classmethod
    def tearDownClass(cls) -> None:
        if getattr(cls, "_shared_dir", None) and cls._shared_dir.exists():
            shutil.rmtree(cls._shared_dir)

    def setUp(self) -> None:
        REPO_TMP.mkdir(parents=True, exist_ok=True)
        self.work = REPO_TMP / f"test-handoff-{os.getpid()}-{self._testMethodName}"
        if self.work.exists():
            shutil.rmtree(self.work)
        self.work.mkdir(parents=True)

    def tearDown(self) -> None:
        if self.work.exists():
            shutil.rmtree(self.work)

    def _clone_fast_fixture(self) -> pathlib.Path:
        """Reset the shared negative-test directory in-place (touching only changed/extra paths)."""
        dest = self._shared_dir
        existing = {
            p.relative_to(dest).as_posix(): p
            for p in sorted(dest.rglob("*"), reverse=True)
        }
        for rel, p in existing.items():
            if p.is_file() or p.is_symlink():
                if rel not in self._base_snapshot or p.read_bytes() != self._base_snapshot[rel]:
                    p.unlink()
            elif p.is_dir():
                if not any(b.startswith(rel + "/") for b in self._base_snapshot):
                    shutil.rmtree(p)
        for rel, blob in self._base_snapshot.items():
            target = dest / rel
            if not target.is_file():
                target.parent.mkdir(parents=True, exist_ok=True)
                target.write_bytes(blob)
        return dest

    def _assert_fails(self, handoff_dir: pathlib.Path, expected_substring: str) -> None:
        with self.assertRaises(VALIDATOR.HandoffValidationError) as ctx:
            VALIDATOR.validate_handoff(ROOT, handoff_dir)
        self.assertIn(expected_substring, str(ctx.exception))

    def test_real_handoff_bundle_passes_cli_validator(self) -> None:
        env = os.environ.copy()
        env["TMPDIR"] = str(REPO_TMP)
        proc = subprocess.run(
            ["bash", str(VALIDATOR_SH)],
            env=env,
            capture_output=True,
            text=True,
            check=False,
        )
        self.assertEqual(proc.returncode, 0, proc.stdout + proc.stderr)
        self.assertIn("PASS native-arch-x86_64 handoff validation", proc.stdout)

    def test_rejects_missing_dependency_lock_manifest(self) -> None:
        fixture = self._clone_fast_fixture()
        (fixture / "dependency-lock.json").unlink()
        self._assert_fails(fixture, "Required handoff file missing, empty, or symlink: dependency-lock.json")

    def test_rejects_missing_or_corrupted_sha256sums_and_missing_lock_sha256(self) -> None:
        # 1. File modified without updating SHA256SUMS
        fixture = self._clone_fast_fixture()
        readme = fixture / "README.md"
        readme.write_text(readme.read_text(encoding="utf-8") + "\n<!-- tampered -->\n", encoding="utf-8")
        self._assert_fails(fixture, "SHA256SUMS mismatch for README.md")

        # 2. Missing / placeholder all-zero sha256 inside dependency-lock.json
        fixture2 = self._clone_fast_fixture()
        lock_p = fixture2 / "dependency-lock.json"
        lock = json.loads(lock_p.read_text(encoding="utf-8"))
        lock["official_arch_packages"][0]["sha256"] = "0" * 64
        lock_p.write_text(json.dumps(lock, indent=2) + "\n", encoding="utf-8")
        refresh_bundle_digests(fixture2)
        self._assert_fails(fixture2, "Missing or invalid SHA-256 in official_arch_packages")

    def test_rejects_source_pin_mismatch_aur_commit_and_pkgbuild_hash(self) -> None:
        # 1. AUR commit pin diverges from os/custom-repo/packages.json
        fixture = self._clone_fast_fixture()
        lock_p = fixture / "dependency-lock.json"
        lock = json.loads(lock_p.read_text(encoding="utf-8"))
        lock["aur_packages"][0]["source_ref"] = "a" * 40
        lock_p.write_text(json.dumps(lock, indent=2) + "\n", encoding="utf-8")
        refresh_bundle_digests(fixture)
        self._assert_fails(fixture, "AUR commit pin mismatch")

        # 2. Vendored PKGBUILD tampered
        fixture2 = self._clone_fast_fixture()
        pb = fixture2 / "aur/pkgbuilds/wlogout/PKGBUILD"
        pb.write_text(pb.read_text(encoding="utf-8") + "\n# tampered\n", encoding="utf-8")
        refresh_bundle_digests(fixture2)
        self._assert_fails(fixture2, "Vendored PKGBUILD directory files/hashes mismatch for wlogout")

    def test_rejects_untrusted_host_or_non_https_url(self) -> None:
        # 1. Untrusted HTTPS domain
        fixture = self._clone_fast_fixture()
        readme = fixture / "README.md"
        readme.write_text(
            readme.read_text(encoding="utf-8") + "\nMirror: https://untrusted-mirror.example.org/arch/pkg.tar.zst\n",
            encoding="utf-8",
        )
        refresh_bundle_digests(fixture)
        self._assert_fails(fixture, "Untrusted/unapproved URL host 'untrusted-mirror.example.org'")

        # 2. Non-HTTPS http:// URL even on an approved domain
        fixture2 = self._clone_fast_fixture()
        readme2 = fixture2 / "README.md"
        readme2.write_text(
            readme2.read_text(encoding="utf-8") + "\nPlain HTTP: http://geo.mirror.pkgbuild.com/core/os/x86_64/\n",
            encoding="utf-8",
        )
        refresh_bundle_digests(fixture2)
        self._assert_fails(fixture2, "Insecure or non-HTTPS URL")

        # 3. Attempting to smuggle an unapproved host into HANDOFF_MANIFEST.json allowed_url_hosts
        fixture3 = self._clone_fast_fixture()
        mp = fixture3 / "HANDOFF_MANIFEST.json"
        m = json.loads(mp.read_text(encoding="utf-8"))
        m["allowed_url_hosts"].append("evil.example.org")
        mp.write_text(json.dumps(m, indent=2) + "\n", encoding="utf-8")
        refresh_bundle_digests(fixture3)
        self._assert_fails(fixture3, "declares unapproved URL host(s): ['evil.example.org']")

    def test_rejects_private_key_armored_header_secret_filename_and_binary_rfc4880_tag5(self) -> None:
        # 1. ASCII-armored private key header marker (constructed dynamically; zero GPG key generated)
        fixture = self._clone_fast_fixture()
        marker = "-----BEGIN PGP " + "PRIVATE KEY BLOCK-----\nsynthetic-test-marker-only\n"
        (fixture / "signing/leaked.txt").write_text(marker, encoding="utf-8")
        self._assert_fails(fixture, "Private key block header")

        # 2. Forbidden secret keyring filename
        fixture2 = self._clone_fast_fixture()
        (fixture2 / "signing/private-keys-v1.d").mkdir()
        self._assert_fails(fixture2, "Forbidden secret key filename detected")

        # 3. Synthetic binary RFC 4880 Tag-5 (Secret-Key Packet: 0xC0 | 5 = 0xC5, length 3) in a .gpg file
        fixture3 = self._clone_fast_fixture()
        (fixture3 / "signing/synthetic-pub.gpg").write_bytes(b"\xc5\x03abc")
        self._assert_fails(fixture3, "OpenPGP secret-key packet (RFC 4880 Tag 5/7) detected")

    def test_rejects_missing_desktop_or_base_or_host_package_in_dependency_lock(self) -> None:
        for pkg_to_drop, expected_err in (
            ("sddm", "missing desktop ISO packages: ['sddm']"),
            ("linux", "missing base ISO packages: ['linux']"),
            ("archiso", "missing required native Arch host build packages: ['archiso']"),
        ):
            fixture = self._clone_fast_fixture()
            lock_p = fixture / "dependency-lock.json"
            lock = json.loads(lock_p.read_text(encoding="utf-8"))
            lock["official_arch_packages"] = [
                p for p in lock["official_arch_packages"] if p["name"] != pkg_to_drop
            ]
            lock_p.write_text(json.dumps(lock, indent=2) + "\n", encoding="utf-8")
            refresh_bundle_digests(fixture)
            self._assert_fails(fixture, expected_err)

    def test_rejects_undeclared_external_path_in_handoff_script_or_ci_workflow(self) -> None:
        for snippet, expected_err in (
            ('rogue_tool="/opt/rogue-toolchain/bin/run"\n', "Undeclared external path outside repository '/opt/rogue-toolchain/bin/run'"),
            ('scratch="/tmp/forbidden-scratch"\n', "forbidden /tmp usage outside repository"),
            ('win_leak="/mnt/c/Users/Public"\n', "forbidden Windows drive or WSL host invocation"),
        ):
            fixture = self._clone_fast_fixture()
            helper = fixture / "signing/operator-keyring-helper.sh"
            helper.write_text(helper.read_text(encoding="utf-8") + "\n" + snippet, encoding="utf-8")
            refresh_bundle_digests(fixture)
            self._assert_fails(fixture, expected_err)

    def test_rejects_dangerous_commands_integrity_bypasses_and_auto_ci_triggers(self) -> None:
        bad_script_cases = [
            ("makepkg --skippgpcheck\n", "forbidden makepkg integrity/PGP bypass"),
            ("gpg --export-secret-keys DEADBEEF\n", "forbidden private key generation or secret-key export"),
            ("dd if=/dev/zero of=/dev/sda bs=1M count=1\n", "forbidden raw block-device write"),
            ("echo 'SigLevel = Never'\n", "forbidden insecure pacman SigLevel"),
            ("verify_step || true\n", "forbidden failure suppression '|| true'"),
            ("git reset --hard HEAD\n", "forbidden destructive or remote Git command"),
        ]
        for snippet, expected_err in bad_script_cases:
            fixture = self._clone_fast_fixture()
            helper = fixture / "signing/operator-keyring-helper.sh"
            helper.write_text(helper.read_text(encoding="utf-8") + "\n" + snippet, encoding="utf-8")
            refresh_bundle_digests(fixture)
            self._assert_fails(fixture, expected_err)

        # Automatic CI trigger ('push:') in workflow template must fail closed
        fixture_ci = self._clone_fast_fixture()
        wf = fixture_ci / "ci/arch-native-iso-handoff.workflow.yml"
        wf.write_text(wf.read_text(encoding="utf-8").replace("on:\n  workflow_dispatch:", "on:\n  push:\n  workflow_dispatch:"), encoding="utf-8")
        refresh_bundle_digests(fixture_ci)
        self._assert_fails(fixture_ci, "Forbidden automatic CI trigger 'push:'")

    def test_rejects_missing_stage_verification_or_false_gate_claim(self) -> None:
        # 1. Stage missing real verification_command
        fixture = self._clone_fast_fixture()
        mp = fixture / "HANDOFF_MANIFEST.json"
        m = json.loads(mp.read_text(encoding="utf-8"))
        m["stages"][3]["verification_command"] = "true"
        mp.write_text(json.dumps(m, indent=2) + "\n", encoding="utf-8")
        refresh_bundle_digests(fixture)
        self._assert_fails(fixture, "Stage 4 missing real fail-closed verification_command")

        # 2. Falsely claiming unverified gates as PASS must always fail closed
        for gate_name in ("BUILD_READY", "ISO_BOOT_VERIFIED", "LIVE_RUNTIME_VERIFIED"):
            fixture2 = self._clone_fast_fixture()
            mp2 = fixture2 / "HANDOFF_MANIFEST.json"
            m2 = json.loads(mp2.read_text(encoding="utf-8"))
            m2["gate_statuses"][gate_name] = "PASS"
            mp2.write_text(json.dumps(m2, indent=2) + "\n", encoding="utf-8")
            refresh_bundle_digests(fixture2)
            self._assert_fails(fixture2, gate_name)

        # 3. Falsely claiming ISO_BUILT or CUSTOM_REPOSITORY_SIGNED without built artifacts
        # must fail closed even after the real workspace contains built/signed outputs.
        empty_project = self.work / "empty-project-gate-check"
        (empty_project / "scripts/build").mkdir(parents=True, exist_ok=True)
        for rel in ("VERSION", "BUILD_ID"):
            shutil.copy2(ROOT / rel, empty_project / rel)
        fixture3 = self._clone_fast_fixture()
        m3_base = json.loads((fixture3 / "HANDOFF_MANIFEST.json").read_text(encoding="utf-8"))
        for stage in m3_base["stages"]:
            for ref_key in ("execute_script_ref", "verification_script_ref"):
                ref = stage[ref_key]
                if not ref.startswith("builds/handoff/native-arch-x86_64/"):
                    dst = empty_project / ref
                    dst.parent.mkdir(parents=True, exist_ok=True)
                    shutil.copy2(ROOT / ref, dst)
        for gate_name in ("ISO_BUILT", "CUSTOM_REPOSITORY_SIGNED"):
            m3 = json.loads(json.dumps(m3_base))
            m3["gate_statuses"][gate_name] = "PASS"
            with self.assertRaises(VALIDATOR.HandoffValidationError) as ctx:
                VALIDATOR.check_stages_and_gate_honesty(empty_project, fixture3, m3)
            self.assertIn(gate_name, str(ctx.exception))

    def test_operator_keyring_helper_rejects_non_40hex_fpr_and_repo_gnupghome(self) -> None:
        env = os.environ.copy()
        env["TMPDIR"] = str(REPO_TMP)
        env["GNUPGHOME"] = "/var/tmp/nonexistent-external-gnupg-test"

        # 1. Rejects email / UID instead of 40-hex fingerprint
        proc_email = subprocess.run(
            ["bash", str(KEYRING_HELPER_SH), "inspect-signing-key", "release@marklinux.local"],
            env=env,
            capture_output=True,
            text=True,
            check=False,
        )
        self.assertEqual(proc_email.returncode, 4)
        self.assertIn("Expected exact 40-hex-character OpenPGP fingerprint", proc_email.stderr)

        # 2. Rejects GNUPGHOME inside repository root
        env_in_repo = env.copy()
        env_in_repo["GNUPGHOME"] = str(self.work / "in-repo-gnupg")
        proc_in_repo = subprocess.run(
            ["bash", str(KEYRING_HELPER_SH), "inspect-signing-key", "A" * 40],
            env=env_in_repo,
            capture_output=True,
            text=True,
            check=False,
        )
        self.assertEqual(proc_in_repo.returncode, 4)
        self.assertIn("Refusing GNUPGHOME inside repository root", proc_in_repo.stderr)

    def test_verify_built_iso_rejects_outside_repo_bad_checksum_and_9p_mode_corrupted_erofs(self) -> None:
        env = os.environ.copy()
        env["TMPDIR"] = str(REPO_TMP)

        # 1. Path outside repository rejected (exit 2)
        p_out = subprocess.run(
            ["bash", str(VERIFY_ISO_SH), "--profile", "base", "--iso", "/var/tmp/outside.iso"],
            env=env,
            capture_output=True,
            text=True,
            check=False,
        )
        self.assertEqual(p_out.returncode, 2)

        # 2. Missing .sha256 sidecar rejected (exit 3)
        fake_iso = self.work / "fake.iso"
        fake_iso.write_bytes(b"not-an-iso")
        p_no_sha = subprocess.run(
            ["bash", str(VERIFY_ISO_SH), "--profile", "base", "--iso", str(fake_iso), "--min-bytes", "4"],
            env=env,
            capture_output=True,
            text=True,
            check=False,
        )
        self.assertEqual(p_no_sha.returncode, 3)

        # 3. Mismatched .sha256 sidecar rejected (exit 4)
        pathlib.Path(f"{fake_iso}.sha256").write_text("b" * 64 + f"  {fake_iso.name}\n", encoding="utf-8")
        p_bad_sha = subprocess.run(
            ["bash", str(VERIFY_ISO_SH), "--profile", "base", "--iso", str(fake_iso), "--min-bytes", "4"],
            env=env,
            capture_output=True,
            text=True,
            check=False,
        )
        self.assertEqual(p_bad_sha.returncode, 4)
        self.assertIn("ISO SHA-256 mismatch", p_bad_sha.stderr)

        # 4. Real xorriso + mkfs.erofs image built on /mnt/h (where /etc/shadow degrades to 0555)
        #    must be caught fail-closed by verify-built-iso.sh's dump.erofs permission audit!
        if shutil.which("xorriso") and shutil.which("mkfs.erofs") and shutil.which("dump.erofs"):
            rootfs_src = self.work / "rootfs-src"
            (rootfs_src / "etc").mkdir(parents=True)
            shadow = rootfs_src / "etc/shadow"
            shadow.write_text("root:!:::::::\n", encoding="utf-8")
            os.chmod(shadow, 0o400)

            iso_tree = self.work / "iso-tree"
            (iso_tree / "marklinux/boot/x86_64").mkdir(parents=True)
            (iso_tree / "marklinux/x86_64").mkdir(parents=True)
            (iso_tree / "EFI/BOOT").mkdir(parents=True)
            (iso_tree / "syslinux").mkdir(parents=True)
            (iso_tree / "marklinux/boot/x86_64/vmlinuz-linux").write_bytes(b"kernel")
            (iso_tree / "marklinux/boot/x86_64/initramfs-linux.img").write_bytes(b"initrd")
            (iso_tree / "EFI/BOOT/BOOTx64.EFI").write_bytes(b"efi")
            boot_cat = iso_tree / "syslinux/boot.img"
            boot_cat.write_bytes(b"\x00" * 2048)

            erofs_img = iso_tree / "marklinux/x86_64/airootfs.erofs"
            subprocess.run(["mkfs.erofs", "-d0", str(erofs_img), str(rootfs_src)], check=True, capture_output=True)

            synth_iso = self.work / "synth-base.iso"
            subprocess.run(
                [
                    "xorriso",
                    "-as",
                    "mkisofs",
                    "-V",
                    "MARKLINUX_003",
                    "-b",
                    "syslinux/boot.img",
                    "-no-emul-boot",
                    "-o",
                    str(synth_iso),
                    str(iso_tree),
                ],
                check=True,
                capture_output=True,
            )
            synth_sha = hashlib.sha256(synth_iso.read_bytes()).hexdigest()
            pathlib.Path(f"{synth_iso}.sha256").write_text(f"{synth_sha}  {synth_iso.name}\n", encoding="utf-8")

            p_erofs = subprocess.run(
                ["bash", str(VERIFY_ISO_SH), "--profile", "base", "--iso", str(synth_iso), "--min-bytes", "1024"],
                env=env,
                capture_output=True,
                text=True,
                check=False,
            )
            # Only fails if host degraded mode != 0400 (on 9P/NTFS mode is 0555) or missing pacman DB on ext4
            self.assertNotEqual(p_erofs.returncode, 0)
            combined = p_erofs.stdout + p_erofs.stderr
            self.assertTrue(
                "Permission/ownership corruption in airootfs.erofs for /etc/shadow" in combined
                or "Missing required path inside airootfs.erofs: /etc/os-release" in combined
                or "Missing /var/lib/pacman/local" in combined,
                combined,
            )

    def test_handoff_scripts_resolve_repo_root_and_handle_erofs_194_and_relative_manifest_sha(self) -> None:
        keyring_src = KEYRING_HELPER_SH.read_text(encoding="utf-8")
        verify_iso_src = VERIFY_ISO_SH.read_text(encoding="utf-8")

        # Both handoff scripts live 4 levels deep (builds/handoff/native-arch-x86_64/<subdir>/<script>),
        # so $handoff_dir is 3 levels below $project ($handoff_dir/../../..).
        self.assertIn('cd -- "$handoff_dir/../../.."', keyring_src)
        self.assertIn('cd -- "$handoff_dir/../../.."', verify_iso_src)
        self.assertNotIn('cd -- "$handoff_dir/../.."', keyring_src)
        self.assertNotIn('cd -- "$handoff_dir/../.."', verify_iso_src)

        # erofs-utils 1.9.4 dump.erofs exits 0 even on missing paths; must inspect stdout/stderr.
        self.assertIn('"Path :" in probe.stdout', verify_iso_src)
        self.assertIn('"read inode failed" not in probe.stderr', verify_iso_src)

        # Manifest sidecar .sha256 must store repo-relative path so `sha256sum --check` works from repo root.
        self.assertIn("out_p.relative_to(project).as_posix()", verify_iso_src)

        # ISO verifier must enforce /etc/os-release and /usr/lib/os-release VERSION & BUILD_ID parity.
        self.assertIn('assert_erofs_mode("/etc/os-release", "0644")', verify_iso_src)
        self.assertIn('assert_erofs_mode("/usr/lib/os-release", "0644")', verify_iso_src)
        self.assertIn('"os_release_version_verified": True', verify_iso_src)

        # Operator keyring helper must enforce owner-only GNUPGHOME permissions, agent/keygrip reachability,
        # and safe non-root export onto 9p bridge mounts without weakening POSIX 0644 enforcement.
        self.assertIn("must be owner-only 0700", keyring_src)
        self.assertIn("timeout 10s gpg-connect-agent NOP </dev/null", keyring_src)
        self.assertIn("--kill gpg-agent", keyring_src)
        self.assertIn("--with-keygrip", keyring_src)
        self.assertIn('if [[ "$dest_fs" == "9p" ]]; then', keyring_src)


if __name__ == "__main__":
    unittest.main()
