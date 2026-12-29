import configparser
import importlib.util
from importlib.machinery import SourceFileLoader
import json
import os
from pathlib import Path
import stat
import subprocess
import sys
import tempfile
import unittest
import xml.etree.ElementTree as ET


ROOT = Path(__file__).parents[1]
REPO_TMP = ROOT / "builds/tmp"
REPO_TMP.mkdir(parents=True, exist_ok=True)
AIROOTFS = ROOT / "os/arch-base/profiles/desktop/airootfs"
BIN_DIR = AIROOTFS / "usr/local/bin"
SCRIPT = BIN_DIR / "mark-apk-review-install"
LOADER = SourceFileLoader("mark_apk_review_install", str(SCRIPT))
SPEC = importlib.util.spec_from_loader("mark_apk_review_install", LOADER)
assert SPEC
REVIEW = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(REVIEW)


def write_executable(path: Path, content: str) -> None:
    path.write_text(content, encoding="utf-8")
    path.chmod(path.stat().st_mode | stat.S_IXUSR | stat.S_IXGRP | stat.S_IXOTH)


class ApkReviewValidationTests(unittest.TestCase):
    def test_validates_identity_and_requested_permissions(self):
        info, permissions = REVIEW.validate_inspection(
            {
                "package_name": "org.example.reader",
                "sha256": "a" * 64,
                "requested_permissions": ["android.permission.INTERNET"],
            }
        )
        self.assertEqual(info["package_name"], "org.example.reader")
        self.assertEqual(permissions, ["android.permission.INTERNET"])

    def test_rejects_malformed_package_identity(self):
        with self.assertRaisesRegex(RuntimeError, "malformed package identity"):
            REVIEW.validate_inspection(
                {"package_name": "../bad", "requested_permissions": []}
            )

    def test_rejects_malformed_permission_metadata(self):
        with self.assertRaisesRegex(RuntimeError, "permission metadata is malformed"):
            REVIEW.validate_inspection(
                {
                    "package_name": "org.example.reader",
                    "sha256": "b" * 64,
                    "requested_permissions": ["bad\npermission"],
                }
            )

    def test_rejects_missing_or_malformed_review_digest(self):
        with self.assertRaisesRegex(RuntimeError, "malformed APK SHA-256"):
            REVIEW.validate_inspection(
                {
                    "package_name": "org.example.reader",
                    "sha256": "not-a-digest",
                    "requested_permissions": [],
                }
            )

    def test_signature_display_never_treats_unsupported_as_verified(self):
        text, verified = REVIEW.signature_text("Unsupported")
        self.assertFalse(verified)
        self.assertIn("Not verified", text)

    def test_signature_display_includes_verified_scheme_and_signer(self):
        text, verified = REVIEW.signature_text(
            {"Verified": {"verifier": "apk-v2/v3-webpki;scheme=v2;signer=abc123"}}
        )
        self.assertTrue(verified)
        self.assertIn("v2", text)
        self.assertIn("signer=abc123", text)

    def test_unrecognized_signature_shape_is_not_trusted(self):
        _, verified = REVIEW.signature_text({"Unexpected": "value"})
        self.assertFalse(verified)

    def test_rejects_malformed_signer_fingerprint(self):
        with self.assertRaisesRegex(RuntimeError, "malformed signer certificate SHA-256"):
            REVIEW.validate_inspection(
                {
                    "package_name": "org.example.reader",
                    "sha256": "a" * 64,
                    "signer_sha256": "not-hex",
                    "requested_permissions": [],
                }
            )

    def test_extracts_signer_sha256_from_field_or_verifier(self):
        signer = "ab" * 32
        self.assertEqual(
            REVIEW.extract_signer_sha256({"signer_sha256": signer.upper()}),
            signer,
        )
        self.assertEqual(
            REVIEW.extract_signer_sha256(
                {
                    "signature": {
                        "Verified": {
                            "verifier": f"apk-v2/v3-webpki;scheme=v3;signer={signer};algorithms=0x0101"
                        }
                    }
                }
            ),
            signer,
        )
        self.assertIsNone(REVIEW.extract_signer_sha256({"signature": "Unsupported"}))

    def test_cli_arg_parsing_supports_install_update_and_double_dash(self):
        mode, path = REVIEW.parse_cli_args(["mark-apk-review-install", "/var/app.apk"])
        self.assertEqual((mode, path), ("install", Path("/var/app.apk")))

        mode, path = REVIEW.parse_cli_args(
            ["mark-apk-review-install", "--", "-leading-dash.apk"]
        )
        self.assertEqual((mode, path), ("install", Path("-leading-dash.apk")))

        mode, path = REVIEW.parse_cli_args(
            ["mark-apk-review-install", "--update", "--", "/var/app-v2.apk"]
        )
        self.assertEqual((mode, path), ("update", Path("/var/app-v2.apk")))

        mode, path = REVIEW.parse_cli_args(
            ["mark-apk-review-install", "--update", "/var/app-v2.apk"]
        )
        self.assertEqual((mode, path), ("update", Path("/var/app-v2.apk")))

        for bad in (
            ["mark-apk-review-install"],
            ["mark-apk-review-install", "--update"],
            ["mark-apk-review-install", "--unknown", "a.apk"],
            ["mark-apk-review-install", "a.apk", "b.apk"],
        ):
            with self.assertRaises(ValueError):
                REVIEW.parse_cli_args(bad)

    def test_rejects_traversal_control_chars_and_symlinks(self):
        with self.assertRaisesRegex(RuntimeError, "parent directory traversal"):
            REVIEW.validate_standalone_path(Path("dir/../escape.apk"))
        with self.assertRaisesRegex(RuntimeError, "control characters"):
            REVIEW.validate_standalone_path(Path("bad\nname.apk"))
        with tempfile.TemporaryDirectory(dir=REPO_TMP) as tmp:
            tmp_path = Path(tmp)
            real = tmp_path / "real.apk"
            real.write_bytes(b"PK")
            link = tmp_path / "link.apk"
            os.symlink(real, link)
            with self.assertRaisesRegex(RuntimeError, "symlinked APK"):
                REVIEW.validate_existing_apk_file(link)
            sub_target = tmp_path / "target_dir"
            sub_target.mkdir()
            (sub_target / "inner.apk").write_bytes(b"PK")
            link_dir = tmp_path / "link_dir"
            os.symlink(sub_target, link_dir)
            with self.assertRaisesRegex(RuntimeError, "symlinked directory"):
                REVIEW.validate_existing_apk_file(link_dir / "inner.apk")
            unicode_apk = tmp_path / "Ứng dụng mẫu v1.0.apk"
            unicode_apk.write_bytes(b"PK")
            self.assertEqual(REVIEW.validate_existing_apk_file(unicode_apk), unicode_apk)

    def test_rejects_unsupported_bundle_extensions_explicitly(self):
        REVIEW.validate_standalone_path(Path("app.apk"))
        REVIEW.validate_standalone_path(Path("app.APK"))
        for ext in (".apks", ".XAPK", ".apkm", ".aab"):
            with self.assertRaisesRegex(RuntimeError, "standalone APK"):
                REVIEW.validate_standalone_path(Path(f"bundle{ext}"))

    def test_review_text_distinguishes_requested_vs_granted_and_shows_metadata(self):
        signer = "c" * 64
        info = {
            "package_name": "org.example.reader",
            "label": "Reader",
            "version_name": "2.1",
            "version_code": 21,
            "min_sdk_version": 26,
            "target_sdk_version": 34,
            "supported_abis": ["arm64-v8a"],
            "needs_arm_translation": True,
            "launcher_activity": "org.example.reader.MainActivity",
            "sha256": "d" * 64,
            "signer_sha256": signer,
            "signature": {
                "Verified": {
                    "verifier": f"apk-v2/v3-webpki;scheme=v2;signer={signer};algorithms=0x0103"
                }
            },
        }
        text, verified = REVIEW.build_review_text(
            info, ["android.permission.INTERNET"], "update"
        )
        self.assertTrue(verified)
        self.assertIn("min API 26, target API 34", text)
        self.assertIn("arm64-v8a (requires ARM translation on x86_64)", text)
        self.assertIn(f"Signer cert SHA-256: {signer}", text)
        self.assertIn("not queried by MAI", text)
        self.assertIn("NOT automatically granted", text)
        self.assertIn("signing continuity", text)

    def test_build_service_args_forwards_identity_digest_signer_and_permissions(self):
        signer = "e" * 64
        info = {
            "package_name": "org.example.reader",
            "sha256": "f" * 64,
            "signer_sha256": signer,
        }
        args = REVIEW.build_service_args(
            "update",
            Path("/var/reader.apk"),
            info,
            ["android.permission.INTERNET", "android.permission.CAMERA"],
        )
        self.assertEqual(
            args,
            [
                "update",
                "--expected-package",
                "org.example.reader",
                "--expected-sha256",
                "f" * 64,
                "--expected-signer",
                signer,
                "--approve-permission",
                "android.permission.INTERNET",
                "--approve-permission",
                "android.permission.CAMERA",
                "--",
                "/var/reader.apk",
            ],
        )


class ApkReviewEndToEndMockTests(unittest.TestCase):
    def _setup_sandbox(
        self,
        temp_dir: Path,
        inspect_payload: dict,
        zenity_exit: int = 0,
        initially_running: bool = True,
    ) -> tuple[dict[str, str], Path, Path]:
        fake_bin = temp_dir / "bin"
        fake_bin.mkdir()
        log_path = temp_dir / "calls.jsonl"
        started_flag = temp_dir / "service_started"
        if initially_running:
            started_flag.write_text("1", encoding="utf-8")
        inspect_file = temp_dir / "inspect.json"
        inspect_file.write_text(json.dumps(inspect_payload), encoding="utf-8")

        write_executable(
            fake_bin / "mai-package-service",
            f"""#!{sys.executable}
import json, pathlib, sys
log = pathlib.Path({str(log_path)!r})
with log.open("a", encoding="utf-8") as handle:
    handle.write(json.dumps({{"cmd": "mai-package-service", "args": sys.argv[1:]}}) + "\\n")
op = sys.argv[1] if len(sys.argv) > 1 else ""
if op == "inspect":
    print(pathlib.Path({str(inspect_file)!r}).read_text(encoding="utf-8"))
    sys.exit(0)
if op == "status":
    if pathlib.Path({str(started_flag)!r}).exists():
        print(json.dumps({{"protocol": 1, "request_id": "r1", "ok": True, "data": {{"session": {{"state": "running"}}}}}}))
        sys.exit(0)
    print("socket not ready", file=sys.stderr)
    sys.exit(1)
if op in ("install", "update"):
    print(json.dumps({{"protocol": 1, "request_id": "r2", "ok": True, "data": {{"op": op, "status": "installed"}}}}))
    sys.exit(0)
sys.exit(2)
""",
        )

        write_executable(
            fake_bin / "zenity",
            f"""#!{sys.executable}
import json, pathlib, sys
log = pathlib.Path({str(log_path)!r})
with log.open("a", encoding="utf-8") as handle:
    handle.write(json.dumps({{"cmd": "zenity", "args": sys.argv[1:]}}) + "\\n")
sys.exit({zenity_exit})
""",
        )

        write_executable(
            fake_bin / "systemctl",
            f"""#!{sys.executable}
import json, pathlib, sys
log = pathlib.Path({str(log_path)!r})
with log.open("a", encoding="utf-8") as handle:
    handle.write(json.dumps({{"cmd": "systemctl", "args": sys.argv[1:]}}) + "\\n")
if "start" in sys.argv:
    pathlib.Path({str(started_flag)!r}).write_text("1", encoding="utf-8")
sys.exit(0)
""",
        )

        apk_path = temp_dir / "sample.apk"
        apk_path.write_bytes(b"placeholder")
        env = os.environ.copy()
        env["PATH"] = f"{fake_bin}:{env.get('PATH', '')}"
        env["PYTHONDONTWRITEBYTECODE"] = "1"
        return env, log_path, apk_path

    def _read_calls(self, log_path: Path) -> list[dict]:
        if not log_path.exists():
            return []
        return [
            json.loads(line)
            for line in log_path.read_text(encoding="utf-8").splitlines()
            if line.strip()
        ]

    def test_verified_install_starts_service_on_demand_and_binds_signer(self):
        signer = "1" * 64
        digest = "2" * 64
        payload = {
            "protocol": 1,
            "request_id": "inspect-1",
            "ok": True,
            "data": {
                "package_name": "org.example.app",
                "label": "Example",
                "version_name": "1.0",
                "version_code": 1,
                "sha256": digest,
                "signer_sha256": signer,
                "requested_permissions": ["android.permission.INTERNET"],
                "supported_abis": ["x86_64"],
                "signature": {
                    "Verified": {
                        "verifier": f"apk-v2/v3-webpki;scheme=v2;signer={signer};algorithms=0x0103"
                    }
                },
            },
        }
        with tempfile.TemporaryDirectory(dir=REPO_TMP) as tmp:
            env, log_path, apk = self._setup_sandbox(
                Path(tmp), payload, zenity_exit=0, initially_running=False
            )
            proc = subprocess.run(
                [sys.executable, "-B", str(SCRIPT), str(apk)],
                env=env,
                capture_output=True,
                text=True,
                check=False,
            )
            self.assertEqual(proc.returncode, 0, proc.stderr)
            calls = self._read_calls(log_path)
            self.assertEqual(calls[0]["args"][0], "inspect")
            self.assertTrue(
                any(
                    c["cmd"] == "systemctl"
                    and c["args"] == ["--user", "start", "mai-package-service.service"]
                    for c in calls
                )
            )
            install_calls = [
                c["args"]
                for c in calls
                if c["cmd"] == "mai-package-service" and c["args"][0] == "install"
            ]
            self.assertEqual(len(install_calls), 1)
            self.assertIn("--expected-package", install_calls[0])
            self.assertIn("org.example.app", install_calls[0])
            self.assertIn("--expected-sha256", install_calls[0])
            self.assertIn(digest, install_calls[0])
            self.assertIn("--expected-signer", install_calls[0])
            self.assertIn(signer, install_calls[0])
            self.assertIn("--approve-permission", install_calls[0])
            self.assertIn("android.permission.INTERNET", install_calls[0])

    def test_cancelled_review_exits_130_without_starting_service_or_installing(self):
        signer = "3" * 64
        payload = {
            "protocol": 1,
            "request_id": "inspect-2",
            "ok": True,
            "data": {
                "package_name": "org.example.app",
                "sha256": "4" * 64,
                "signer_sha256": signer,
                "requested_permissions": [],
                "signature": {
                    "Verified": {
                        "verifier": f"apk-v2/v3-webpki;scheme=v2;signer={signer};algorithms=0x0103"
                    }
                },
            },
        }
        with tempfile.TemporaryDirectory(dir=REPO_TMP) as tmp:
            env, log_path, apk = self._setup_sandbox(
                Path(tmp), payload, zenity_exit=1, initially_running=False
            )
            proc = subprocess.run(
                [sys.executable, "-B", str(SCRIPT), str(apk)],
                env=env,
                capture_output=True,
                text=True,
                check=False,
            )
            self.assertEqual(proc.returncode, 130)
            calls = self._read_calls(log_path)
            self.assertFalse(any(c["cmd"] == "systemctl" for c in calls))
            self.assertFalse(
                any(
                    c["cmd"] == "mai-package-service" and c["args"][0] in ("install", "update")
                    for c in calls
                )
            )

    def test_unsigned_apk_is_blocked_without_starting_service(self):
        payload = {
            "protocol": 1,
            "request_id": "inspect-3",
            "ok": True,
            "data": {
                "package_name": "org.example.unsigned",
                "sha256": "5" * 64,
                "requested_permissions": [],
                "signature": "Unsupported",
            },
        }
        with tempfile.TemporaryDirectory(dir=REPO_TMP) as tmp:
            env, log_path, apk = self._setup_sandbox(
                Path(tmp), payload, zenity_exit=0, initially_running=False
            )
            proc = subprocess.run(
                [sys.executable, "-B", str(SCRIPT), str(apk)],
                env=env,
                capture_output=True,
                text=True,
                check=False,
            )
            self.assertEqual(proc.returncode, 1)
            self.assertIn("signature is not verified", proc.stderr)
            calls = self._read_calls(log_path)
            self.assertFalse(any(c["cmd"] == "systemctl" for c in calls))
            self.assertFalse(
                any(
                    c["cmd"] == "mai-package-service" and c["args"][0] == "install"
                    for c in calls
                )
            )

    def test_verified_update_mode_invokes_update_op(self):
        signer = "6" * 64
        payload = {
            "protocol": 1,
            "request_id": "inspect-4",
            "ok": True,
            "data": {
                "package_name": "org.example.app",
                "sha256": "7" * 64,
                "signer_sha256": signer,
                "requested_permissions": [],
                "signature": {
                    "Verified": {
                        "verifier": f"apk-v2/v3-webpki;scheme=v3;signer={signer};algorithms=0x0101"
                    }
                },
            },
        }
        with tempfile.TemporaryDirectory(dir=REPO_TMP) as tmp:
            env, log_path, apk = self._setup_sandbox(Path(tmp), payload, zenity_exit=0)
            proc = subprocess.run(
                [sys.executable, "-B", str(SCRIPT), "--update", str(apk)],
                env=env,
                capture_output=True,
                text=True,
                check=False,
            )
            self.assertEqual(proc.returncode, 0, proc.stderr)
            calls = self._read_calls(log_path)
            update_calls = [
                c["args"]
                for c in calls
                if c["cmd"] == "mai-package-service" and c["args"][0] == "update"
            ]
            self.assertEqual(len(update_calls), 1)
            self.assertIn(signer, update_calls[0])

    def test_bundle_extensions_rejected_before_service_invocation(self):
        with tempfile.TemporaryDirectory(dir=REPO_TMP) as tmp:
            env, log_path, _ = self._setup_sandbox(Path(tmp), {}, zenity_exit=0)
            bundle = Path(tmp) / "split.xapk"
            bundle.write_bytes(b"PK")
            proc = subprocess.run(
                [sys.executable, "-B", str(SCRIPT), str(bundle)],
                env=env,
                capture_output=True,
                text=True,
                check=False,
            )
            self.assertEqual(proc.returncode, 2)
            self.assertIn("XAPK", proc.stderr)
            calls = self._read_calls(log_path)
            self.assertFalse(any(c["cmd"] == "mai-package-service" for c in calls))


class LauncherAndCliRoutingTests(unittest.TestCase):
    def test_mark_android_launch_routes_default_and_flags_through_mark_apk(self):
        launcher = BIN_DIR / "mark-android-launch"
        with tempfile.TemporaryDirectory(dir=REPO_TMP) as tmp:
            tmp_path = Path(tmp)
            fake_bin = tmp_path / "bin"
            fake_bin.mkdir()
            log_path = tmp_path / "router.log"

            write_executable(
                fake_bin / "mark-apk",
                f"""#!/usr/bin/env bash
printf 'mark-apk %s\\n' "$*" >> {str(log_path)!r}
if [[ "$1" == "install" && "${{2:-}}" == *cancel.apk ]]; then
  exit 130
fi
printf '{{"ok":true}}\\n'
""",
            )
            write_executable(
                fake_bin / "waydroid",
                f"""#!/usr/bin/env bash
printf 'DIRECT-WAYDROID %s\\n' "$*" >> {str(log_path)!r}
exit 99
""",
            )
            write_executable(
                fake_bin / "notify-send",
                f"""#!/usr/bin/env bash
printf 'notify-send %s\\n' "$*" >> {str(log_path)!r}
""",
            )

            env = os.environ.copy()
            env["PATH"] = f"{fake_bin}:/usr/bin:/bin"

            # Default invocation -> mark-apk show-full-ui (never direct waydroid).
            res = subprocess.run(
                ["bash", str(launcher)], env=env, capture_output=True, text=True, check=False
            )
            self.assertEqual(res.returncode, 0, res.stderr)

            # --app, --install, --update, --list, --status, --diagnostics
            for argv in (
                ["--app", "org.example.app"],
                ["--install", "/tmp/demo.apk"],
                ["--update", "/tmp/demo-v2.apk"],
                ["--list"],
                ["--status"],
                ["--diagnostics"],
            ):
                r = subprocess.run(
                    ["bash", str(launcher), *argv],
                    env=env,
                    capture_output=True,
                    text=True,
                    check=False,
                )
                self.assertEqual(r.returncode, 0, f"{argv}: {r.stderr}")

            # Cancellation propagates exit 130 without an error notification.
            cancel = subprocess.run(
                ["bash", str(launcher), "--install", "/tmp/cancel.apk"],
                env=env,
                capture_output=True,
                text=True,
                check=False,
            )
            self.assertEqual(cancel.returncode, 130)

            lines = log_path.read_text(encoding="utf-8").splitlines()
            self.assertFalse(any(line.startswith("DIRECT-WAYDROID") for line in lines))
            self.assertIn("mark-apk show-full-ui", lines)
            self.assertIn("mark-apk launch org.example.app", lines)
            self.assertIn("mark-apk install /tmp/demo.apk", lines)
            self.assertIn("mark-apk update /tmp/demo-v2.apk", lines)
            self.assertIn("mark-apk list", lines)
            self.assertIn("mark-apk status", lines)
            self.assertIn("mark-apk diagnostics", lines)
            self.assertFalse(
                any("installation failed" in line for line in lines)
            )

    def test_mark_android_launch_handles_missing_waydroid_without_gapps(self):
        launcher = BIN_DIR / "mark-android-launch"
        with tempfile.TemporaryDirectory(dir=REPO_TMP) as tmp:
            fake_bin = Path(tmp) / "bin"
            fake_bin.mkdir()
            write_executable(fake_bin / "mark-apk", "#!/usr/bin/env bash\nexit 0\n")
            env = {"PATH": f"{fake_bin}:/usr/bin:/bin", "HOME": tmp}
            res = subprocess.run(
                ["bash", str(launcher)], env=env, capture_output=True, text=True, check=False
            )
            self.assertEqual(res.returncode, 1)
            self.assertIn("Waydroid runtime is not installed", res.stderr)
            self.assertIn("sudo waydroid init", res.stderr)
            self.assertNotIn("GAPPS", res.stderr)

    def test_mark_apk_routes_all_subcommands_through_mai_service_and_review(self):
        mark_apk = BIN_DIR / "mark-apk"
        with tempfile.TemporaryDirectory(dir=REPO_TMP) as tmp:
            tmp_path = Path(tmp)
            fake_bin = tmp_path / "bin"
            fake_bin.mkdir()
            log_path = tmp_path / "apk.log"
            sample_apk = tmp_path / "app.apk"
            sample_apk.write_bytes(b"PK")

            write_executable(
                fake_bin / "mark-apk-review-install",
                f"""#!/usr/bin/env bash
printf 'review %s\\n' "$*" >> {str(log_path)!r}
""",
            )
            write_executable(
                fake_bin / "mai-package-service",
                f"""#!/usr/bin/env bash
printf 'service %s\\n' "$*" >> {str(log_path)!r}
printf '{{"ok":true}}\\n'
""",
            )
            env = {"PATH": f"{fake_bin}:/usr/bin:/bin", "HOME": tmp}
            for argv in (
                ["install", str(sample_apk)],
                ["update", str(sample_apk)],
                ["inspect", str(sample_apk)],
                ["list"],
                ["uninstall", "org.example.app"],
                ["verify", "org.example.app"],
                ["launch", "org.example.app"],
                ["show-full-ui"],
                ["reconcile"],
                ["status"],
                ["diagnostics"],
            ):
                r = subprocess.run(
                    ["bash", str(mark_apk), *argv],
                    env=env,
                    capture_output=True,
                    text=True,
                    check=False,
                )
                self.assertEqual(r.returncode, 0, f"{argv}: {r.stderr}")

            lines = log_path.read_text(encoding="utf-8").splitlines()
            self.assertIn(f"review -- {sample_apk}", lines)
            self.assertIn(f"review --update -- {sample_apk}", lines)
            self.assertIn(f"service inspect -- {sample_apk}", lines)
            self.assertIn("service list-installed", lines)
            self.assertIn("service uninstall org.example.app", lines)
            self.assertIn("service verify org.example.app", lines)
            self.assertIn("service launch org.example.app", lines)
            self.assertIn("service show-full-ui", lines)
            self.assertIn("service reconcile", lines)
            self.assertIn("service status", lines)
            self.assertIn("service diagnostics", lines)

    def test_compat_center_routes_android_actions_through_mai_only(self):
        compat = (BIN_DIR / "mark-compat-center").read_text(encoding="utf-8")
        self.assertIn('exec mark-apk install "$APK"', compat)
        self.assertIn('exec mark-apk update "$APK"', compat)
        self.assertIn("exec mark-android-launch", compat)
        self.assertIn("mark-apk list", compat)
        self.assertIn("mark-apk diagnostics", compat)
        self.assertNotIn("waydroid app list", compat)
        self.assertNotIn("mark-android-manager", compat)
        self.assertNotIn("GAPPS", compat)


class MaiIsoPackagingSourceTests(unittest.TestCase):
    def test_profile_declares_executable_modes_for_service_clients(self):
        profile = ROOT / "os/arch-base/profiles/desktop/profiledef.sh"
        contents = profile.read_text(encoding="utf-8")
        self.assertIn('"/usr/local/bin/mai-package-service"]="0:0:755"', contents)
        self.assertIn('"/usr/local/bin/mark-apk-review-install"]="0:0:755"', contents)
        self.assertIn('"/usr/local/bin/mark-apk"]="0:0:755"', contents)
        self.assertIn('"/usr/local/bin/mark-android-launch"]="0:0:755"', contents)
        self.assertIn('"/usr/local/bin/mark-compat-center"]="0:0:755"', contents)

    def test_user_unit_is_on_demand_and_non_blocking_for_boot(self):
        unit = AIROOTFS / "usr/lib/systemd/user/mai-package-service.service"
        contents = unit.read_text(encoding="utf-8")
        self.assertIn("ExecStart=/usr/local/bin/mai-package-service serve", contents)
        self.assertIn("ConditionFileIsExecutable=/usr/local/bin/mai-package-service", contents)
        self.assertNotIn("ConditionPathIsExecutable=", contents)
        self.assertNotIn("WantedBy=", contents)

        parser = configparser.ConfigParser(interpolation=None)
        parser.read_string(contents)
        self.assertIn("Unit", parser)
        self.assertIn("Service", parser)
        self.assertNotIn("Install", parser)
        self.assertEqual(parser["Service"]["Restart"], "no")
        self.assertEqual(parser["Service"]["KillSignal"], "SIGINT")
        self.assertEqual(parser["Service"]["KillMode"], "mixed")

    def test_iso_builder_requires_and_stages_the_service_artifact(self):
        builder = ROOT / "scripts/build/build-desktop-iso.sh"
        contents = builder.read_text(encoding="utf-8")
        self.assertIn("build-mai-package-service.sh", contents)
        self.assertIn("sha256sum --check", contents)
        self.assertIn("mai-package-service", contents)

    def test_launcher_and_cli_install_paths_require_review(self):
        launcher = (BIN_DIR / "mark-android-launch").read_text(encoding="utf-8")
        package_cli = (BIN_DIR / "mark-apk").read_text(encoding="utf-8")
        repo_package_cli = (ROOT / "android/package-manager/mark-apk").read_text(encoding="utf-8")
        overlay_mgr = (BIN_DIR / "mark-android-manager").read_text(encoding="utf-8")
        repo_mgr = (ROOT / "android/container-manager/mark-android-manager").read_text(encoding="utf-8")
        self.assertIn('mark-apk install "$apk_path"', launcher)
        self.assertIn('mark-apk-review-install -- "$APK"', package_cli)
        self.assertEqual(package_cli, repo_package_cli)
        self.assertEqual(overlay_mgr, repo_mgr)
        self.assertNotIn("sudo waydroid app install", package_cli)
        self.assertNotIn("sudo waydroid start", overlay_mgr)
        self.assertNotIn("waydroid init -s GAPPS", overlay_mgr)
        self.assertNotIn("waydroid show-full-ui", launcher)
        self.assertNotIn("waydroid session start", launcher)
        self.assertNotIn("GAPPS", launcher)

    def test_apk_mime_registration_xml_is_valid_and_does_not_hijack_zip(self):
        mime_xml = AIROOTFS / "usr/share/mime/packages/mark-apk.xml"
        tree = ET.parse(mime_xml)
        root = tree.getroot()
        ns = {"m": "http://www.freedesktop.org/standards/shared-mime-info"}
        mime_type = root.find("m:mime-type", ns)
        self.assertIsNotNone(mime_type)
        self.assertEqual(mime_type.attrib["type"], "application/vnd.android.package-archive")
        subclass = mime_type.find("m:sub-class-of", ns)
        self.assertIsNotNone(subclass)
        self.assertEqual(subclass.attrib["type"], "application/zip")
        glob = mime_type.find("m:glob", ns)
        self.assertIsNotNone(glob)
        self.assertEqual(glob.attrib["pattern"], "*.apk")
        # Generic ZIP magic would misclassify .zip/.docx/.jar archives as APKs.
        self.assertIsNone(mime_type.find("m:magic", ns))

    def test_desktop_entries_and_mimeapps_bind_apk_double_click_to_review(self):
        apps_dir = AIROOTFS / "usr/share/applications"

        installer = configparser.ConfigParser(interpolation=None)
        installer.read(apps_dir / "mark-apk-installer.desktop", encoding="utf-8")
        entry = installer["Desktop Entry"]
        self.assertEqual(entry["Type"], "Application")
        self.assertEqual(entry["Exec"], "/usr/local/bin/mark-apk-review-install -- %f")
        self.assertEqual(entry["MimeType"], "application/vnd.android.package-archive;")
        self.assertEqual(entry["NoDisplay"], "true")
        self.assertEqual(entry["Terminal"], "false")

        launcher = configparser.ConfigParser(interpolation=None)
        launcher.read(apps_dir / "mark-android-apps.desktop", encoding="utf-8")
        lentry = launcher["Desktop Entry"]
        self.assertEqual(lentry["Type"], "Application")
        self.assertEqual(lentry["Exec"], "/usr/local/bin/mark-android-launch")
        self.assertEqual(lentry["Terminal"], "false")

        mimeapps = configparser.ConfigParser(interpolation=None)
        mimeapps.read(apps_dir / "mimeapps.list", encoding="utf-8")
        self.assertEqual(
            mimeapps["Default Applications"]["application/vnd.android.package-archive"],
            "mark-apk-installer.desktop",
        )
        # Ensure we did not override any Linux application MIME defaults.
        self.assertEqual(
            list(mimeapps["Default Applications"].keys()),
            ["application/vnd.android.package-archive"],
        )

    def test_offline_service_builder_enforces_offline_gates(self):
        builder = ROOT / "scripts/build/build-mai-package-service.sh"
        contents = builder.read_text(encoding="utf-8")
        self.assertIn("CARGO_NET_OFFLINE=true", contents)
        self.assertIn("--locked --offline", contents)
        self.assertIn("PYTHONDONTWRITEBYTECODE=1", contents)
        self.assertIn("sha256sum", contents)
        self.assertNotIn('test_tmpdir="/tmp"', contents)

    def test_desktop_profile_includes_mai_desktop_dependencies_without_google_blobs(self):
        packages = {
            raw.split("#", 1)[0].strip()
            for raw in (ROOT / "os/arch-base/profiles/desktop/packages.x86_64")
            .read_text(encoding="utf-8")
            .splitlines()
            if raw.split("#", 1)[0].strip()
        }
        for required in ("python", "zenity", "libnotify", "wl-clipboard", "xdg-desktop-portal"):
            self.assertIn(required, packages)
        for forbidden in ("gapps", "google-play-services", "android-emulator", "qemu-full"):
            self.assertNotIn(forbidden, packages)

    def test_iso_package_manifests_are_consistent_and_duplicate_free(self):
        def parse_manifest(path: Path) -> list[str]:
            return [
                raw.split("#", 1)[0].strip()
                for raw in path.read_text(encoding="utf-8").splitlines()
                if raw.split("#", 1)[0].strip()
            ]

        base = parse_manifest(ROOT / "os/packages/base.x86_64")
        base_profile = parse_manifest(ROOT / "os/arch-base/profiles/base/packages.x86_64")
        desktop = parse_manifest(ROOT / "os/packages/desktop.x86_64")
        desktop_profile = parse_manifest(ROOT / "os/arch-base/profiles/desktop/packages.x86_64")

        self.assertEqual(base, base_profile)
        self.assertEqual(desktop, desktop_profile)
        self.assertEqual(len(desktop_profile), len(set(desktop_profile)))
        self.assertTrue((set(base) - {"linux"}).issubset(set(desktop_profile)))
        self.assertIn("linux-zen", desktop_profile)
        self.assertNotIn("linux", desktop_profile)
        self.assertIn("sddm", desktop_profile)
        # Required by desktop/leos-notepad (sourceview5 = "0.11").
        self.assertIn("gtksourceview5", desktop_profile)

    def test_offline_service_builder_fails_closed_when_toolchain_absent(self):
        env = os.environ.copy()
        env["MAI_TOOLCHAIN_DIR"] = str(ROOT / "builds/tmp/__nonexistent_rust_1_89_0__")
        env["MAI_ARTIFACT_PATH"] = str(ROOT / "builds/tmp/__nonexistent_mai_service_artifact__")
        proc = subprocess.run(
            ["bash", str(ROOT / "scripts/build/build-mai-package-service.sh")],
            env=env,
            capture_output=True,
            text=True,
            check=False,
        )
        self.assertEqual(proc.returncode, 2, proc.stderr)
        self.assertIn("Rust 1.89.0 toolchain is missing", proc.stderr)

    def test_offline_service_builder_rejects_external_toolchain_override(self):
        env = os.environ.copy()
        env["MAI_TOOLCHAIN_DIR"] = "/tmp/outside-repo-toolchain"
        env["MAI_ARTIFACT_PATH"] = str(ROOT / "builds/tmp/__nonexistent_mai_service_artifact__")
        proc = subprocess.run(
            ["bash", str(ROOT / "scripts/build/build-mai-package-service.sh")],
            env=env,
            capture_output=True,
            text=True,
            check=False,
        )
        self.assertEqual(proc.returncode, 2, proc.stderr)
        self.assertIn("must stay inside repository root", proc.stderr)

    def test_offline_service_builder_refuses_to_overwrite_existing_artifact(self):
        probe = ROOT / "builds/tmp/__existing_mai_artifact_guard_test__"
        probe.parent.mkdir(parents=True, exist_ok=True)
        probe.write_bytes(b"existing-artifact")
        try:
            env = os.environ.copy()
            env["MAI_ARTIFACT_PATH"] = str(probe)
            proc = subprocess.run(
                ["bash", str(ROOT / "scripts/build/build-mai-package-service.sh")],
                env=env,
                capture_output=True,
                text=True,
                check=False,
            )
            self.assertEqual(proc.returncode, 4, proc.stderr)
            self.assertIn("Refusing to overwrite existing MAI service artifact", proc.stderr)
        finally:
            probe.unlink(missing_ok=True)

    def test_source_overlay_has_no_leftover_transient_staged_binaries(self):
        self.assertFalse((BIN_DIR / "mai-package-service").exists())
        self.assertFalse((BIN_DIR / "mark-hardware").exists())
        gitignore = (ROOT / ".gitignore").read_text(encoding="utf-8")
        self.assertIn(
            "/os/arch-base/profiles/desktop/airootfs/usr/local/bin/mark-hardware",
            gitignore,
        )
        builder = (ROOT / "scripts/build/build-desktop-iso.sh").read_text(encoding="utf-8")
        self.assertIn('sha256sum --check "$mai_artifact.sha256"', builder)
        self.assertIn('sha256sum --check "$artifact.sha256"', builder)
        self.assertIn("Refusing to overwrite an existing desktop overlay file", builder)

    def test_desktop_iso_builder_passes_overlay_guards_and_fails_closed_at_toolchain_gate(self):
        env = os.environ.copy()
        env["MAI_TOOLCHAIN_DIR"] = str(ROOT / "builds/tmp/__nonexistent_rust_1_89_0__")
        env["MAI_ARTIFACT_PATH"] = str(ROOT / "builds/tmp/__nonexistent_mai_service_artifact__")
        proc = subprocess.run(
            ["bash", str(ROOT / "scripts/build/build-desktop-iso.sh")],
            env=env,
            capture_output=True,
            text=True,
            check=False,
        )
        self.assertEqual(proc.returncode, 2, proc.stderr)
        self.assertNotIn("Refusing to overwrite", proc.stderr)
        self.assertIn("Rust 1.89.0 toolchain is missing", proc.stderr)
        self.assertFalse((BIN_DIR / "mai-package-service").exists())
        self.assertFalse((BIN_DIR / "mark-hardware").exists())

    def test_desktop_iso_builder_dry_run_verifies_reuse_gate_and_cleans_overlay(self):
        env = os.environ.copy()
        env["MAI_REUSE_VERIFIED_ARTIFACT"] = "1"
        env["MARK_HARDWARE_REUSE_VERIFIED_ARTIFACT"] = "1"
        env["MARKLINUX_ISO_DRY_RUN"] = "1"
        env["TMPDIR"] = str(REPO_TMP)
        proc = subprocess.run(
            ["bash", str(ROOT / "scripts/build/build-desktop-iso.sh")],
            env=env,
            capture_output=True,
            text=True,
            check=False,
        )
        self.assertEqual(proc.returncode, 0, proc.stderr)
        self.assertIn("Desktop ISO staging and profile preflight checks PASSED", proc.stdout)
        # Ensure trap removed both transient staged binaries from the source overlay.
        self.assertFalse((BIN_DIR / "mai-package-service").exists())
        self.assertFalse((BIN_DIR / "mark-hardware").exists())

    def test_live_user_init_refreshes_mime_and_desktop_caches_for_overlay(self):
        live_user = (BIN_DIR / "marklinux-live-user").read_text(encoding="utf-8")
        self.assertIn("/usr/bin/update-mime-database /usr/share/mime", live_user)
        self.assertIn("/usr/bin/update-desktop-database /usr/share/applications", live_user)

    def test_desktop_iso_builder_reuse_mode_rejects_symlink_or_corrupt_checksum(self):
        with tempfile.TemporaryDirectory(dir=REPO_TMP) as tmp:
            tmp_path = Path(tmp)
            fake_bin = tmp_path / "fake-mai-bin"
            fake_bin.write_bytes(b"real-bytes")
            (tmp_path / "fake-mai-bin.sha256").write_text(
                f"{'0' * 64}  {fake_bin}\n", encoding="utf-8"
            )
            env = os.environ.copy()
            env["MAI_REUSE_VERIFIED_ARTIFACT"] = "1"
            env["MAI_ARTIFACT_PATH"] = str(fake_bin)
            env["MARKLINUX_ISO_DRY_RUN"] = "1"
            proc = subprocess.run(
                ["bash", str(ROOT / "scripts/build/build-desktop-iso.sh")],
                env=env,
                capture_output=True,
                text=True,
                check=False,
            )
            self.assertNotEqual(proc.returncode, 0, "bad checksum must fail closed")
            self.assertFalse((BIN_DIR / "mai-package-service").exists())

            link_bin = tmp_path / "link-mai-bin"
            os.symlink(fake_bin, link_bin)
            (tmp_path / "link-mai-bin.sha256").write_text(
                f"{'0' * 64}  {link_bin}\n", encoding="utf-8"
            )
            env["MAI_ARTIFACT_PATH"] = str(link_bin)
            proc_link = subprocess.run(
                ["bash", str(ROOT / "scripts/build/build-desktop-iso.sh")],
                env=env,
                capture_output=True,
                text=True,
                check=False,
            )
            self.assertEqual(proc_link.returncode, 5)
            self.assertIn("non-symlink", proc_link.stderr)
            self.assertFalse((BIN_DIR / "mai-package-service").exists())


if __name__ == "__main__":
    unittest.main()
