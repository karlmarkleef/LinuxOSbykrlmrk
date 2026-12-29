#!/usr/bin/env python3
"""Dedicated verification and negative fail-closed tests for [marklinux-custom].

Tests strictly inside builds/tmp/ without generating any private GPG keys,
forging signatures, modifying host state, or touching /tmp.
"""

from __future__ import annotations

import hashlib
import json
import os
import pathlib
import re
import shutil
import subprocess
import unittest


ROOT = pathlib.Path(__file__).resolve().parents[1]
MANIFEST_PATH = ROOT / "os/custom-repo/packages.json"
BUILD_SCRIPT = ROOT / "scripts/build/build-custom-repo.sh"
VERIFY_SCRIPT = ROOT / "scripts/build/verify-custom-repo.sh"
PREFLIGHT_SCRIPT = ROOT / "scripts/build/verify-desktop-iso-preflight.sh"
AIROOTFS = ROOT / "os/arch-base/profiles/desktop/airootfs"
REPO_TMP = ROOT / "builds/tmp"


def build_zstd_tar_db(db_path: pathlib.Path, entries: list[str], stage_dir: pathlib.Path) -> None:
    """Create a real zstd-compressed tar pacman DB archive containing desc files."""
    if stage_dir.exists():
        shutil.rmtree(stage_dir)
    stage_dir.mkdir(parents=True)
    for entry in entries:
        desc_path = stage_dir / entry
        desc_path.parent.mkdir(parents=True, exist_ok=True)
        desc_path.write_text("%NAME%\ntest\n", encoding="utf-8")
    subprocess.run(
        ["tar", "--zstd", "-cf", str(db_path), "-C", str(stage_dir), "."],
        check=True,
        capture_output=True,
        text=True,
    )


def populate_complete_unsigned_fixture(
    work: pathlib.Path,
    manifest: dict,
    *,
    omit_db_pkg: str | None = None,
) -> tuple[pathlib.Path, pathlib.Path]:
    """Populate a structurally complete (non-valid-GPG) repo fixture inside builds/tmp."""
    repo = work / "repo"
    keyring = work / "keyring"
    repo.mkdir(parents=True)
    keyring.mkdir(parents=True)

    db_entries = []
    sha_lines = []
    for pkg in manifest["packages"]:
        name, ver, rel = pkg["name"], pkg["pkgver"], pkg["pkgrel"]
        arch = pkg["arch"][0]
        if name != omit_db_pkg:
            db_entries.append(f"{name}-{ver}-{rel}/desc")
        pkg_file = repo / f"{name}-{ver}-{rel}-{arch}.pkg.tar.zst"
        sig_file = repo / f"{pkg_file.name}.sig"
        pkg_file.write_bytes(f"dummy-pkg-payload-{name}".encode("utf-8"))
        sig_file.write_bytes(b"corrupted-detached-sig")
        sha_lines.append(f"{hashlib.sha256(pkg_file.read_bytes()).hexdigest()}  {pkg_file.name}")
        sha_lines.append(f"{hashlib.sha256(sig_file.read_bytes()).hexdigest()}  {sig_file.name}")

    db_path = repo / "marklinux-custom.db.tar.zst"
    db_sig = repo / "marklinux-custom.db.tar.zst.sig"
    build_zstd_tar_db(db_path, db_entries, work / "db-stage")
    db_sig.write_bytes(b"corrupted-db-detached-sig")
    (repo / "marklinux-custom.db").symlink_to("marklinux-custom.db.tar.zst")
    (repo / "marklinux-custom.db.sig").symlink_to("marklinux-custom.db.tar.zst.sig")

    sha_lines.append(f"{hashlib.sha256(db_path.read_bytes()).hexdigest()}  marklinux-custom.db.tar.zst")
    sha_lines.append(f"{hashlib.sha256(db_sig.read_bytes()).hexdigest()}  marklinux-custom.db.tar.zst.sig")
    (repo / "SHA256SUMS").write_text("\n".join(sha_lines) + "\n", encoding="utf-8")

    # Export an existing repository-cached public-only OpenPGP key (zero private keys).
    pub_key = subprocess.check_output(
        [
            "gpg",
            "--homedir",
            str(ROOT / "builds/cache/gnupg"),
            "--batch",
            "--export",
            "3E80CA1A8B89F69CBA57D98A76A5EF9054449A5C",
        ],
        stderr=subprocess.DEVNULL,
    )
    assert pub_key, "expected cached public OpenPGP key in builds/cache/gnupg"
    (keyring / "marklinux.gpg").write_bytes(pub_key)
    (keyring / "marklinux-trusted").write_text(
        "3E80CA1A8B89F69CBA57D98A76A5EF9054449A5C:4:\n", encoding="utf-8"
    )
    (keyring / "marklinux-revoked").write_text("", encoding="utf-8")
    return repo, keyring


class CustomRepoClosureTests(unittest.TestCase):
    def setUp(self) -> None:
        self.manifest = json.loads(MANIFEST_PATH.read_text(encoding="utf-8"))
        self.work = REPO_TMP / f"test-custom-repo-{os.getpid()}-{self._testMethodName}"
        if self.work.exists():
            shutil.rmtree(self.work)
        self.work.mkdir(parents=True)

    def tearDown(self) -> None:
        if self.work.exists():
            shutil.rmtree(self.work)

    def _run_verifier(
        self, repo: pathlib.Path, keyring: pathlib.Path, extra_env: dict[str, str] | None = None
    ) -> subprocess.CompletedProcess[str]:
        env = os.environ.copy()
        env["TMPDIR"] = str(REPO_TMP)
        env["CUSTOM_REPO_MANIFEST"] = str(MANIFEST_PATH)
        env["CUSTOM_REPO_DIR"] = str(repo)
        env["CUSTOM_KEYRING_DIR"] = str(keyring)
        if extra_env:
            env.update(extra_env)
        return subprocess.run(
            ["bash", str(VERIFY_SCRIPT)],
            env=env,
            capture_output=True,
            text=True,
            check=False,
        )

    def test_manifest_pins_all_five_aur_packages_with_verified_upstream_sha256(self) -> None:
        pkgs = {p["name"]: p for p in self.manifest["packages"]}
        self.assertEqual(
            set(pkgs),
            {"breeze-plus", "darkly", "ttf-readex-pro", "ttf-twemoji", "wlogout"},
        )
        for name, pkg in pkgs.items():
            self.assertRegex(pkg["aur_commit"], r"^[0-9a-f]{40}$", name)
            self.assertTrue(pkg["upstream_sources_verified"], name)
            self.assertTrue(pkg["verified_source_sha256"], name)
            for fname, digest in pkg["verified_source_sha256"].items():
                self.assertRegex(digest, r"^[0-9a-f]{64}$", f"{name}:{fname}")

        wlogout = pkgs["wlogout"]
        self.assertTrue(wlogout["upstream_pgp_verified"])
        self.assertIn("F4FDB18A9937358364B276E9E25D679AF73C6D2F", wlogout["validpgpkeys"])
        self.assertEqual(
            wlogout["verified_source_sha256"]["wlogout-1.2.2.tar.gz"],
            "70742b32479ae34ed544ce1fe5b6d92845857d4c4dfe55fccd4eb993f0dd0d9e",
        )

    def test_build_custom_repo_enforces_reproducibility_atomic_staging_and_non_root(self) -> None:
        text = BUILD_SCRIPT.read_text(encoding="utf-8")
        code = "\n".join(line for line in text.splitlines() if not line.lstrip().startswith("#"))
        self.assertIn("SOURCE_DATE_EPOCH", code)
        self.assertIn('safe.directory="$project"', code)
        self.assertIn("staged-repo", code)
        self.assertIn('if [[ "$dest_fs" == "9p" ]]; then', code)
        self.assertIn("verified_source_sha256", code)
        self.assertIn("repo-add --sign --verify", code)
        self.assertIn("verify-custom-repo.sh", code)
        self.assertNotIn("--skipchecksums", code)
        self.assertNotIn("--skippgpcheck", code)
        self.assertNotIn("|| true", code)
        syntax = subprocess.run(["bash", "-n", str(BUILD_SCRIPT)], capture_output=True, text=True, check=False)
        self.assertEqual(syntax.returncode, 0, syntax.stderr)

    def test_verify_custom_repo_rejects_outside_repo_and_traversal(self) -> None:
        proc1 = self._run_verifier(self.work / "repo", self.work / "keyring", {"CUSTOM_REPO_DIR": "/tmp/evil"})
        self.assertEqual(proc1.returncode, 2)
        proc2 = self._run_verifier(
            self.work / "repo",
            self.work / "keyring",
            {"CUSTOM_KEYRING_DIR": f"{ROOT}/builds/tmp/../etc"},
        )
        self.assertEqual(proc2.returncode, 2)

    def test_verify_custom_repo_rejects_missing_pacman_db_alias(self) -> None:
        repo, keyring = populate_complete_unsigned_fixture(self.work, self.manifest)
        (repo / "marklinux-custom.db").unlink()
        proc = self._run_verifier(repo, keyring)
        self.assertEqual(proc.returncode, 8)
        self.assertIn("Required pacman DB alias missing", proc.stderr)

    def test_verify_custom_repo_rejects_private_key_block_in_keyring(self) -> None:
        repo, keyring = populate_complete_unsigned_fixture(self.work, self.manifest)
        (keyring / "marklinux.gpg").write_text("-----BEGIN PGP PRIVATE KEY BLOCK-----\n", encoding="utf-8")
        proc = self._run_verifier(repo, keyring)
        self.assertEqual(proc.returncode, 9)
        self.assertIn("Private PGP key block", proc.stderr)

    def test_verify_custom_repo_rejects_modified_package_checksum_mismatch(self) -> None:
        repo, keyring = populate_complete_unsigned_fixture(self.work, self.manifest)
        target_pkg = repo / "wlogout-1.2.2-0-x86_64.pkg.tar.zst"
        target_pkg.write_bytes(target_pkg.read_bytes() + b"TAMPERED")
        proc = self._run_verifier(repo, keyring)
        self.assertNotEqual(proc.returncode, 0)
        self.assertIn("FAILED", proc.stdout + proc.stderr)

    def test_verify_custom_repo_rejects_db_missing_pinned_package(self) -> None:
        repo, keyring = populate_complete_unsigned_fixture(self.work, self.manifest, omit_db_pkg="darkly")
        proc = self._run_verifier(repo, keyring)
        self.assertNotEqual(proc.returncode, 0)
        self.assertIn("Custom repo DB missing pinned package entry: darkly-0.5.49-1/desc", proc.stderr)

    def test_verify_custom_repo_rejects_unmanifested_extra_package(self) -> None:
        repo, keyring = populate_complete_unsigned_fixture(self.work, self.manifest)
        rogue = repo / "rogue-1.0-1-x86_64.pkg.tar.zst"
        rogue.write_bytes(b"untrusted-extra-package")
        proc = self._run_verifier(repo, keyring)
        self.assertNotEqual(proc.returncode, 0)
        self.assertIn("Unmanifested custom packages present", proc.stderr)

    def test_verify_custom_repo_rejects_corrupted_public_keyring(self) -> None:
        repo, keyring = populate_complete_unsigned_fixture(self.work, self.manifest)
        (keyring / "marklinux.gpg").write_bytes(b"not-valid-openpgp-keyring-data")
        proc = self._run_verifier(repo, keyring)
        self.assertNotEqual(proc.returncode, 0)
        self.assertIn("no valid OpenPGP data", proc.stderr)

    def test_verify_custom_repo_rejects_revoked_trust_key(self) -> None:
        repo, keyring = populate_complete_unsigned_fixture(self.work, self.manifest)
        (keyring / "marklinux-revoked").write_text(
            "3E80CA1A8B89F69CBA57D98A76A5EF9054449A5C\n", encoding="utf-8"
        )
        proc = self._run_verifier(repo, keyring)
        self.assertNotEqual(proc.returncode, 0)
        self.assertIn("No active non-revoked trusted key fingerprints", proc.stderr)

    def test_verify_custom_repo_rejects_corrupted_signature(self) -> None:
        repo, keyring = populate_complete_unsigned_fixture(self.work, self.manifest)
        proc = self._run_verifier(repo, keyring)
        self.assertNotEqual(proc.returncode, 0)
        self.assertIn("GPG verification failed", proc.stderr)

    def test_preflight_is_repeatable_and_leaves_no_transient_artifacts(self) -> None:
        env = os.environ.copy()
        env["TMPDIR"] = str(REPO_TMP)
        signed_repo_present = (ROOT / "builds/custom-repo/x86_64/marklinux-custom.db.tar.zst").is_file()
        for _ in range(2):
            proc = subprocess.run(
                ["bash", str(PREFLIGHT_SCRIPT)],
                env=env,
                capture_output=True,
                text=True,
                check=False,
            )
            self.assertEqual(proc.returncode, 10, proc.stdout + proc.stderr)
            if signed_repo_present:
                self.assertIn("Signed [marklinux-custom] cryptographic verification PASSED.", proc.stdout)
                self.assertNotIn("CUSTOM_REPO_STATUS: BLOCKED", proc.stderr)
            else:
                self.assertIn("CUSTOM_REPO_STATUS: BLOCKED", proc.stderr)
            self.assertIn("HOST_ISO_BUILD_STATUS: BLOCKED", proc.stderr)
            self.assertFalse((AIROOTFS / "usr/local/bin/mai-package-service").exists())
            self.assertFalse((AIROOTFS / "usr/local/bin/mark-hardware").exists())
            self.assertEqual(list(REPO_TMP.glob("preflight-mime-*")), [])
            self.assertEqual(list(REPO_TMP.glob("verify-custom-gpg-*")), [])

    def test_verify_custom_repo_leaves_no_lingering_gpg_agent_processes(self) -> None:
        text = VERIFY_SCRIPT.read_text(encoding="utf-8")
        self.assertIn("gpgconf --homedir \"$verify_gnupg_dir\" --kill gpg-agent", text)
        repo, keyring = populate_complete_unsigned_fixture(self.work, self.manifest)
        proc = self._run_verifier(repo, keyring)
        self.assertNotEqual(proc.returncode, 0)
        ps_out = subprocess.check_output(["ps", "-eo", "pid,cmd"], text=True)
        leaked = [
            line for line in ps_out.splitlines()
            if "gpg-agent" in line and "verify-custom-gpg-" in line
        ]
        self.assertEqual(leaked, [], f"Lingering verify-custom-gpg gpg-agent processes found: {leaked}")

    def test_arch_env_enforces_operator_key_uid_40hex_fpr_and_agent_cleanup(self) -> None:
        arch_env = ROOT / "builds/arch-build-env/arch-env.sh"
        if not arch_env.is_file():
            return
        text = arch_env.read_text(encoding="utf-8")
        self.assertIn('if [[ "$op_uid" != "1000" ]]; then', text)
        self.assertIn("gpgconf --homedir /run/operator-gnupg --kill gpg-agent", text)
        self.assertIn('[[ ! "$MARKLINUX_SIGNING_KEY_FPR" =~ ^[0-9A-Fa-f]{40}$ ]]', text)
        syntax = subprocess.run(["bash", "-n", str(arch_env)], capture_output=True, text=True, check=False)
        self.assertEqual(syntax.returncode, 0, syntax.stderr)
        if os.geteuid() == 0:
            bad_fpr_env = os.environ.copy()
            bad_fpr_env["MARKLINUX_SIGNING_KEY_FPR"] = "NOT-40-HEX';id;'"
            p1 = subprocess.run(
                ["bash", str(arch_env), "exec-user", "true"],
                env=bad_fpr_env,
                capture_output=True,
                text=True,
                check=False,
            )
            self.assertEqual(p1.returncode, 4, p1.stderr)
            repo_gpg_env = os.environ.copy()
            repo_gpg_env["OPERATOR_GNUPGHOME"] = str(REPO_TMP)
            p2 = subprocess.run(
                ["bash", str(arch_env), "exec-user", "true"],
                env=repo_gpg_env,
                capture_output=True,
                text=True,
                check=False,
            )
            self.assertEqual(p2.returncode, 4, p2.stderr)
            subprocess.run(["bash", str(arch_env), "umount"], capture_output=True, text=True, check=False)

    def test_operator_signing_preflight_checker_is_fail_closed_and_syntax_clean(self) -> None:
        checker = ROOT / "scripts/build/verify-operator-signing-preflight.sh"
        self.assertTrue(checker.is_file())
        text = checker.read_text(encoding="utf-8")
        self.assertIn("inspect-signing-key", text)
        self.assertIn("--detach-sign", text)
        self.assertIn("[GNUPG:] VALIDSIG", text)
        self.assertIn("gpgconf --homedir", text)
        syntax = subprocess.run(["bash", "-n", str(checker)], capture_output=True, text=True, check=False)
        self.assertEqual(syntax.returncode, 0, syntax.stderr)

        base_env = {"PATH": os.environ.get("PATH", ""), "TMPDIR": str(REPO_TMP)}
        p_missing_fpr = subprocess.run(
            ["bash", str(checker)], env=base_env, capture_output=True, text=True, check=False
        )
        self.assertEqual(p_missing_fpr.returncode, 4, p_missing_fpr.stderr)

        bad_dir_env = dict(base_env)
        bad_dir_env["MARKLINUX_SIGNING_KEY_FPR"] = "A" * 40
        bad_dir_env["OPERATOR_GNUPGHOME"] = str(REPO_TMP)
        p_repo_dir = subprocess.run(
            ["bash", str(checker)], env=bad_dir_env, capture_output=True, text=True, check=False
        )
        self.assertEqual(p_repo_dir.returncode, 4, p_repo_dir.stderr)

        c_dir_env = dict(base_env)
        c_dir_env["MARKLINUX_SIGNING_KEY_FPR"] = "A" * 40
        c_dir_env["OPERATOR_GNUPGHOME"] = "/mnt/c/Windows"
        p_c_dir = subprocess.run(
            ["bash", str(checker)], env=c_dir_env, capture_output=True, text=True, check=False
        )
        self.assertEqual(p_c_dir.returncode, 4, p_c_dir.stderr)

    def test_desktop_iso_deep_verifier_enforces_raw_erofs_suid_and_is_syntax_clean(self) -> None:
        verifier = ROOT / "scripts/build/verify-desktop-iso-deep.sh"
        self.assertTrue(verifier.is_file())
        text = verifier.read_text(encoding="utf-8")
        self.assertIn("EROFS_SUPER_MAGIC_V1 = 0xE0F5E1E2", text)
        self.assertIn('assert_erofs_mode(suid_bin, "4755")', text)
        self.assertIn('"/usr/bin/sudo"', text)
        self.assertIn('"boot_verified": False', text)
        self.assertIn('"live_runtime_verified": False', text)
        syntax = subprocess.run(["bash", "-n", str(verifier)], capture_output=True, text=True, check=False)
        self.assertEqual(syntax.returncode, 0, syntax.stderr)


if __name__ == "__main__":
    unittest.main()
