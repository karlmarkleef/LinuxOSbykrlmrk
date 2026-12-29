# Mark Linux Custom Package Repository (`[marklinux-custom]`)

This directory stores the pinned, audited provenance manifest and signing policy
for desktop ISO packages that are not available in the official Arch Linux
`[core]` or `[extra]` repositories.

## Package Classification Summary (Verified Against Live Arch DBs)

Out of **121** direct packages in `os/arch-base/profiles/desktop/packages.x86_64`:
- **11** packages come from official Arch `[core]` (PGP-signed).
- **105** packages come from official Arch `[extra]` (PGP-signed) — including
  `quickshell`, `songrec`, `gpu-screen-recorder`, `ttf-material-symbols-variable`,
  `sddm`, `linux-zen`, `linux-zen-headers`, `nvidia-open-dkms`, `lxc`, and `waydroid`.
- **5** packages come from audited AUR sources and must be built and GPG-signed
  into `builds/custom-repo/x86_64` via `scripts/build/build-custom-repo.sh`:
  - `breeze-plus` (`6.28.0-1`)
  - `darkly` (`0.5.49-1`)
  - `ttf-readex-pro` (`1.204-2`)
  - `ttf-twemoji` (`17.0.2-3`)
  - `wlogout` (`1.2.2-0`)

See `packages.json` for pinned AUR commits, upstream checksums, PGP keys, and
per-package security audit notes, and `SIGNING_POLICY.md` for signing and trust
bootstrap procedures.
