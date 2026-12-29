# Mark Linux Custom Package Repository — Signing & Trust Policy

This document defines the cryptographic signing, verification, and key lifecycle
policy for the `[marklinux-custom]` pacman repository used by the Mark Linux
`0.0.3_dev` desktop ISO profile.

## 1. Core Security Rules

1. **`SigLevel = Never` is forbidden.**
   - `os/arch-base/profiles/desktop/pacman.conf` enforces:
     - Global default (official `[core]` and `[extra]`): `SigLevel = Required DatabaseOptional`
     - Custom repository (`[marklinux-custom]`): `SigLevel = Required DatabaseRequired`
2. **Private signing keys are NEVER stored in Git, inside `H:\LinuxOSbykrlmrk`, or inside any ISO.**
   - The signing key lives only on the dedicated operator/release build machine (preferably hardware-backed or offline GPG home outside the repository).
3. **PKGBUILDs are NEVER executed as `root`.**
   - `scripts/build/build-custom-repo.sh` refuses `EUID == 0` and builds strictly as an unprivileged Arch build user.
4. **Upstream source integrity is never bypassed.**
   - `makepkg` must never be invoked with `--skipchecksums`, `--skipinteg`, or `--skippgpcheck`.
   - For `wlogout` (which uses upstream `md5sums` + GPG `.sig`), operator must import upstream key `F4FDB18A9937358364B276E9E25D679AF73C6D2F` before building so `makepkg` enforces cryptographic PGP verification.

## 2. Key Generation (Offline / External Operator Host Only)

Generate a dedicated signing key outside the repository:

```bash
export GNUPGHOME="$HOME/.gnupg-marklinux-release"
install -d -m 0700 "$GNUPGHOME"
gpg --full-generate-key
# Recommended: ECC (sign only) Ed25519 (or RSA 4096), 2-year expiration,
# UID: "Mark Linux Package Signing Key <release@marklinux.local>"
gpg --fingerprint --with-colons | awk -F: '$1 == "fpr" { print $10; exit }'
```

Keep the secret key backed up securely offline. Never copy `$GNUPGHOME` into the repository.

## 3. Public Key Distribution & Trust Bootstrap

Export **only** the public key into the desktop ISO keyring directory:

```bash
KEY_FPR="<40-HEX-CHAR-FINGERPRINT>"
KEYRING_DIR="/mnt/h/LinuxOSbykrlmrk/os/arch-base/profiles/desktop/airootfs/usr/share/pacman/keyrings"
install -d -m 0755 "$KEYRING_DIR"
gpg --export "$KEY_FPR" > "$KEYRING_DIR/marklinux.gpg"
printf '%s:4:\n' "$KEY_FPR" > "$KEYRING_DIR/marklinux-trusted"
: > "$KEYRING_DIR/marklinux-revoked"
```

On the native Arch ISO build host (before running `mkarchiso`):

```bash
sudo pacman-key --add "$KEYRING_DIR/marklinux.gpg"
sudo pacman-key --lsign-key "$KEY_FPR"
```

Inside the target ISO/installed system, `pacman-key --populate archlinux marklinux`
imports the distributed public key and trust/revocation lists without shipping
any secret key material.

## 4. Building & Signing `[marklinux-custom]`

Run as an **unprivileged** user on a native Arch Linux `x86_64` host:

```bash
export MARKLINUX_SIGNING_KEY_FPR="<40-HEX-CHAR-FINGERPRINT>"
bash /mnt/h/LinuxOSbykrlmrk/scripts/build/build-custom-repo.sh
```

The script:
1. Verifies `EUID != 0` and checks that `os/custom-repo/packages.json` parses cleanly.
2. Clones each pinned AUR repository into `builds/tmp/custom-repo-build/` and verifies `git rev-parse HEAD == aur_commit`.
3. Builds each package with `makepkg --clean --syncdeps --noconfirm --sign --key "$MARKLINUX_SIGNING_KEY_FPR"`.
4. Indexes and signs the database with `repo-add --sign --verify --key "$MARKLINUX_SIGNING_KEY_FPR"`.
5. Verifies every `.pkg.tar.zst.sig` and `marklinux-custom.db.tar.zst.sig` with `gpg --verify`.
6. Writes `builds/custom-repo/x86_64/SHA256SUMS`.

Before running `mkarchiso`, `scripts/build/build-desktop-iso.sh` and
`scripts/build/verify-desktop-iso-preflight.sh` invoke
`scripts/build/verify-custom-repo.sh`, which verifies `SHA256SUMS`, rejects any
private key material in the keyring directory, checks every pinned package entry
in `marklinux-custom.db.tar.zst`, and enforces that every `gpg --status-fd=1 --verify`
`VALIDSIG` signing fingerprint is listed in `marklinux-trusted` and absent from
`marklinux-revoked`.

## 5. Key Rotation & Revocation

1. **Planned rotation (90 days before expiry):**
   - Generate new key `KEY_FPR_NEW`.
   - Append `KEY_FPR_NEW` to `marklinux.gpg` and `marklinux-trusted` while keeping `KEY_FPR_OLD` trusted during the transition window.
   - Re-sign all packages and `marklinux-custom.db.tar.zst` with `KEY_FPR_NEW`.
   - After transition completes, remove `KEY_FPR_OLD` from `marklinux-trusted`.
2. **Emergency compromise revocation:**
   - Generate a revocation certificate (`gpg --gen-revoke`).
   - Append the compromised fingerprint to `marklinux-revoked` and remove it from `marklinux-trusted`.
   - Rebuild and re-sign all packages and the repository database from clean pinned sources with a new key.
   - Re-verify `SHA256SUMS` and regenerate the desktop ISO.

## 6. Current Status (0.0.3_dev)

- **Policy, manifest, and build script:** `SOURCE VERIFIED`
- **Built & signed `[marklinux-custom]` packages and database:** `BLOCKED` (requires a native Arch Linux `x86_64` build host with `makepkg`, `repo-add`, and an external operator GPG signing key).
