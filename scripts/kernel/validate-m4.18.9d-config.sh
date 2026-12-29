#!/usr/bin/env bash
# Mark Linux / LEOS — M4.18.9D kernel configuration validation.
#
# Read-only with respect to the existing kernel build artifacts: the current
# .config is copied to a versioned output directory and all Kconfig work is
# performed on that copy. The live .config, vmlinux, bzImage and System.map
# are not modified.
#
# Usage: scripts/kernel/validate-m4.18.9d-config.sh
set -euo pipefail

SCRIPT_DIR=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
REPO_ROOT=$(cd "$SCRIPT_DIR/../.." && pwd)
KERNEL_SRC="$REPO_ROOT/kernel/linux-gregkh"
FRAGMENT="$REPO_ROOT/kernel/configs/leos-m4.18.9d.fragment"
OUT="$REPO_ROOT/kernel/build/m4.18.9d"

[ -d "$KERNEL_SRC" ] || { echo "missing kernel source: $KERNEL_SRC" >&2; exit 1; }
[ -f "$FRAGMENT" ] || { echo "missing fragment: $FRAGMENT" >&2; exit 1; }
[ -f "$KERNEL_SRC/.config" ] || { echo "missing base .config" >&2; exit 1; }

mkdir -p "$OUT"

echo "== recording base config and artifact state =="
if [ ! -f "$OUT/config.base" ]; then
    cp "$KERNEL_SRC/.config" "$OUT/config.base"
fi
sha256sum "$OUT/config.base"
stat -c '%n|%s|%y' \
    "$KERNEL_SRC/.config" \
    "$KERNEL_SRC/include/config/auto.conf" \
    "$KERNEL_SRC/include/generated/autoconf.h" \
    "$KERNEL_SRC/vmlinux" \
    "$KERNEL_SRC/arch/x86/boot/bzImage" \
    > "$OUT/artifacts.before.txt"
cat "$OUT/artifacts.before.txt"

echo "== merging fragment (no make) =="
rm -f "$OUT/.config"
"$KERNEL_SRC/scripts/kconfig/merge_config.sh" -m -O "$OUT" \
    "$OUT/config.base" "$FRAGMENT"

echo "== running olddefconfig on the copy =="
make -C "$KERNEL_SRC" KCONFIG_CONFIG="$OUT/.config" olddefconfig

echo "== recording post-validation artifact state =="
stat -c '%n|%s|%y' \
    "$KERNEL_SRC/.config" \
    "$KERNEL_SRC/include/config/auto.conf" \
    "$KERNEL_SRC/include/generated/autoconf.h" \
    "$KERNEL_SRC/vmlinux" \
    "$KERNEL_SRC/arch/x86/boot/bzImage" \
    > "$OUT/artifacts.after.txt"
cat "$OUT/artifacts.after.txt"

cp "$OUT/.config" "$OUT/config.validated"
sha256sum "$OUT/config.validated"

echo "== producing diff =="
set +e
diff -u --label config.base --label config.validated \
    "$OUT/config.base" "$OUT/config.validated" > "$OUT/config.diff"
RC=$?
set -e
if [ "$RC" -gt 1 ]; then echo "diff failed rc=$RC" >&2; exit "$RC"; fi
echo "diff lines: $(wc -l < "$OUT/config.diff")"

FAIL=0
echo "== checking fragment settings =="
for sym in CONFIG_DRM_SIMPLEDRM CONFIG_SYSFB_SIMPLEFB; do
    if grep -q "^${sym}=y$" "$FRAGMENT"; then
        echo "OK   ${sym}=y in fragment"
    else
        echo "FAIL ${sym}: fragment must contain ${sym}=y" >&2
        FAIL=1
    fi
done

echo "== validating required symbols =="
check() {
    local sym="$1" want="$2"
    local got
    got=$(grep -E "^${sym}=" "$OUT/config.validated" | head -1 | cut -d= -f2-)
    if [ "$got" = "$want" ]; then
        echo "OK   ${sym}=${got}"
    else
        echo "FAIL ${sym}: want '${want}' got '${got:-<absent>}'" >&2
        return 1
    fi
}
check CONFIG_SQUASHFS y || FAIL=1
check CONFIG_SQUASHFS_XZ y || FAIL=1
check CONFIG_EROFS_FS y || FAIL=1
check CONFIG_EROFS_FS_ZIP y || FAIL=1
check CONFIG_EROFS_FS_ZIP_LZMA y || FAIL=1
check CONFIG_OVERLAY_FS y || FAIL=1
check CONFIG_USER_NS y || FAIL=1
check CONFIG_MEMCG y || FAIL=1
check CONFIG_BRIDGE y || FAIL=1
check CONFIG_VETH y || FAIL=1
check CONFIG_ANDROID_BINDER_IPC y || FAIL=1
check CONFIG_ANDROID_BINDERFS y || FAIL=1
check CONFIG_ANDROID_BINDER_DEVICES '"binder,hwbinder,vndbinder"' || FAIL=1
check CONFIG_DRM_VMWGFX y || FAIL=1
check CONFIG_DRM_FBDEV_EMULATION y || FAIL=1
check CONFIG_FRAMEBUFFER_CONSOLE y || FAIL=1
check CONFIG_FB_CORE y || FAIL=1
check CONFIG_VMXNET3 y || FAIL=1
check CONFIG_VMWARE_PVSCSI y || FAIL=1
check CONFIG_MOUSE_PS2_VMMOUSE y || FAIL=1
check CONFIG_DRM_SIMPLEDRM y || FAIL=1
check CONFIG_SYSFB_SIMPLEFB y || FAIL=1

echo "== checking dropped dangling symbols =="
if grep -qE '^CONFIG_(ASHMEM|FS_BINDER)=' "$OUT/config.validated"; then
    echo "FAIL dangling symbols remain" >&2
    FAIL=1
else
    echo "OK   ASHMEM / FS_BINDER absent"
fi

echo "== checking base artifact immutability =="
if diff -q "$OUT/artifacts.before.txt" "$OUT/artifacts.after.txt" >/dev/null; then
    echo "OK   kernel build artifacts unchanged"
else
    echo "FAIL kernel build artifacts changed during validation" >&2
    diff -u "$OUT/artifacts.before.txt" "$OUT/artifacts.after.txt" >&2 || true
    FAIL=1
fi

if [ "$FAIL" -ne 0 ]; then
    echo "VALIDATION FAILED" >&2
    exit 1
fi
echo "VALIDATION PASSED"
