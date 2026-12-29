# LEOS Shell — Third-Party Attribution

**Project:** Mark Linux
**Component:** LEOS Shell (`/etc/xdg/quickshell/caelestia`)
**Shell basis:** Caelestia Shell (`caelestia-dots/shell`)
**Document version:** M4.17.1-HOTFIX.2 (2026-12-06)

LEOS Shell is Mark Linux's branded distribution of the Caelestia desktop shell.
The upstream source is vendored at `shell-main/shell-main` and deployed to
`/etc/xdg/quickshell/caelestia`. Mark Linux modifications are limited to
branding, packaging integration, and the defect fixes listed below; upstream
licenses and copyright notices are preserved.

---

## 1. Caelestia Shell

- **Upstream:** https://github.com/caelestia-dots/shell
- **Revision used:** `40bb89f2fd489929ecfbdbcb31abcda6295ead14`
  (`v2.5.0-82-g40bb89f2`)
- **License:** GNU General Public License v3.0 (GPL-3.0)
- **License text:** `/usr/share/licenses/caelestia-shell/LICENSE` and
  `/etc/xdg/quickshell/caelestia/LICENSE`

### Mark Linux modifications

- Branding: "LEOS Shell" name, Mark Linux logo overlay in
  `components/Logo.qml`, and LEOS attribution in
  `modules/nexus/pages/AboutPage.qml`.
- Crash reporting: the upstream crash-report URL is not used; crash reports
  are intentionally not sent to the upstream tracker
  (`QS_CRASHREPORT_URL` is left unset in `shell.qml`).
- Resource optimization: the `QS_DROP_EXPENSIVE_FONTS=1` pragma is
  intentionally not set because dropping fonts caused invisible shell text
  (see M4.16.13 report). Fonts are shipped unmodified.
- About page: the installed `caelestia-cli` version regex captures the full
  packaged version string (for example `1.1.4.dev68+g13f595489-1`) and does
  not match the "not installed" state.
- Packaging: deployed under `/etc/xdg/quickshell/caelestia`; the redundant
  `/usr/lib/qt6/qml/qs` shadow tree is not installed. Quickshell resolves
  `qs.*` imports from the active configuration directory via `qs:@/`.

---

## 2. Quickshell

- **Upstream:** https://github.com/quickshell-mirror/quickshell
- **Packaged version:** 0.3.2 (Arch Linux package `quickshell 0.3.2-1`)
- **License:** GNU Lesser General Public License v3.0 (LGPL-3.0)
- **License text:** `/usr/share/licenses/quickshell/LICENSE`

Quickshell is used as an unmodified distribution package. Its QML plugin
modules are statically registered in the packaged binary by upstream design;
no plugin shared objects are expected under `/usr/lib/qt6/qml/Quickshell`.

---

## 3. caelestia-cli

- **Upstream:** https://github.com/caelestia-dots/cli
- **Packaged version:** `1.1.4.dev68+g13f595489-1`
- **License:** GNU General Public License v3.0 (GPL-3.0)
- **License text:** `/usr/share/licenses/caelestia-cli/LICENSE`

The CLI is used as an unmodified distribution package.

---

## 4. Fonts and assets

- **Google Sans Flex** variable font
  (`assets/google-sans-flex/GoogleSansFlex-VariableFont_GRAD,ROND,opsz,slnt,wdth,wght.ttf`)
  is licensed under the **SIL Open Font License 1.1**. The license text is
  shipped alongside the font at
  `/etc/xdg/quickshell/caelestia/assets/google-sans-flex/LICENSE`.
- Other assets shipped with Caelestia Shell remain covered by the upstream
  GPL-3.0 license unless a separate license file is present in their
  directory.

---

## 5. Source availability

The corresponding source for the GPL-3.0 components is available in the Mark
Linux source tree:

- Caelestia Shell (modified): `shell-main/shell-main`
- Quickshell: upstream release corresponding to Arch package `0.3.2-1`
- caelestia-cli: upstream release corresponding to Arch package
  `1.1.4.dev68+g13f595489-1`

Mark Linux does not charge for these components and does not impose additional
restrictions beyond those of their upstream licenses.
