#!/usr/bin/env python3
"""Native-speed real-CPU ARM32/ARM64 translation execution, crash forensics & benchmark harness.

Replaces multi-hour QEMU TCG software emulation for ARM translation verification by
mounting the real Waydroid Android 13 ``system.img`` and ``vendor.img`` read-only with
a real Linux ``overlayfs`` inside the isolated ``builds/arch-build-env/arch-env.sh``
ext4 workspace, then executing:

  1. Real ``mark-arm-bridge`` CLI (``detect``, ``install``, ``verify``,
     ``switch-backend``, ``install --replace`` enforcement, ``repair``, ``rollback``,
     ``uninstall``, ``--safe-translator-mode``) with strict pinned SHA-256 digests
     across all 5 cached upstream payloads:
       - ``libndk_a13_68734c52`` (Google libndk_translation 0.2.3, ARM32 + ARM64)
       - ``libhoudini_hpe_2f8f0886`` (Intel HPE-14 UKW1.260829.001, ARM32 + ARM64)
       - ``libhoudini_r130_740353bf`` (Intel ChromeOS R130, ARM32 + ARM64)
       - ``libhoudini_hpe_ukw1_7e21ea3f`` (Intel HPE Android 14 UKW1.250103.001, ARM32 + ARM64)
       - ``teto_a13_v1_0_0`` (Berberis/Teto 16.0.0 + nbpoke, Apache-2.0, ARM64-only)
  2. Real Android 13 Bionic ``NativeBridgeItf`` initialization, namespace creation,
     multi-library ``DT_NEEDED`` / ``dlopen`` chain loading, ``getTrampoline()``, and
     **actual translated ARM64 & ARM32 code execution** via ``nb_exec_probe64`` and
     ``nb_exec_probe32`` against real FOSS APK libraries:
       - VLC-Android 3.7.1 (``libc++_shared.so`` -> ``libvlc.so`` 38-42 MB ->
         ``libvlcjni.so`` / ``libmla.so``): invokes ``libvlc_get_version()``,
         ``libvlc_get_compiler()``, and ``libvlc_get_changeset()`` via NativeBridge!
       - KeePassDX (``libaes.so``, ``libargon2.so``)
       - NewPipe (``libsqliteJni.so`` with ``libandroid.so`` dependency)
       - Termux (``libtermux.so``)
       - Native ``x86_64`` control (``VLC-Android-3.7.1-x86_64.apk``), tested both in
         clean baseline and after intentional missing/corrupt bridge init failures.
  3. Symmetric PID >= 2 direct ELF execution (``linker --list``, ``app_process``,
     ``libsyncthingnative.so --version``) across all 5 backends, plus Go 1.27
     ``libsyncthingnative.so`` crash forensics across ``NDK_TRANSLATION_MODE`` /
     ``NDK_TRANSLATION_FLAGS`` combinations and ptrace/strace syscall tail capture.
  4. Real-CPU performance & stability benchmarks (cold load+invoke, 10x in-process
     warm invocations, 10x repeated process runs, CPU user+sys ms, Peak RSS ``VmHWM``,
     and 20-cycle startup/shutdown stability) across native ``x86_64``, ``libndk``,
     ``libhoudini`` HPE-14, and ``teto``.

Scope honesty:
  - Proves real-CPU x86_64 -> ARM32/ARM64 NativeBridge execution, multi-lib ELF
    translation, crash diagnostics, and CLI lifecycle on the host CPU (e.g. AMD Ryzen 5
    5600X).
  - Full Waydroid Android Framework (``system_server``, ``/dev/binderfs``,
    SurfaceFlinger, Hyprland GUI) and physical Intel CPU testing require bare-metal
    execution via ``scripts/testing/run_waydroid_arm_apk_matrix.sh``.
"""

from __future__ import annotations

import hashlib
import json
import math
import os
import pathlib
import shutil
import signal
import statistics
import subprocess
import sys
import time
import zipfile

ROOT = pathlib.Path(__file__).resolve().parents[2]
ARCH_ENV = ROOT / "builds/arch-build-env/arch-env.sh"
ARCH_ROOT = ROOT / "builds/arch-build-env/root"
MARK_ARM_BRIDGE = ROOT / "os/arch-base/profiles/desktop/airootfs/usr/local/bin/mark-arm-bridge"
SYSTEM_IMG = ROOT / "builds/cache/waydroid-images/system.img"
VENDOR_IMG = ROOT / "builds/cache/waydroid-images/vendor.img"
DOWNLOADS_DIR = ROOT / "builds/arm-translation-cache/downloads"
APKS_DIR = ROOT / "builds/arm-translation-cache/apks"
OUT_JSON = ROOT / "builds/logs/native-arm-translation-validation.json"

# ---------------------------------------------------------------------------
# Embedded Android 13 Bionic NativeBridge execution & benchmark probe (64 & 32-bit)
# ---------------------------------------------------------------------------
NB_EXEC_PROBE_C = r"""
/* Pure freestanding types (zero glibc headers): compiles cleanly for both x86_64
 * and i386 (-m32) with -std=gnu11 or C23, linking purely against Android 13 Bionic. */
#include <stdbool.h>
#define NULL ((void *)0)
typedef unsigned char uint8_t;
typedef unsigned int uint32_t;
typedef int int32_t;
typedef unsigned long long uint64_t;
typedef unsigned long size_t;

extern void *dlopen(const char *filename, int flags);
extern void *dlsym(void *handle, const char *symbol);
extern int dlclose(void *handle);
extern char *dlerror(void);
extern int printf(const char *fmt, ...);
extern int fflush(void *stream);
extern int strcmp(const char *a, const char *b);
extern size_t strlen(const char *s);
extern int snprintf(char *str, size_t size, const char *fmt, ...);
extern int atoi(const char *s);
extern int getpid(void);
extern int open(const char *path, int flags, ...);
extern long read(int fd, void *buf, size_t count);
extern int close(int fd);

struct my_timespec {
    long tv_sec;
    long tv_nsec;
};
struct my_timeval {
    long tv_sec;
    long tv_usec;
};
struct my_rusage {
    struct my_timeval ru_utime;
    struct my_timeval ru_stime;
    long ru_maxrss;
    long ru_pad[13];
};

extern int clock_gettime(int clk_id, struct my_timespec *tp);
extern int getrusage(int who, struct my_rusage *usage);

struct structors {
    void (**preinit_array)(void);
    void (**init_array)(void);
    void (**fini_array)(void);
};

extern void __libc_init(void *raw_args,
                        void (*onexit)(void),
                        int (*slingshot)(int, char **, char **),
                        const struct structors *structors);

#if defined(__LP64__)
#define BIONIC_RTLD_NOW    0x00002
#define BIONIC_RTLD_GLOBAL 0x00100
#else
#define BIONIC_RTLD_NOW    0x00000
#define BIONIC_RTLD_GLOBAL 0x00002
#endif
#define CLOCK_MONOTONIC 1
#define RUSAGE_SELF 0
#define O_RDONLY 0

struct NativeBridgeRuntimeCallbacks {
    const char *(*getMethodShorty)(void *env, void *mid);
    uint32_t (*getNativeMethodCount)(void *env, void *clazz);
    uint32_t (*getNativeMethods)(void *env, void *clazz, void *methods, uint32_t method_count);
};

static const char *dummy_getMethodShorty(void *env, void *mid) {
    (void)env; (void)mid;
    return NULL;
}
static uint32_t dummy_getNativeMethodCount(void *env, void *clazz) {
    (void)env; (void)clazz;
    return 0;
}
static uint32_t dummy_getNativeMethods(void *env, void *clazz, void *methods, uint32_t count) {
    (void)env; (void)clazz; (void)methods; (void)count;
    return 0;
}

static const struct NativeBridgeRuntimeCallbacks g_runtime_cbs = {
    dummy_getMethodShorty,
    dummy_getNativeMethodCount,
    dummy_getNativeMethods,
};

/* Android 13+ NativeBridgeCallbacks (API 33 v6 through Teto v8) */
struct NativeBridgeCallbacks {
    uint32_t version;
    bool (*initialize)(const struct NativeBridgeRuntimeCallbacks *runtime_cbs,
                       const char *private_dir,
                       const char *instruction_set);
    void *(*loadLibrary)(const char *libpath, int flag);
    void *(*getTrampoline)(void *handle, const char *name, const char *shorty, uint32_t len);
    bool (*isSupported)(const char *libpath);
    const void *(*getAppEnv)(const char *abi);
    /* v2 */
    bool (*isCompatibleWith)(uint32_t bridge_version);
    void *(*getSignalHandler)(int signal);
    /* v3 */
    int (*unloadLibrary)(void *handle);
    const char *(*getError)(void);
    bool (*isPathSupported)(const char *path);
    bool (*initAnonymousNamespace)(const char *public_ns_sonames, const char *anon_ns_lib_path);
    void *(*createNamespace)(const char *name,
                             const char *ld_library_path,
                             const char *default_library_path,
                             uint64_t type,
                             const char *permitted_when_isolated_path,
                             void *parent_ns);
    bool (*linkNamespaces)(void *from, void *to, const char *shared_libs_sonames);
    void *(*loadLibraryExt)(const char *libpath, int flag, void *ns);
    /* v4 */
    void *(*getVendorNamespace)(void);
    /* v5 */
    void *(*getExportedNamespace)(const char *name);
    /* v6 */
    void (*preZygoteFork)(void);
    /* v7 */
    void *(*getTrampolineWithJNICallType)(void *handle, const char *name,
                                          const char *shorty, uint32_t len, int jni_call_type);
    /* v8 */
    void *(*getTrampolineForFunctionPointer)(const void *method, const char *shorty,
                                             uint32_t len, int jni_call_type);
    bool (*isNativeBridgeFunctionPointer)(const void *method);
};

static uint64_t now_ns(void) {
    struct my_timespec ts;
    ts.tv_sec = 0;
    ts.tv_nsec = 0;
    clock_gettime(CLOCK_MONOTONIC, &ts);
    return (uint64_t)ts.tv_sec * 1000000000ULL + (uint64_t)ts.tv_nsec;
}

static void print_json_str(const char *s) {
    if (!s) {
        printf("null");
        return;
    }
    printf("\"");
    for (const unsigned char *p = (const unsigned char *)s; *p; p++) {
        unsigned char c = *p;
        if (c == '\"') printf("\\\"");
        else if (c == '\\') printf("\\\\");
        else if (c == '\n') printf("\\n");
        else if (c == '\r') printf("\\r");
        else if (c == '\t') printf("\\t");
        else if (c < 0x20 || c >= 0x7f) printf("\\u%04x", (unsigned)c);
        else printf("%c", (char)c);
    }
    printf("\"");
}

static long parse_proc_status_kb(const char *key) {
    char buf[8192];
    int fd = open("/proc/self/status", O_RDONLY);
    if (fd < 0) return -1;
    long n = read(fd, buf, sizeof(buf) - 1);
    close(fd);
    if (n <= 0) return -1;
    buf[n] = '\0';
    size_t klen = strlen(key);
    const char *p = buf;
    while (*p) {
        size_t i = 0;
        while (i < klen && p[i] == key[i]) i++;
        if (i == klen && p[klen] == ':') {
            p += klen + 1;
            while (*p == ' ' || *p == '\t') p++;
            long val = 0;
            while (*p >= '0' && *p <= '9') {
                val = val * 10 + (*p - '0');
                p++;
            }
            return val;
        }
        while (*p && *p != '\n') p++;
        if (*p == '\n') p++;
    }
    return -1;
}

static void split_spec(const char *spec, char *a, size_t alen, char *b, size_t blen,
                       char *c, size_t clen, char *d, size_t dlen) {
    char *outs[4] = { a, b, c, d };
    size_t lens[4] = { alen, blen, clen, dlen };
    for (int k = 0; k < 4; k++) {
        if (outs[k] && lens[k] > 0) outs[k][0] = '\0';
    }
    int idx = 0;
    size_t pos = 0;
    for (const char *p = spec; *p && idx < 4; p++) {
        if (*p == '|') {
            if (outs[idx] && pos < lens[idx]) outs[idx][pos] = '\0';
            idx++;
            pos = 0;
        } else {
            if (outs[idx] && pos + 1 < lens[idx]) {
                outs[idx][pos++] = *p;
                outs[idx][pos] = '\0';
            }
        }
    }
}

/* Dummy JNIEnv table so JNI trampolines wrapping env never dereference NULL */
static void *g_dummy_jni_vtable[256];
static void *g_dummy_jni_env = (void *)g_dummy_jni_vtable;

struct LoadSpec {
    const char *raw;
    bool is_extra_sym;
};

__attribute__((used, visibility("hidden")))
int main_entry(int argc, char **argv, char **envp) {
    (void)envp;
    const char *bridge_path = NULL;
    const char *fail_bridge_path = NULL;
    const char *isa = NULL;
    const char *cache_dir = "/data/local/tmp/nb_cache";
    const char *lib_dir = "/data/local/tmp";
    bool native_dlopen = false;
    int bench_iters = 0;

    const char *sup_paths[16];
    int n_sup = 0;
    struct LoadSpec specs[32];
    int n_specs = 0;

    for (int i = 1; i < argc; i++) {
        if (strcmp(argv[i], "--bridge") == 0 && i + 1 < argc) {
            bridge_path = argv[++i];
        } else if (strcmp(argv[i], "--fail-bridge") == 0 && i + 1 < argc) {
            fail_bridge_path = argv[++i];
        } else if (strcmp(argv[i], "--native-dlopen") == 0) {
            native_dlopen = true;
        } else if (strcmp(argv[i], "--isa") == 0 && i + 1 < argc) {
            isa = argv[++i];
        } else if (strcmp(argv[i], "--cache-dir") == 0 && i + 1 < argc) {
            cache_dir = argv[++i];
        } else if (strcmp(argv[i], "--lib-dir") == 0 && i + 1 < argc) {
            lib_dir = argv[++i];
        } else if (strcmp(argv[i], "--check-supported") == 0 && i + 1 < argc && n_sup < 16) {
            sup_paths[n_sup++] = argv[++i];
        } else if (strcmp(argv[i], "--load") == 0 && i + 1 < argc && n_specs < 32) {
            specs[n_specs].raw = argv[++i];
            specs[n_specs].is_extra_sym = false;
            n_specs++;
        } else if (strcmp(argv[i], "--extra-sym") == 0 && i + 1 < argc && n_specs < 32) {
            specs[n_specs].raw = argv[++i];
            specs[n_specs].is_extra_sym = true;
            n_specs++;
        } else if (strcmp(argv[i], "--bench-iters") == 0 && i + 1 < argc) {
            bench_iters = atoi(argv[++i]);
        }
    }

    int bits = (int)(sizeof(void *) * 8);
    int pid = getpid();
    uint64_t t_start = now_ns();

    printf("{\"pid\":%d,\"bits\":%d,\"mode\":", pid, bits);
    print_json_str(native_dlopen ? "native_dlopen" : "native_bridge");

    /* Optional negative bridge test before native control */
    if (fail_bridge_path) {
        dlerror();
        void *fh = dlopen(fail_bridge_path, BIONIC_RTLD_NOW);
        const char *ferr = dlerror();
        printf(",\"fail_bridge_test\":{\"path\":");
        print_json_str(fail_bridge_path);
        printf(",\"dlopen_failed_as_expected\":%s,\"error\":", fh == NULL ? "true" : "false");
        print_json_str(ferr);
        printf("}");
        if (fh) dlclose(fh);
    }

    struct NativeBridgeCallbacks *itf = NULL;
    void *bridge_handle = NULL;
    void *nb_ns = NULL;
    bool init_ok = false;
    bool anon_ns_ok = false;
    bool ns_ok = false;
    bool link_ns_ok = false;
    uint64_t init_ns = 0;

    if (!native_dlopen) {
        if (!bridge_path) {
            printf(",\"ok\":false,\"error\":\"missing --bridge\"}\n");
            fflush(NULL);
            return 2;
        }
        if (!isa) isa = (bits == 64) ? "arm64" : "arm";
        printf(",\"bridge\":");
        print_json_str(bridge_path);
        printf(",\"isa\":");
        print_json_str(isa);

        dlerror();
        bridge_handle = dlopen(bridge_path, BIONIC_RTLD_NOW | BIONIC_RTLD_GLOBAL);
        if (!bridge_handle) {
            const char *err = dlerror();
            printf(",\"ok\":false,\"stage\":\"dlopen\",\"error\":");
            print_json_str(err ? err : "unknown");
            printf("}\n");
            fflush(NULL);
            return 1;
        }
        itf = (struct NativeBridgeCallbacks *)dlsym(bridge_handle, "NativeBridgeItf");
        if (!itf) {
            const char *err = dlerror();
            printf(",\"ok\":false,\"stage\":\"dlsym\",\"error\":");
            print_json_str(err ? err : "missing NativeBridgeItf");
            printf("}\n");
            fflush(NULL);
            return 1;
        }

        uint64_t t_i0 = now_ns();
        if (itf->initialize) {
            init_ok = itf->initialize(&g_runtime_cbs, cache_dir, isa);
        }
        init_ns = now_ns() - t_i0;
        const char *init_err = (!init_ok && itf->version >= 3 && itf->getError) ? itf->getError() : NULL;

        printf(",\"version\":%u", itf->version);
        printf(",\"callbacks\":{\"initialize\":%s,\"loadLibrary\":%s,\"getTrampoline\":%s,"
               "\"isSupported\":%s,\"isCompatibleWith\":%s,\"getSignalHandler\":%s,"
               "\"unloadLibrary\":%s,\"getError\":%s,\"isPathSupported\":%s,"
               "\"initAnonymousNamespace\":%s,\"createNamespace\":%s,\"linkNamespaces\":%s,"
               "\"loadLibraryExt\":%s,\"getVendorNamespace\":%s,\"getExportedNamespace\":%s,"
               "\"preZygoteFork\":%s,\"getTrampolineWithJNICallType\":%s,"
               "\"getTrampolineForFunctionPointer\":%s,\"isNativeBridgeFunctionPointer\":%s}",
               itf->initialize ? "true" : "false",
               itf->loadLibrary ? "true" : "false",
               itf->getTrampoline ? "true" : "false",
               itf->isSupported ? "true" : "false",
               (itf->version >= 2 && itf->isCompatibleWith) ? "true" : "false",
               (itf->version >= 2 && itf->getSignalHandler) ? "true" : "false",
               (itf->version >= 3 && itf->unloadLibrary) ? "true" : "false",
               (itf->version >= 3 && itf->getError) ? "true" : "false",
               (itf->version >= 3 && itf->isPathSupported) ? "true" : "false",
               (itf->version >= 3 && itf->initAnonymousNamespace) ? "true" : "false",
               (itf->version >= 3 && itf->createNamespace) ? "true" : "false",
               (itf->version >= 3 && itf->linkNamespaces) ? "true" : "false",
               (itf->version >= 3 && itf->loadLibraryExt) ? "true" : "false",
               (itf->version >= 4 && itf->getVendorNamespace) ? "true" : "false",
               (itf->version >= 5 && itf->getExportedNamespace) ? "true" : "false",
               (itf->version >= 6 && itf->preZygoteFork) ? "true" : "false",
               (itf->version >= 7 && itf->getTrampolineWithJNICallType) ? "true" : "false",
               (itf->version >= 8 && itf->getTrampolineForFunctionPointer) ? "true" : "false",
               (itf->version >= 8 && itf->isNativeBridgeFunctionPointer) ? "true" : "false");

        printf(",\"initialize\":{\"ok\":%s,\"duration_ms\":%.3f,\"error\":",
               init_ok ? "true" : "false", (double)init_ns / 1e6);
        print_json_str(init_err);
        printf("}");

        if (init_ok && itf->version >= 3) {
            const char *pub_sonames =
                "libc.so:libm.so:libdl.so:liblog.so:libEGL.so:libGLESv2.so:libGLESv3.so:"
                "libandroid.so:libstdc++.so:libz.so:libjnigraphics.so:libOpenSLES.so:"
                "libmediandk.so:libnativewindow.so:libvulkan.so";
            char search_paths[1024];
            snprintf(search_paths, sizeof(search_paths), "%s:%s",
                     lib_dir, (bits == 64) ? "/system/lib64/arm64" : "/system/lib/arm");
            if (itf->initAnonymousNamespace) {
                anon_ns_ok = itf->initAnonymousNamespace(pub_sonames, search_paths);
            }
            void *def_ns = NULL;
            if (itf->version >= 5 && itf->getExportedNamespace) {
                def_ns = itf->getExportedNamespace("default");
            }
            if (itf->createNamespace && def_ns != NULL) {
                /* ANDROID_NAMESPACE_TYPE_SHARED (2) with valid default parent_ns + explicit linkNamespaces */
                nb_ns = itf->createNamespace("mark_apk_ns", search_paths, search_paths, 2ULL, search_paths, def_ns);
                ns_ok = (nb_ns != NULL);
                if (nb_ns && itf->linkNamespaces) {
                    link_ns_ok = itf->linkNamespaces(nb_ns, def_ns, pub_sonames);
                }
            }
        }
        printf(",\"namespace\":{\"lib_dir\":");
        print_json_str(lib_dir);
        printf(",\"init_anonymous_ok\":%s,\"create_namespace_ok\":%s,\"link_namespaces_ok\":%s}",
               anon_ns_ok ? "true" : "false", ns_ok ? "true" : "false", link_ns_ok ? "true" : "false");

        /* Check isSupported AFTER initialize() */
        printf(",\"is_supported_probes\":[");
        for (int i = 0; i < n_sup; i++) {
            bool sup = (itf->isSupported != NULL) ? itf->isSupported(sup_paths[i]) : false;
            printf("%s{\"path\":", i > 0 ? "," : "");
            print_json_str(sup_paths[i]);
            printf(",\"is_supported\":%s}", sup ? "true" : "false");
        }
        printf("]");
    }

    /* Load libraries & invoke trampolines / symbols */
    printf(",\"loads\":[");
    void *last_handle = NULL;
    const char *last_lib_path = NULL;
    void *bench_fn = NULL;
    bool bench_is_native = false;
    const char *bench_sym_name = NULL;
    bool all_loads_ok = true;

    for (int i = 0; i < n_specs; i++) {
        char f0[512], f1[256], f2[64], f3[64];
        split_spec(specs[i].raw, f0, sizeof(f0), f1, sizeof(f1), f2, sizeof(f2), f3, sizeof(f3));

        void *h = NULL;
        const char *lib_path = NULL;
        const char *sym_name = NULL;
        const char *shorty = NULL;
        const char *invoke = NULL;
        uint64_t load_ns = 0;
        const char *load_err = NULL;

        if (!specs[i].is_extra_sym) {
            lib_path = f0;
            sym_name = f1[0] ? f1 : NULL;
            shorty = f2[0] ? f2 : NULL;
            invoke = f3[0] ? f3 : "none";

            uint64_t tl0 = now_ns();
            if (native_dlopen) {
                dlerror();
                h = dlopen(lib_path, BIONIC_RTLD_NOW | BIONIC_RTLD_GLOBAL);
                if (!h) load_err = dlerror();
            } else if (init_ok) {
                if (nb_ns && itf->version >= 3 && itf->loadLibraryExt) {
                    h = itf->loadLibraryExt(lib_path, BIONIC_RTLD_NOW, nb_ns);
                }
                if (!h && itf->loadLibrary) {
                    h = itf->loadLibrary(lib_path, BIONIC_RTLD_NOW);
                }
                if (!h && itf->version >= 3 && itf->getError) {
                    load_err = itf->getError();
                }
            } else {
                load_err = "bridge_initialize_failed";
            }
            load_ns = now_ns() - tl0;
            last_handle = h;
            last_lib_path = lib_path;
        } else {
            h = last_handle;
            lib_path = last_lib_path ? last_lib_path : "";
            sym_name = f0[0] ? f0 : NULL;
            shorty = f1[0] ? f1 : NULL;
            invoke = f2[0] ? f2 : "none";
        }

        void *tramp = NULL;
        uint64_t tramp_ns = 0;
        const char *tramp_err = NULL;
        bool invoked = false;
        const char *ret_str = NULL;
        uint64_t call_ns = 0;

        if (h && sym_name) {
            uint64_t tt0 = now_ns();
            if (native_dlopen) {
                dlerror();
                tramp = dlsym(h, sym_name);
                if (!tramp) tramp_err = dlerror();
            } else if (itf && itf->getTrampoline) {
                const char *sh = (shorty && strcmp(shorty, "NULL") != 0) ? shorty : NULL;
                uint32_t shlen = sh ? (uint32_t)strlen(sh) : 0U;
                tramp = itf->getTrampoline(h, sym_name, sh, shlen);
                if (!tramp && itf->version >= 3 && itf->getError) {
                    tramp_err = itf->getError();
                }
            }
            tramp_ns = now_ns() - tt0;

            if (tramp && invoke && strcmp(invoke, "str0") == 0) {
                uint64_t tc0 = now_ns();
                if (native_dlopen) {
                    typedef const char *(*str0_native_fn)(void);
                    ret_str = ((str0_native_fn)tramp)();
                } else {
                    typedef const char *(*str0_jni_fn)(void *, void *);
                    ret_str = ((str0_jni_fn)tramp)(&g_dummy_jni_env, NULL);
                }
                call_ns = now_ns() - tc0;
                invoked = true;
                if (!bench_fn && bench_iters > 0) {
                    bench_fn = tramp;
                    bench_is_native = native_dlopen;
                    bench_sym_name = sym_name;
                }
            }
        }

        bool item_ok = (h != NULL) && (sym_name == NULL || tramp != NULL) &&
                       (!invoke || strcmp(invoke, "str0") != 0 || (invoked && ret_str != NULL && ret_str[0] != '\0'));
        if (!item_ok) all_loads_ok = false;

        printf("%s{\"extra_sym\":%s,\"path\":", i > 0 ? "," : "", specs[i].is_extra_sym ? "true" : "false");
        print_json_str(lib_path);
        printf(",\"loaded\":%s,\"load_ms\":%.3f,\"load_error\":", h != NULL ? "true" : "false", (double)load_ns / 1e6);
        print_json_str(load_err);
        printf(",\"symbol\":");
        print_json_str(sym_name);
        printf(",\"trampoline_ok\":%s,\"trampoline_ms\":%.3f,\"trampoline_error\":",
               tramp != NULL ? "true" : "false", (double)tramp_ns / 1e6);
        print_json_str(tramp_err);
        printf(",\"invoked\":%s,\"call_ms\":%.4f,\"return_str\":",
               invoked ? "true" : "false", (double)call_ns / 1e6);
        print_json_str(ret_str);
        printf(",\"ok\":%s}", item_ok ? "true" : "false");
    }
    printf("]");

    /* Warm in-process invocation benchmark */
    if (bench_fn && bench_iters > 0) {
        printf(",\"warm_bench\":{\"symbol\":");
        print_json_str(bench_sym_name);
        printf(",\"iters\":%d,\"iter_us\":[", bench_iters);
        for (int k = 0; k < bench_iters; k++) {
            uint64_t tb0 = now_ns();
            const char *s = NULL;
            if (bench_is_native) {
                typedef const char *(*str0_native_fn)(void);
                s = ((str0_native_fn)bench_fn)();
            } else {
                typedef const char *(*str0_jni_fn)(void *, void *);
                s = ((str0_jni_fn)bench_fn)(&g_dummy_jni_env, NULL);
            }
            uint64_t dt = now_ns() - tb0;
            (void)s;
            printf("%s%.3f", k > 0 ? "," : "", (double)dt / 1e3);
        }
        printf("]}");
    }

    /* Resource telemetry */
    struct my_rusage ru;
    ru.ru_utime.tv_sec = 0; ru.ru_utime.tv_usec = 0;
    ru.ru_stime.tv_sec = 0; ru.ru_stime.tv_usec = 0;
    ru.ru_maxrss = 0;
    getrusage(RUSAGE_SELF, &ru);
    double cpu_user_ms = (double)ru.ru_utime.tv_sec * 1e3 + (double)ru.ru_utime.tv_usec / 1e3;
    double cpu_sys_ms = (double)ru.ru_stime.tv_sec * 1e3 + (double)ru.ru_stime.tv_usec / 1e3;
    long vm_hwm_kb = parse_proc_status_kb("VmHWM");
    long vm_rss_kb = parse_proc_status_kb("VmRSS");
    uint64_t total_ns = now_ns() - t_start;

    printf(",\"telemetry\":{\"wall_ms\":%.3f,\"cpu_user_ms\":%.3f,\"cpu_sys_ms\":%.3f,"
           "\"ru_maxrss_kb\":%ld,\"vm_hwm_kb\":%ld,\"vm_rss_kb\":%ld}",
           (double)total_ns / 1e6, cpu_user_ms, cpu_sys_ms, ru.ru_maxrss, vm_hwm_kb, vm_rss_kb);

    bool overall_ok = (native_dlopen || init_ok) && all_loads_ok;
    printf(",\"ok\":%s}\n", overall_ok ? "true" : "false");
    fflush(NULL);
    return overall_ok ? 0 : 1;
}

static void (*const empty_arr[])(void) = { (void (*)(void))-1, (void (*)(void))0 };

__attribute__((used, visibility("hidden")))
const struct structors s_structors = {
    (void (**)(void))empty_arr,
    (void (**)(void))empty_arr,
    (void (**)(void))empty_arr,
};

#if defined(__x86_64__)
__attribute__((naked)) void _start(void) {
    __asm__ volatile (
        "mov %%rsp, %%rdi\n\t"
        "xor %%rsi, %%rsi\n\t"
        "lea main_entry(%%rip), %%rdx\n\t"
        "lea s_structors(%%rip), %%rcx\n\t"
        "and $-16, %%rsp\n\t"
        "call __libc_init@PLT\n\t"
        "ud2\n\t"
        ::: "memory"
    );
}
#elif defined(__i386__)
__attribute__((naked)) void _start(void) {
    __asm__ volatile (
        "mov %%esp, %%eax\n\t"
        "call 1f\n\t"
        "1:\n\t"
        "pop %%ebx\n\t"
        "addl $_GLOBAL_OFFSET_TABLE_+[.-1b], %%ebx\n\t"
        "andl $-16, %%esp\n\t"
        "lea s_structors@GOTOFF(%%ebx), %%ecx\n\t"
        "pushl %%ecx\n\t"
        "lea main_entry@GOTOFF(%%ebx), %%ecx\n\t"
        "pushl %%ecx\n\t"
        "pushl $0\n\t"
        "pushl %%eax\n\t"
        "call __libc_init@PLT\n\t"
        "ud2\n\t"
        ::: "memory"
    );
}
#else
#error "Unsupported host architecture for nb_exec_probe"
#endif
"""

# ---------------------------------------------------------------------------
# Embedded lightweight ptrace syscall/signal tail tracer (fallback when host lacks strace)
# ---------------------------------------------------------------------------
MINI_STRACE_C = r"""
#define _GNU_SOURCE
#include <errno.h>
#include <signal.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/ptrace.h>
#include <sys/types.h>
#include <sys/user.h>
#include <sys/wait.h>
#include <time.h>
#include <unistd.h>

#define RING_SIZE 80
#define MAX_TIDS 512

struct TidState {
    pid_t tid;
    int in_syscall;
    unsigned long long nr;
    unsigned long long a0, a1, a2;
    int is32;
};

static struct TidState g_tids[MAX_TIDS];
static char g_ring[RING_SIZE][256];
static int g_ring_idx = 0;
static int g_ring_count = 0;
static int g_total_events = 0;
static int g_first_fatal_dumped = 0;

static void dump_ring(const char *header) {
    fprintf(stderr, "=== %s (total_events=%d, showing=%d) ===\n",
            header, g_total_events, g_ring_count);
    int start = (g_ring_count == RING_SIZE) ? g_ring_idx : 0;
    for (int i = 0; i < g_ring_count; i++) {
        fprintf(stderr, "%s\n", g_ring[(start + i) % RING_SIZE]);
    }
    fprintf(stderr, "=== END_%s ===\n", header);
}

static void ring_push(const char *line) {
    snprintf(g_ring[g_ring_idx], sizeof(g_ring[0]), "%s", line);
    g_ring_idx = (g_ring_idx + 1) % RING_SIZE;
    if (g_ring_count < RING_SIZE) g_ring_count++;
    g_total_events++;
}

static struct TidState *get_tid(pid_t tid) {
    for (int i = 0; i < MAX_TIDS; i++) {
        if (g_tids[i].tid == tid) return &g_tids[i];
    }
    for (int i = 0; i < MAX_TIDS; i++) {
        if (g_tids[i].tid == 0) {
            g_tids[i].tid = tid;
            g_tids[i].in_syscall = 0;
            return &g_tids[i];
        }
    }
    return &g_tids[0];
}

static void drop_tid(pid_t tid) {
    for (int i = 0; i < MAX_TIDS; i++) {
        if (g_tids[i].tid == tid) {
            g_tids[i].tid = 0;
            g_tids[i].in_syscall = 0;
            return;
        }
    }
}

static const char *sysname64(unsigned long long nr) {
    switch (nr) {
        case 0: return "read"; case 1: return "write"; case 2: return "open";
        case 3: return "close"; case 4: return "stat"; case 5: return "fstat";
        case 8: return "lseek"; case 9: return "mmap"; case 10: return "mprotect";
        case 11: return "munmap"; case 12: return "brk"; case 13: return "rt_sigaction";
        case 14: return "rt_sigprocmask"; case 15: return "rt_sigreturn";
        case 16: return "ioctl"; case 17: return "pread64"; case 20: return "writev";
        case 21: return "access"; case 24: return "sched_yield"; case 25: return "mremap";
        case 28: return "madvise"; case 35: return "nanosleep"; case 39: return "getpid";
        case 41: return "socket"; case 42: return "connect"; case 56: return "clone";
        case 59: return "execve"; case 60: return "exit"; case 61: return "wait4";
        case 63: return "uname"; case 72: return "fcntl"; case 79: return "getcwd";
        case 89: return "readlink"; case 97: return "getrlimit"; case 102: return "getuid";
        case 110: return "getppid"; case 131: return "sigaltstack"; case 157: return "prctl";
        case 158: return "arch_prctl"; case 186: return "gettid"; case 200: return "tkill";
        case 202: return "futex"; case 204: return "sched_getaffinity";
        case 218: return "set_tid_address"; case 228: return "clock_gettime";
        case 231: return "exit_group"; case 234: return "tgkill";
        case 257: return "openat"; case 262: return "newfstatat"; case 267: return "readlinkat";
        case 273: return "set_robust_list"; case 291: return "epoll_create1";
        case 293: return "pipe2"; case 302: return "prlimit64"; case 318: return "getrandom";
        case 324: return "membarrier"; case 332: return "statx"; case 334: return "rseq";
        case 435: return "clone3";
        default: return NULL;
    }
}

static const char *sysname32(unsigned long long nr) {
    switch (nr) {
        case 1: return "exit"; case 3: return "read"; case 4: return "write";
        case 5: return "open"; case 6: return "close"; case 11: return "execve";
        case 20: return "getpid"; case 45: return "brk"; case 54: return "ioctl";
        case 78: return "gettimeofday"; case 91: return "munmap"; case 120: return "clone";
        case 122: return "uname"; case 125: return "mprotect"; case 140: return "_llseek";
        case 174: return "rt_sigaction"; case 175: return "rt_sigprocmask";
        case 186: return "sigaltstack"; case 192: return "mmap2"; case 195: return "stat64";
        case 197: return "fstat64"; case 219: return "madvise"; case 221: return "fcntl64";
        case 224: return "gettid"; case 240: return "futex"; case 242: return "sched_getaffinity";
        case 243: return "set_thread_area"; case 252: return "exit_group";
        case 258: return "set_tid_address"; case 265: return "clock_gettime";
        case 270: return "tgkill"; case 295: return "openat"; case 300: return "fstatat64";
        case 311: return "set_robust_list"; case 331: return "pipe2";
        case 340: return "prlimit64"; case 355: return "getrandom";
        case 383: return "statx"; case 386: return "rseq"; case 403: return "clock_gettime64";
        case 435: return "clone3";
        default: return NULL;
    }
}

int main(int argc, char **argv) {
    int timeout_sec = 15;
    int max_events = 250000;
    int cmd_idx = 1;
    while (cmd_idx < argc) {
        if (strcmp(argv[cmd_idx], "--timeout") == 0 && cmd_idx + 1 < argc) {
            timeout_sec = atoi(argv[cmd_idx + 1]);
            cmd_idx += 2;
        } else if (strcmp(argv[cmd_idx], "--max-events") == 0 && cmd_idx + 1 < argc) {
            max_events = atoi(argv[cmd_idx + 1]);
            cmd_idx += 2;
        } else if (strcmp(argv[cmd_idx], "--") == 0) {
            cmd_idx++;
            break;
        } else {
            break;
        }
    }
    if (cmd_idx >= argc) {
        fprintf(stderr, "usage: mini_strace [--timeout N] -- <cmd> [args...]\n");
        return 2;
    }

    pid_t root = fork();
    if (root == 0) {
        ptrace(PTRACE_TRACEME, 0, NULL, NULL);
        raise(SIGSTOP);
        execvp(argv[cmd_idx], &argv[cmd_idx]);
        perror("execvp");
        _exit(127);
    }
    if (root < 0) {
        perror("fork");
        return 2;
    }

    int status = 0;
    if (waitpid(root, &status, 0) < 0) return 2;
    unsigned long opts = PTRACE_O_TRACESYSGOOD | PTRACE_O_TRACECLONE |
                         PTRACE_O_TRACEFORK | PTRACE_O_TRACEVFORK |
                         PTRACE_O_TRACEEXEC | PTRACE_O_EXITKILL;
    ptrace(PTRACE_SETOPTIONS, root, NULL, (void *)opts);
    ptrace(PTRACE_SYSCALL, root, NULL, NULL);

    struct timespec ts0;
    clock_gettime(CLOCK_MONOTONIC, &ts0);
    int exit_code = 0;

    while (1) {
        struct timespec ts1;
        clock_gettime(CLOCK_MONOTONIC, &ts1);
        if ((ts1.tv_sec - ts0.tv_sec) >= timeout_sec || g_total_events >= max_events) {
            kill(-root, SIGKILL);
            kill(root, SIGKILL);
            ring_push("TRACE_STOPPED: timeout_or_max_events");
            break;
        }
        pid_t tid = waitpid(-1, &status, __WALL);
        if (tid < 0) {
            if (errno == ECHILD) break;
            if (errno == EINTR) continue;
            break;
        }
        if (WIFEXITED(status)) {
            if (tid == root) exit_code = WEXITSTATUS(status);
            drop_tid(tid);
            continue;
        }
        if (WIFSIGNALED(status)) {
            char line[256];
            snprintf(line, sizeof(line), "KILLED tid=%d sig=%d", tid, WTERMSIG(status));
            ring_push(line);
            if (tid == root) exit_code = 128 + WTERMSIG(status);
            drop_tid(tid);
            continue;
        }
        if (!WIFSTOPPED(status)) continue;

        int sig = WSTOPSIG(status);
        unsigned int ev = (unsigned int)(status >> 16);
        if (ev != 0) {
            if (ev == PTRACE_EVENT_EXEC) {
                /* PTRACE_EVENT_EXEC fires before execve's syscall-exit stop */
                struct TidState *st = get_tid(tid);
                st->in_syscall = 1;
                char line[256];
                snprintf(line, sizeof(line), "EVENT_EXEC tid=%d", tid);
                ring_push(line);
            }
            ptrace(PTRACE_SYSCALL, tid, NULL, NULL);
            continue;
        }

        if (sig == (SIGTRAP | 0x80)) {
            struct user_regs_struct regs;
            if (ptrace(PTRACE_GETREGS, tid, NULL, &regs) == 0) {
                struct TidState *st = get_tid(tid);
                int is32 = (regs.cs == 0x23);
                long long rax_signed = is32 ? (int32_t)(regs.rax & 0xffffffffULL) : (long long)regs.rax;
                if (!st->in_syscall || rax_signed == -ENOSYS) {
                    st->in_syscall = 1;
                    st->is32 = is32;
                    st->nr = regs.orig_rax;
                    st->a0 = is32 ? (regs.rbx & 0xffffffffULL) : regs.rdi;
                    st->a1 = is32 ? (regs.rcx & 0xffffffffULL) : regs.rsi;
                    st->a2 = is32 ? (regs.rdx & 0xffffffffULL) : regs.rdx;
                } else {
                    st->in_syscall = 0;
                    const char *nm = st->is32 ? sysname32(st->nr) : sysname64(st->nr);
                    char nbuf[32];
                    if (!nm) {
                        snprintf(nbuf, sizeof(nbuf), "sys_%llu", st->nr);
                        nm = nbuf;
                    }
                    char line[256];
                    snprintf(line, sizeof(line), "[%s tid=%d] %s(0x%llx, 0x%llx, 0x%llx) = %lld (0x%llx)",
                             st->is32 ? "i386" : "x64", tid, nm, st->a0, st->a1, st->a2,
                             rax_signed, (unsigned long long)regs.rax);
                    ring_push(line);
                }
            }
            ptrace(PTRACE_SYSCALL, tid, NULL, NULL);
            continue;
        }

        /* Real signal */
        if (sig == SIGSEGV || sig == SIGABRT || sig == SIGTRAP ||
            sig == SIGILL || sig == SIGBUS || sig == SIGSYS || sig == SIGFPE) {
            siginfo_t si;
            struct user_regs_struct regs;
            memset(&si, 0, sizeof(si));
            memset(&regs, 0, sizeof(regs));
            ptrace(PTRACE_GETSIGINFO, tid, NULL, &si);
            ptrace(PTRACE_GETREGS, tid, NULL, &regs);
            char line[256];
            snprintf(line, sizeof(line),
                     "SIGNAL tid=%d sig=%d si_code=%d si_addr=%p rip=0x%llx rsp=0x%llx cs=0x%llx",
                     tid, sig, si.si_code, si.si_addr,
                     (unsigned long long)regs.rip, (unsigned long long)regs.rsp,
                     (unsigned long long)regs.cs);
            ring_push(line);
            if (!g_first_fatal_dumped) {
                g_first_fatal_dumped = 1;
                dump_ring("FIRST_FATAL_SIGNAL_SYSCALLS");
            }
        }
        ptrace(PTRACE_SYSCALL, tid, NULL, (void *)(long)sig);
    }

    if (!g_first_fatal_dumped) {
        dump_ring("MINI_STRACE_TAIL");
    }
    return exit_code;
}
"""


# ---------------------------------------------------------------------------
# Utilities
# ---------------------------------------------------------------------------
def run(
    cmd: list[str],
    *,
    timeout: float = 120.0,
    env: dict[str, str] | None = None,
    check: bool = False,
) -> dict[str, object]:
    t0 = time.monotonic()
    try:
        cp = subprocess.run(
            cmd,
            capture_output=True,
            text=True,
            timeout=timeout,
            env=env,
        )
        res: dict[str, object] = {
            "cmd": cmd,
            "rc": cp.returncode,
            "duration_sec": round(time.monotonic() - t0, 4),
            "stdout": cp.stdout,
            "stderr": cp.stderr,
        }
    except subprocess.TimeoutExpired as exc:
        res = {
            "cmd": cmd,
            "rc": -124,
            "timed_out": True,
            "duration_sec": round(time.monotonic() - t0, 4),
            "stdout": (exc.stdout or b"").decode("utf-8", errors="replace")
            if isinstance(exc.stdout, bytes)
            else (exc.stdout or ""),
            "stderr": (exc.stderr or b"").decode("utf-8", errors="replace")
            if isinstance(exc.stderr, bytes)
            else (exc.stderr or ""),
        }
    if check and res["rc"] != 0:
        raise RuntimeError(
            f"Command failed (rc={res['rc']}): {cmd}\nSTDOUT:\n{res['stdout']}\nSTDERR:\n{res['stderr']}"
        )
    return res


def decode_rc(rc: int) -> dict[str, object]:
    """Decode POSIX shell 128+sig or negative Python signal return codes."""
    sig_num: int | None = None
    if rc < 0 and rc != -124:
        sig_num = -rc
    elif 128 < rc <= 192:
        sig_num = rc - 128
    sig_name: str | None = None
    if sig_num is not None:
        try:
            sig_name = signal.Signals(sig_num).name
        except ValueError:
            sig_name = f"SIG{sig_num}"
    return {
        "rc": rc,
        "signal_num": sig_num,
        "signal_name": sig_name,
        "timed_out": rc == -124,
    }


def sha256_file(path: pathlib.Path) -> str:
    h = hashlib.sha256()
    with path.open("rb") as fh:
        for chunk in iter(lambda: fh.read(1024 * 1024), b""):
            h.update(chunk)
    return h.hexdigest()


def extract_zip_member(zip_path: pathlib.Path, member: str, dest: pathlib.Path, mode: int = 0o755) -> None:
    dest.parent.mkdir(parents=True, exist_ok=True)
    with zipfile.ZipFile(zip_path) as zf:
        with zf.open(member) as src, dest.open("wb") as dst:
            shutil.copyfileobj(src, dst)
    dest.chmod(mode)


def summarize_samples(values: list[float]) -> dict[str, float | int | None]:
    if not values:
        return {"count": 0, "min": None, "median": None, "p95": None, "max": None, "mean": None}
    s = sorted(values)
    p95_idx = min(len(s) - 1, max(0, int(math.ceil(0.95 * len(s))) - 1))
    return {
        "count": len(s),
        "min": round(s[0], 3),
        "median": round(statistics.median(s), 3),
        "p95": round(s[p95_idx], 3),
        "max": round(s[-1], 3),
        "mean": round(statistics.fmean(s), 3),
    }


def parse_last_json_line(text: str) -> dict[str, object] | None:
    for ln in reversed(text.splitlines()):
        ln = ln.strip()
        if ln.startswith("{") and ln.endswith("}"):
            try:
                val = json.loads(ln)
                if isinstance(val, dict):
                    return val
            except Exception:
                continue
    return None


def read_cpu_info() -> dict[str, object]:
    text = pathlib.Path("/proc/cpuinfo").read_text(encoding="utf-8", errors="replace")
    vendor = model = flags = ""
    cpu_family: int | None = None
    cpu_model: int | None = None
    stepping: int | None = None
    for line in text.splitlines():
        if ":" not in line:
            continue
        k, v = [p.strip() for p in line.split(":", 1)]
        if k == "vendor_id" and not vendor:
            vendor = v
        elif k == "model name" and not model:
            model = v
        elif k == "cpu family" and cpu_family is None:
            try:
                cpu_family = int(v)
            except ValueError:
                pass
        elif k == "model" and cpu_model is None:
            try:
                cpu_model = int(v)
            except ValueError:
                pass
        elif k == "stepping" and stepping is None:
            try:
                stepping = int(v)
            except ValueError:
                pass
        elif k == "flags" and not flags:
            flags = v
    flag_set = set(flags.split())
    mandatory_isa = {
        "ssse3": "ssse3" in flag_set,
        "sse4_1": "sse4_1" in flag_set,
        "sse4_2": "sse4_2" in flag_set,
        "popcnt": "popcnt" in flag_set,
        "movbe": "movbe" in flag_set,
    }
    optional_isa = {
        "avx": "avx" in flag_set,
        "avx2": "avx2" in flag_set,
        "fma": "fma" in flag_set,
        "f16c": "f16c" in flag_set,
        "bmi1": "bmi1" in flag_set,
        "bmi2": "bmi2" in flag_set,
        "aes": "aes" in flag_set,
        "pclmulqdq": "pclmulqdq" in flag_set,
        "sha_ni": "sha_ni" in flag_set,
        "abm": "abm" in flag_set,
        "lzcnt": ("lzcnt" in flag_set) or ("abm" in flag_set),
        "lzcnt_explicit_flag": "lzcnt" in flag_set,
    }
    return {
        "vendor_id": vendor,
        "model_name": model,
        "cpu_family": cpu_family,
        "model": cpu_model,
        "stepping": stepping,
        "hypervisor": "hypervisor" in flag_set,
        "kernel": os.uname().release,
        "mandatory_isa": mandatory_isa,
        "optional_isa": optional_isa,
        # Top-level mirrors for direct queries
        **mandatory_isa,
        **{k: v for k, v in optional_isa.items() if k != "lzcnt_explicit_flag"},
        "physical_intel_tested": False,
    }


def parse_prop_file(path: pathlib.Path) -> dict[str, str]:
    props: dict[str, str] = {}
    if not path.is_file():
        return props
    for line in path.read_text(encoding="utf-8", errors="replace").splitlines():
        line = line.strip()
        if not line or line.startswith("#") or "=" not in line:
            continue
        k, v = line.split("=", 1)
        props[k.strip()] = v.strip()
    return props


def mount_android_overlay(
    sys_ro: pathlib.Path,
    vnd_ro: pathlib.Path,
    waydroid_dir: pathlib.Path,
    merged: pathlib.Path,
    ovl_up: pathlib.Path,
    ovl_work: pathlib.Path,
    staged_root: pathlib.Path,
) -> None:
    """Mount real Android 13 system.img + mark-arm-bridge overlay + vendor.img + APEX dirs."""
    unmount_android_overlay(merged)
    shutil.rmtree(ovl_up, ignore_errors=True)
    shutil.rmtree(ovl_work, ignore_errors=True)
    ovl_up.mkdir(parents=True, exist_ok=True)
    ovl_work.mkdir(parents=True, exist_ok=True)
    merged.mkdir(parents=True, exist_ok=True)

    overlay_sys = waydroid_dir / "overlay"
    overlay_sys.mkdir(parents=True, exist_ok=True)

    run(
        [
            "mount",
            "-t",
            "overlay",
            "overlay",
            "-o",
            f"lowerdir={overlay_sys}:{sys_ro},upperdir={ovl_up},workdir={ovl_work}",
            str(merged),
        ],
        check=True,
    )
    run(["mount", "--bind", str(vnd_ro), str(merged / "vendor")], check=True)
    run(["mount", "--bind", str(ARCH_ROOT / "dev"), str(merged / "dev")], check=True)

    # Symlink all preinstalled Android 13 APEX directories into /apex/
    apex_src = merged / "system/apex"
    apex_dst = merged / "apex"
    apex_dst.mkdir(parents=True, exist_ok=True)
    for child in sorted(apex_src.iterdir()):
        if child.is_dir():
            target = apex_dst / child.name
            if target.is_symlink() or target.exists():
                if target.is_dir() and not target.is_symlink():
                    shutil.rmtree(target)
                else:
                    target.unlink()
            os.symlink(f"/system/apex/{child.name}", target)

    # Stage real test APK libraries, Bionic probes, cache dirs inside /data/local/tmp
    guest_tmp = merged / "data/local/tmp"
    guest_tmp.mkdir(parents=True, exist_ok=True)
    for d in ("st", "nb_cache", "nb_cache32"):
        (guest_tmp / d).mkdir(parents=True, exist_ok=True)
    (merged / "storage/self/primary").mkdir(parents=True, exist_ok=True)

    # Copy staged tree (probes + apks/*) into guest /data/local/tmp
    for src_item in staged_root.iterdir():
        dst_item = guest_tmp / src_item.name
        if src_item.is_dir():
            if dst_item.exists():
                shutil.rmtree(dst_item)
            shutil.copytree(src_item, dst_item)
        else:
            shutil.copy2(src_item, dst_item)
            dst_item.chmod(0o755)

    # Write corrupt ELF test artifact for negative NativeBridge control
    (guest_tmp / "corrupt_bridge.so").write_bytes(b"NOT_A_VALID_ELF_BRIDGE_BINARY_0000")

    # Write clean host /linkerconfig/ld.config.txt so host x86/x86_64 binaries find
    # APEX shared libraries WITHOUT polluting guest LD_LIBRARY_PATH
    (merged / "linkerconfig").mkdir(parents=True, exist_ok=True)
    (merged / "linkerconfig/ld.config.txt").write_text(
        "dir.system = /system\n"
        "dir.system = /vendor\n"
        "dir.system = /data\n\n"
        "[system]\n"
        "namespace.default.isolated = false\n"
        "namespace.default.visible = true\n"
        "namespace.default.search.paths = "
        "/system/${LIB}:/vendor/${LIB}:"
        "/apex/com.android.art/${LIB}:/apex/com.android.i18n/${LIB}:"
        "/apex/com.android.runtime/${LIB}/bionic:/apex/com.android.conscrypt/${LIB}:"
        "/apex/com.android.media/${LIB}:/apex/com.android.neuralnetworks/${LIB}:"
        "/apex/com.android.os.statsd/${LIB}:/apex/com.android.resolv/${LIB}:"
        "/apex/com.android.vndk.v33/${LIB}\n",
        encoding="utf-8",
    )


def unmount_android_overlay(merged: pathlib.Path) -> None:
    if not merged.exists():
        return
    for sub in (merged / "dev", merged / "proc", merged / "vendor", merged):
        if sub.exists():
            run(["umount", "-l", str(sub)], timeout=15.0)


def run_bridge(
    waydroid_dir: pathlib.Path,
    args: list[str],
    extra_env: dict[str, str] | None = None,
) -> dict[str, object]:
    env = dict(os.environ)
    env["PYTHONDONTWRITEBYTECODE"] = "1"
    if extra_env:
        env.update(extra_env)
    cmd = ["python3", "-B", str(MARK_ARM_BRIDGE), *args[:1], "--waydroid-dir", str(waydroid_dir), *args[1:]]
    res = run(cmd, timeout=120.0, env=env)
    try:
        res["parsed_json"] = json.loads(str(res["stdout"]))
    except Exception:
        pass
    return res


def build_bionic_probes(
    arch_root: pathlib.Path,
    sys_ro: pathlib.Path,
    staged_root: pathlib.Path,
) -> dict[str, object]:
    """Compile nb_exec_probe64 & nb_exec_probe32 against Android 13 Bionic libdl.so + libc.so."""
    src_path = staged_root.parent / "nb_exec_probe.c"
    src_path.write_text(NB_EXEC_PROBE_C, encoding="utf-8")

    bionic64 = staged_root.parent / "bionic-libs64"
    bionic32 = staged_root.parent / "bionic-libs32"
    bionic64.mkdir(parents=True, exist_ok=True)
    bionic32.mkdir(parents=True, exist_ok=True)

    shutil.copy2(sys_ro / "system/apex/com.android.runtime/lib64/bionic/libdl.so", bionic64 / "libdl.so")
    shutil.copy2(sys_ro / "system/apex/com.android.runtime/lib64/bionic/libc.so", bionic64 / "libc.so")
    shutil.copy2(sys_ro / "system/apex/com.android.runtime/lib/bionic/libdl.so", bionic32 / "libdl.so")
    shutil.copy2(sys_ro / "system/apex/com.android.runtime/lib/bionic/libc.so", bionic32 / "libc.so")

    dst64 = staged_root / "nb_exec_probe64"
    dst32 = staged_root / "nb_exec_probe32"
    gcc_bin = shutil.which("gcc") or "/usr/bin/gcc"

    res64 = run(
        [
            gcc_bin,
            "-std=gnu11",
            "-O2",
            "-Wall",
            "-nostdlib",
            "-fPIE",
            "-pie",
            "-Wl,--dynamic-linker=/system/bin/linker64",
            "-Wl,--allow-shlib-undefined",
            str(src_path),
            f"-L{bionic64}",
            "-ldl",
            "-lc",
            "-o",
            str(dst64),
        ],
        timeout=60.0,
    )
    if res64["rc"] == 0 and dst64.is_file():
        dst64.chmod(0o755)

    res32 = run(
        [
            gcc_bin,
            "-std=gnu11",
            "-m32",
            "-O2",
            "-Wall",
            "-nostdlib",
            "-fPIE",
            "-pie",
            "-Wl,--dynamic-linker=/system/bin/linker",
            "-Wl,--allow-shlib-undefined",
            str(src_path),
            f"-L{bionic32}",
            "-ldl",
            "-lc",
            "-o",
            str(dst32),
        ],
        timeout=60.0,
    )
    if res32["rc"] == 0 and dst32.is_file():
        dst32.chmod(0o755)

    return {
        "probe64": {"rc": res64["rc"], "ok": res64["rc"] == 0 and dst64.is_file(), "stderr": res64["stderr"]},
        "probe32": {"rc": res32["rc"], "ok": res32["rc"] == 0 and dst32.is_file(), "stderr": res32["stderr"]},
    }


def build_mini_strace(work_base: pathlib.Path) -> tuple[pathlib.Path | None, dict[str, object]]:
    """Compile lightweight host ptrace tracer for Go 1.27 crash forensics when strace is absent."""
    host_strace = shutil.which("strace")
    if host_strace:
        return pathlib.Path(host_strace), {"mode": "host_strace", "path": host_strace, "ok": True}
    src = work_base / "mini_strace.c"
    out = work_base / "mini_strace"
    src.write_text(MINI_STRACE_C, encoding="utf-8")
    res = run(["gcc", "-O2", "-Wall", str(src), "-o", str(out)], timeout=30.0)
    if res["rc"] == 0 and out.is_file():
        out.chmod(0o755)
        return out, {"mode": "embedded_mini_strace", "path": str(out), "ok": True}
    return None, {"mode": "unavailable", "ok": False, "stderr": res["stderr"]}


def run_chroot_cmd(
    merged: pathlib.Path,
    cmd: list[str],
    *,
    env_vars: dict[str, str] | None = None,
    timeout: float = 30.0,
    tracer: tuple[str, pathlib.Path] | None = None,
) -> dict[str, object]:
    """Execute a command inside the Android 13 chroot in an isolated PID+mount namespace.

    CRITICAL INVARIANT (PID >= 2):
      Outer ``bash -c`` mounts ``/proc`` and runs ``chroot`` WITHOUT tail-call optimization
      (because ``rc=$?; exit $rc`` follows), AND inside the chroot ``/system/bin/sh`` runs
      ``"$@"; rc=$?; exit $rc`` so the guest translator ALWAYS executes as PID >= 3 (never
      PID 1!). This prevents Linux PID-1 fatal signal suppression and false 20s timeouts.
    """
    inner_env = [
        "/system/bin/env",
        "-i",
        "PATH=/system/bin:/vendor/bin",
        "ANDROID_ROOT=/system",
        "ANDROID_DATA=/data",
        "HOME=/data/local/tmp/st",
        "TMPDIR=/data/local/tmp",
        "STHOMEDIR=/data/local/tmp/st",
        "STNODEFAULTFOLDER=1",
    ]
    if env_vars:
        for k, v in env_vars.items():
            inner_env.append(f"{k}={v}")
    inner_env.extend(cmd)

    if tracer is None:
        bash_script = (
            'mount -t proc proc "$1/proc" || exit 125; '
            'chroot "$1" /system/bin/sh -c \'"$@"; rc=$?; exit $rc\' _ "${@:2}"; '
            'rc=$?; exit $rc'
        )
        full_cmd = [
            "unshare",
            "--pid",
            "--fork",
            "--mount",
            "--",
            "bash",
            "-c",
            bash_script,
            "_",
            str(merged),
            *inner_env,
        ]
    else:
        tracer_mode, tracer_path = tracer
        if tracer_mode == "host_strace":
            bash_script = (
                'mount -t proc proc "$1/proc" || exit 125; '
                '"$2" -f -q -s 96 chroot "$1" /system/bin/sh -c \'"$@"; rc=$?; exit $rc\' _ "${@:3}"; '
                'rc=$?; exit $rc'
            )
        else:
            bash_script = (
                'mount -t proc proc "$1/proc" || exit 125; '
                '"$2" --timeout 15 -- chroot "$1" /system/bin/sh -c \'"$@"; rc=$?; exit $rc\' _ "${@:3}"; '
                'rc=$?; exit $rc'
            )
        full_cmd = [
            "unshare",
            "--pid",
            "--fork",
            "--mount",
            "--",
            "bash",
            "-c",
            bash_script,
            "_",
            str(merged),
            str(tracer_path),
            *inner_env,
        ]

    res = run(full_cmd, timeout=timeout)
    res["signal"] = decode_rc(int(res["rc"]))
    return res


def stage_apk_libraries(staged_root: pathlib.Path) -> dict[str, object]:
    """Extract all real FOSS APK shared libraries needed for NativeBridge & ELF testing."""
    apks_out = staged_root / "apks"
    manifest: list[tuple[str, str, str]] = [
        # VLC-Android 3.7.1 ARM64 (4 interconnected libs)
        ("VLC-Android-3.7.1-arm64-v8a.apk", "lib/arm64-v8a/libc++_shared.so", "vlc_arm64/libc++_shared.so"),
        ("VLC-Android-3.7.1-arm64-v8a.apk", "lib/arm64-v8a/libvlc.so", "vlc_arm64/libvlc.so"),
        ("VLC-Android-3.7.1-arm64-v8a.apk", "lib/arm64-v8a/libvlcjni.so", "vlc_arm64/libvlcjni.so"),
        ("VLC-Android-3.7.1-arm64-v8a.apk", "lib/arm64-v8a/libmla.so", "vlc_arm64/libmla.so"),
        # VLC-Android 3.7.1 ARM32 (4 interconnected libs)
        ("VLC-Android-3.7.1-armeabi-v7a.apk", "lib/armeabi-v7a/libc++_shared.so", "vlc_arm32/libc++_shared.so"),
        ("VLC-Android-3.7.1-armeabi-v7a.apk", "lib/armeabi-v7a/libvlc.so", "vlc_arm32/libvlc.so"),
        ("VLC-Android-3.7.1-armeabi-v7a.apk", "lib/armeabi-v7a/libvlcjni.so", "vlc_arm32/libvlcjni.so"),
        ("VLC-Android-3.7.1-armeabi-v7a.apk", "lib/armeabi-v7a/libmla.so", "vlc_arm32/libmla.so"),
        # VLC-Android 3.7.1 x86_64 native control (4 interconnected libs)
        ("VLC-Android-3.7.1-x86_64.apk", "lib/x86_64/libc++_shared.so", "vlc_x86_64/libc++_shared.so"),
        ("VLC-Android-3.7.1-x86_64.apk", "lib/x86_64/libvlc.so", "vlc_x86_64/libvlc.so"),
        ("VLC-Android-3.7.1-x86_64.apk", "lib/x86_64/libvlcjni.so", "vlc_x86_64/libvlcjni.so"),
        ("VLC-Android-3.7.1-x86_64.apk", "lib/x86_64/libmla.so", "vlc_x86_64/libmla.so"),
        # KeePassDX ARM64 & ARM32
        ("keepassdx.apk", "lib/arm64-v8a/libaes.so", "keepassdx_arm64/libaes.so"),
        ("keepassdx.apk", "lib/arm64-v8a/libargon2.so", "keepassdx_arm64/libargon2.so"),
        ("keepassdx.apk", "lib/armeabi-v7a/libaes.so", "keepassdx_arm32/libaes.so"),
        ("keepassdx.apk", "lib/armeabi-v7a/libargon2.so", "keepassdx_arm32/libargon2.so"),
        # NewPipe ARM64 & ARM32
        ("newpipe.apk", "lib/arm64-v8a/libsqliteJni.so", "newpipe_arm64/libsqliteJni.so"),
        ("newpipe.apk", "lib/armeabi-v7a/libsqliteJni.so", "newpipe_arm32/libsqliteJni.so"),
        # Termux ARM64 & ARM32
        ("termux-arm64.apk", "lib/arm64-v8a/libtermux.so", "termux_arm64/libtermux.so"),
        ("termux-arm32.apk", "lib/armeabi-v7a/libtermux.so", "termux_arm32/libtermux.so"),
        # Syncthing Go 1.27 ARM64 & ARM32
        ("syncthing-arm64.apk", "lib/arm64-v8a/libsyncthingnative.so", "syncthing/libsyncthingnative_arm64.so"),
        ("syncthing-arm32.apk", "lib/armeabi-v7a/libsyncthingnative.so", "syncthing/libsyncthingnative_arm32.so"),
    ]
    extracted: dict[str, int] = {}
    for apk_name, member, rel_dst in manifest:
        apk_path = APKS_DIR / apk_name
        dst = apks_out / rel_dst
        extract_zip_member(apk_path, member, dst, mode=0o755)
        extracted[rel_dst] = dst.stat().st_size
    return {"count": len(extracted), "files_bytes": extracted}


def run_nb_apk_suite(
    merged: pathlib.Path,
    *,
    probe_bin: str,
    bridge_so: str,
    isa: str,
    abi_tag: str,
    env_vars: dict[str, str] | None = None,
) -> dict[str, object]:
    """Run real NativeBridge initialize + isSupported + VLC/KeePassDX/NewPipe/Termux execution."""
    cache_dir = "/data/local/tmp/nb_cache" if isa == "arm64" else "/data/local/tmp/nb_cache32"
    vlc_dir = f"/data/local/tmp/apks/vlc_{abi_tag}"

    # 1. VLC-Android 3.7.1 multi-lib DT_NEEDED chain + REAL libvlc_get_version/compiler/changeset execution
    vlc_cmd = [
        probe_bin,
        "--bridge", bridge_so,
        "--isa", isa,
        "--cache-dir", cache_dir,
        "--lib-dir", vlc_dir,
        "--check-supported", "/data/local/tmp/apks/vlc_arm64/libvlc.so",
        "--check-supported", "/data/local/tmp/apks/vlc_arm32/libvlc.so",
        "--check-supported", "/data/local/tmp/apks/vlc_x86_64/libvlc.so",
        "--check-supported", f"/data/local/tmp/apks/termux_{abi_tag}/libtermux.so",
        "--load", f"{vlc_dir}/libc++_shared.so|||none",
        "--load", f"{vlc_dir}/libvlc.so|libvlc_get_version|L|str0",
        "--extra-sym", "libvlc_get_compiler|L|str0",
        "--extra-sym", "libvlc_get_changeset|L|str0",
        "--load", f"{vlc_dir}/libvlcjni.so|Java_org_videolan_libvlc_MediaPlayer_nativeStop|V|none",
        "--load", f"{vlc_dir}/libmla.so|JNI_OnLoad|NULL|none",
    ]
    vlc_res = run_chroot_cmd(merged, vlc_cmd, env_vars=env_vars, timeout=45.0)
    vlc_parsed = parse_last_json_line(str(vlc_res["stdout"]))

    # Extract version/compiler/changeset strings if returned
    vlc_version = vlc_compiler = vlc_changeset = None
    if vlc_parsed and isinstance(vlc_parsed.get("loads"), list):
        for item in vlc_parsed["loads"]:
            if not isinstance(item, dict):
                continue
            sym = item.get("symbol")
            if sym == "libvlc_get_version":
                vlc_version = item.get("return_str")
            elif sym == "libvlc_get_compiler":
                vlc_compiler = item.get("return_str")
            elif sym == "libvlc_get_changeset":
                vlc_changeset = item.get("return_str")

    # 2. KeePassDX (libaes.so + libargon2.so)
    kp_dir = f"/data/local/tmp/apks/keepassdx_{abi_tag}"
    kp_cmd = [
        probe_bin,
        "--bridge", bridge_so,
        "--isa", isa,
        "--cache-dir", cache_dir,
        "--lib-dir", kp_dir,
        "--load", f"{kp_dir}/libaes.so|JNI_OnLoad|NULL|none",
        "--extra-sym", "Java_com_kunzisoft_encrypt_aes_NativeAESCipherSpi_nInit|V|none",
        "--load", f"{kp_dir}/libargon2.so|JNI_OnLoad|NULL|none",
        "--extra-sym", "Java_com_kunzisoft_encrypt_argon2_NativeArgon2KeyTransformer_nTransformKey|L|none",
    ]
    kp_res = run_chroot_cmd(merged, kp_cmd, env_vars=env_vars, timeout=30.0)
    kp_parsed = parse_last_json_line(str(kp_res["stdout"]))

    # 3. NewPipe (libsqliteJni.so -> depends on libandroid.so)
    np_dir = f"/data/local/tmp/apks/newpipe_{abi_tag}"
    np_cmd = [
        probe_bin,
        "--bridge", bridge_so,
        "--isa", isa,
        "--cache-dir", cache_dir,
        "--lib-dir", np_dir,
        "--load", f"{np_dir}/libsqliteJni.so|JNI_OnLoad|NULL|none",
    ]
    np_res = run_chroot_cmd(merged, np_cmd, env_vars=env_vars, timeout=30.0)
    np_parsed = parse_last_json_line(str(np_res["stdout"]))

    # 4. Termux (libtermux.so)
    tx_dir = f"/data/local/tmp/apks/termux_{abi_tag}"
    tx_cmd = [
        probe_bin,
        "--bridge", bridge_so,
        "--isa", isa,
        "--cache-dir", cache_dir,
        "--lib-dir", tx_dir,
        "--load", f"{tx_dir}/libtermux.so|Java_com_termux_terminal_JNI_createSubprocess|I|none",
        "--extra-sym", "Java_com_termux_terminal_JNI_close|V|none",
    ]
    tx_res = run_chroot_cmd(merged, tx_cmd, env_vars=env_vars, timeout=30.0)
    tx_parsed = parse_last_json_line(str(tx_res["stdout"]))

    def _pack(res: dict[str, object], parsed: dict[str, object] | None) -> dict[str, object]:
        return {
            "rc": res["rc"],
            "signal": res["signal"],
            "duration_sec": res["duration_sec"],
            "ok": bool(res["rc"] == 0 and parsed and parsed.get("ok") is True),
            "parsed": parsed,
            "stderr_tail": str(res["stderr"]).strip()[-500:],
        }

    vlc_pack = _pack(vlc_res, vlc_parsed)
    vlc_pack["libvlc_get_version"] = vlc_version
    vlc_pack["libvlc_get_compiler"] = vlc_compiler
    vlc_pack["libvlc_get_changeset"] = vlc_changeset

    kp_pack = _pack(kp_res, kp_parsed)
    np_pack = _pack(np_res, np_parsed)
    tx_pack = _pack(tx_res, tx_parsed)

    return {
        "isa": isa,
        "bridge": bridge_so,
        "env_vars": env_vars or {},
        "vlc_multilib_exec": vlc_pack,
        "keepassdx": kp_pack,
        "newpipe": np_pack,
        "termux": tx_pack,
        "all_ok": bool(vlc_pack["ok"] and kp_pack["ok"] and np_pack["ok"] and tx_pack["ok"]),
    }


def run_native_x86_64_control(merged: pathlib.Path) -> dict[str, object]:
    """Run native x86_64 VLC-Android 3.7.1 control: baseline + post-missing-bridge + post-corrupt-bridge."""
    vlc_dir = "/data/local/tmp/apks/vlc_x86_64"

    def _run_one(fail_bridge: str | None) -> dict[str, object]:
        cmd = [
            "/data/local/tmp/nb_exec_probe64",
            "--native-dlopen",
            "--lib-dir", vlc_dir,
        ]
        if fail_bridge:
            cmd.extend(["--fail-bridge", fail_bridge])
        cmd.extend([
            "--load", f"{vlc_dir}/libc++_shared.so|||none",
            "--load", f"{vlc_dir}/libvlc.so|libvlc_get_version|L|str0",
            "--extra-sym", "libvlc_get_compiler|L|str0",
            "--extra-sym", "libvlc_get_changeset|L|str0",
            "--load", f"{vlc_dir}/libvlcjni.so|Java_org_videolan_libvlc_MediaPlayer_nativeStop|V|none",
            "--load", f"{vlc_dir}/libmla.so|JNI_OnLoad|NULL|none",
        ])
        res = run_chroot_cmd(merged, cmd, timeout=30.0)
        parsed = parse_last_json_line(str(res["stdout"]))
        ver = comp = chg = None
        if parsed and isinstance(parsed.get("loads"), list):
            for it in parsed["loads"]:
                if isinstance(it, dict):
                    if it.get("symbol") == "libvlc_get_version":
                        ver = it.get("return_str")
                    elif it.get("symbol") == "libvlc_get_compiler":
                        comp = it.get("return_str")
                    elif it.get("symbol") == "libvlc_get_changeset":
                        chg = it.get("return_str")
        return {
            "rc": res["rc"],
            "signal": res["signal"],
            "duration_sec": res["duration_sec"],
            "ok": bool(res["rc"] == 0 and parsed and parsed.get("ok") is True),
            "libvlc_get_version": ver,
            "libvlc_get_compiler": comp,
            "libvlc_get_changeset": chg,
            "parsed": parsed,
            "stderr_tail": str(res["stderr"]).strip()[-400:],
        }

    baseline = _run_one(None)
    after_missing = _run_one("/system/lib64/libnonexistent_bridge.so")
    after_corrupt = _run_one("/data/local/tmp/corrupt_bridge.so")
    return {
        "baseline": baseline,
        "after_missing_bridge_init": after_missing,
        "after_corrupt_bridge_init": after_corrupt,
        "all_ok": bool(
            baseline["ok"]
            and after_missing["ok"]
            and after_corrupt["ok"]
            and ((after_missing.get("parsed") or {}).get("fail_bridge_test") or {}).get("dlopen_failed_as_expected")
            and ((after_corrupt.get("parsed") or {}).get("fail_bridge_test") or {}).get("dlopen_failed_as_expected")
        ),
    }


def run_symmetric_elf_exec(
    merged: pathlib.Path,
    *,
    backend: str,
    abi: str,
    runner: str | None,
    env_vars: dict[str, str] | None = None,
) -> dict[str, object]:
    """Run symmetric ELF checks: linker --list, app_process, and syncthing --version (PID >= 2)."""
    if not runner:
        return {
            "supported": False,
            "abi": abi,
            "runner": None,
            "note": f"{backend} has no {abi} binfmt_misc runner by design",
            "guest_linker_present": (merged / ("system/bin/arm64/linker64" if abi == "arm64" else "system/bin/arm/linker")).is_file(),
            "guest_app_process_present": (merged / ("system/bin/arm64/app_process64" if abi == "arm64" else "system/bin/arm/app_process")).is_file(),
            "guest_ld_config_present": (merged / ("system/etc/ld.config.arm64.txt" if abi == "arm64" else "system/etc/ld.config.arm.txt")).is_file(),
        }

    is64 = abi == "arm64"
    linker_guest = "/system/bin/arm64/linker64" if is64 else "/system/bin/arm/linker"
    app_proc_guest = "/system/bin/arm64/app_process64" if is64 else "/system/bin/arm/app_process"
    syncthing_bin = f"/data/local/tmp/apks/syncthing/libsyncthingnative_{abi}.so"

    def _runner_argv(target: str, args: list[str]) -> list[str]:
        # libndk binfmt_misc runner expects argv[1]=path, argv[2]=argv0 (binfmt 'P' flag convention);
        # libhoudini expects argv[1]=path, argv[2..]=args directly.
        if backend == "libndk":
            return [runner, target, target, *args]
        return [runner, target, *args]

    result: dict[str, object] = {
        "supported": True,
        "abi": abi,
        "runner": runner,
        "env_vars": env_vars or {},
    }

    # 1. Guest linker --list
    if (merged / linker_guest.lstrip("/")).is_file():
        lres = run_chroot_cmd(merged, _runner_argv(linker_guest, ["--list", syncthing_bin]), env_vars=env_vars, timeout=25.0)
        expect_libc = "/system/lib64/arm64/libc.so" if is64 else "/system/lib/arm/libc.so"
        result["linker_list"] = {
            "present": True,
            "rc": lres["rc"],
            "signal": lres["signal"],
            "duration_sec": lres["duration_sec"],
            "ok": lres["rc"] == 0 and expect_libc in str(lres["stdout"]),
            "stdout": str(lres["stdout"]).strip()[:600],
            "stderr_tail": str(lres["stderr"]).strip()[-400:],
        }
    else:
        result["linker_list"] = {"present": False, "note": f"{linker_guest} not shipped in {backend} payload"}

    # 2. Guest app_process
    if (merged / app_proc_guest.lstrip("/")).is_file():
        apres = run_chroot_cmd(merged, _runner_argv(app_proc_guest, []), env_vars=env_vars, timeout=25.0)
        result["app_process"] = {
            "present": True,
            "rc": apres["rc"],
            "signal": apres["signal"],
            "duration_sec": apres["duration_sec"],
            "ok": apres["rc"] == 0,
            "stdout": str(apres["stdout"]).strip()[:300],
            "stderr_tail": str(apres["stderr"]).strip()[-400:],
        }
    else:
        result["app_process"] = {"present": False, "note": f"{app_proc_guest} not shipped in {backend} payload"}

    # 3. Go 1.27 libsyncthingnative.so --version
    sres = run_chroot_cmd(
        merged,
        _runner_argv(syncthing_bin, ["--home=/data/local/tmp/st", "--version"]),
        env_vars=env_vars,
        timeout=20.0,
    )
    combined = (str(sres["stdout"]) + "\n" + str(sres["stderr"])).strip()
    result["syncthing_version"] = {
        "rc": sres["rc"],
        "signal": sres["signal"],
        "duration_sec": sres["duration_sec"],
        "ok": sres["rc"] == 0 and "syncthing" in combined.lower(),
        "stdout": str(sres["stdout"]).strip()[:400],
        "stderr_tail": str(sres["stderr"]).strip()[-500:],
    }

    # Overall summary honesty: report both linker/app_process AND syncthing separately
    linker_ok = result["linker_list"].get("ok") if result["linker_list"].get("present") else None
    app_ok = result["app_process"].get("ok") if result["app_process"].get("present") else None
    sync_ok = bool(result["syncthing_version"]["ok"])
    result["ok_elf_runtime"] = bool(
        sync_ok or (linker_ok is True and (app_ok is True or app_ok is None))
    )
    result["ok_syncthing_go127"] = sync_ok
    return result


def run_libndk_go127_forensics(
    merged: pathlib.Path,
    tracer_info: tuple[str, pathlib.Path] | None,
) -> dict[str, object]:
    """Diagnose libndk Go 1.27 libsyncthingnative.so SIGSEGV (fault addr 0x2) on ARM64 + ARM32."""
    arm64_runner = "/system/bin/ndk_translation_program_runner_binfmt_misc_arm64"
    arm32_runner = "/system/bin/ndk_translation_program_runner_binfmt_misc"
    bin64 = "/data/local/tmp/apks/syncthing/libsyncthingnative_arm64.so"
    bin32 = "/data/local/tmp/apks/syncthing/libsyncthingnative_arm32.so"

    arm64_cases: list[tuple[str, dict[str, str]]] = [
        ("default", {}),
        ("interpret-only", {"NDK_TRANSLATION_MODE": "interpret-only"}),
        ("two-gear", {"NDK_TRANSLATION_MODE": "two-gear"}),
        ("light-translate-or-interpret", {"NDK_TRANSLATION_MODE": "light-translate-or-interpret"}),
        ("heavy-optimize", {"NDK_TRANSLATION_MODE": "heavy-optimize"}),
        (
            "interpret-only+accurate-sigsegv,top-byte-ignore",
            {
                "NDK_TRANSLATION_MODE": "interpret-only",
                "NDK_TRANSLATION_FLAGS": "accurate-sigsegv,top-byte-ignore",
            },
        ),
        (
            "interpret-only+disable-reg-map",
            {
                "NDK_TRANSLATION_MODE": "interpret-only",
                "NDK_TRANSLATION_FLAGS": "disable-reg-map",
            },
        ),
        (
            "default+accurate-sigsegv,top-byte-ignore",
            {"NDK_TRANSLATION_FLAGS": "accurate-sigsegv,top-byte-ignore"},
        ),
    ]

    arm32_cases: list[tuple[str, dict[str, str]]] = [
        ("default", {}),
        ("interpret-only", {"NDK_TRANSLATION_MODE": "interpret-only"}),
        ("translate-only", {"NDK_TRANSLATION_MODE": "translate-only"}),
        (
            "interpret-only+accurate-sigsegv",
            {
                "NDK_TRANSLATION_MODE": "interpret-only",
                "NDK_TRANSLATION_FLAGS": "accurate-sigsegv",
            },
        ),
        (
            "light-translate-or-interpret_expect_sigabrt",
            {"NDK_TRANSLATION_MODE": "light-translate-or-interpret"},
        ),
    ]

    def _run_matrix(runner: str, bin_path: str, cases: list[tuple[str, dict[str, str]]]) -> list[dict[str, object]]:
        rows: list[dict[str, object]] = []
        for label, env_vars in cases:
            res = run_chroot_cmd(
                merged,
                [runner, bin_path, bin_path, "--home=/data/local/tmp/st", "--version"],
                env_vars=env_vars,
                timeout=20.0,
            )
            combined = (str(res["stdout"]) + "\n" + str(res["stderr"])).strip()
            rows.append(
                {
                    "case": label,
                    "env": env_vars,
                    "rc": res["rc"],
                    "signal": res["signal"],
                    "duration_sec": res["duration_sec"],
                    "ok": res["rc"] == 0 and "syncthing" in combined.lower(),
                    "stdout": str(res["stdout"]).strip()[:300],
                    "stderr_tail": str(res["stderr"]).strip()[-500:],
                }
            )
        return rows

    arm64_results = _run_matrix(arm64_runner, bin64, arm64_cases)
    arm32_results = _run_matrix(arm32_runner, bin32, arm32_cases)

    # Capture ptrace / strace tail for crashing ARM64 & ARM32 runs
    syscall_traces: dict[str, object] = {}
    if tracer_info is not None:
        for abi, runner, bin_path in (
            ("arm64", arm64_runner, bin64),
            ("arm32", arm32_runner, bin32),
        ):
            tr = run_chroot_cmd(
                merged,
                [runner, bin_path, bin_path, "--home=/data/local/tmp/st", "--version"],
                env_vars={"NDK_TRANSLATION_MODE": "interpret-only"},
                timeout=25.0,
                tracer=tracer_info,
            )
            stderr_lines = [ln for ln in str(tr["stderr"]).splitlines() if ln.strip()]
            syscall_traces[abi] = {
                "tracer_mode": tracer_info[0],
                "rc": tr["rc"],
                "signal": tr["signal"],
                "duration_sec": tr["duration_sec"],
                "trace_tail": stderr_lines[-70:],
            }
    else:
        syscall_traces["note"] = "Neither host strace nor embedded mini_strace available"

    return {
        "arm64_matrix": arm64_results,
        "arm32_matrix": arm32_results,
        "syscall_traces": syscall_traces,
    }


def run_perf_and_stability_bench(
    merged: pathlib.Path,
    *,
    label: str,
    probe_bin: str,
    bridge_so: str | None,
    isa: str | None,
    abi_tag: str,
    env_vars: dict[str, str] | None = None,
    repeat_runs: int = 10,
    warm_iters: int = 10,
    stability_cycles: int = 20,
    stability_cmd: list[str] | None = None,
    stability_expect: str | None = None,
) -> dict[str, object]:
    """Measure cold load+invoke, 10x warm in-process calls, 10x runs (min/median/p95/max),
    CPU user+sys ms, Peak RSS VmHWM KiB, and 20-cycle startup/shutdown stability."""
    vlc_dir = f"/data/local/tmp/apks/vlc_{abi_tag}"
    if bridge_so is None:
        cmd = [
            probe_bin,
            "--native-dlopen",
            "--lib-dir", vlc_dir,
            "--bench-iters", str(warm_iters),
            "--load", f"{vlc_dir}/libc++_shared.so|||none",
            "--load", f"{vlc_dir}/libvlc.so|libvlc_get_version|L|str0",
        ]
    else:
        cache_dir = "/data/local/tmp/nb_cache" if isa == "arm64" else "/data/local/tmp/nb_cache32"
        cmd = [
            probe_bin,
            "--bridge", bridge_so,
            "--isa", isa or "arm64",
            "--cache-dir", cache_dir,
            "--lib-dir", vlc_dir,
            "--bench-iters", str(warm_iters),
            "--load", f"{vlc_dir}/libc++_shared.so|||none",
            "--load", f"{vlc_dir}/libvlc.so|libvlc_get_version|L|str0",
        ]

    wall_ms_list: list[float] = []
    cold_load_invoke_ms_list: list[float] = []
    cpu_user_ms_list: list[float] = []
    cpu_sys_ms_list: list[float] = []
    vm_hwm_kb_list: list[float] = []
    warm_iter_us_first: list[float] = []
    version_seen: str | None = None
    run_passes = 0

    for idx in range(repeat_runs):
        res = run_chroot_cmd(merged, cmd, env_vars=env_vars, timeout=45.0)
        parsed = parse_last_json_line(str(res["stdout"]))
        if res["rc"] == 0 and parsed and parsed.get("ok") is True:
            run_passes += 1
            tel = parsed.get("telemetry") or {}
            if isinstance(tel, dict):
                if isinstance(tel.get("wall_ms"), (int, float)):
                    wall_ms_list.append(float(tel["wall_ms"]))
                if isinstance(tel.get("cpu_user_ms"), (int, float)):
                    cpu_user_ms_list.append(float(tel["cpu_user_ms"]))
                if isinstance(tel.get("cpu_sys_ms"), (int, float)):
                    cpu_sys_ms_list.append(float(tel["cpu_sys_ms"]))
                if isinstance(tel.get("vm_hwm_kb"), (int, float)) and float(tel["vm_hwm_kb"]) > 0:
                    vm_hwm_kb_list.append(float(tel["vm_hwm_kb"]))
            loads = parsed.get("loads") or []
            if isinstance(loads, list):
                total_load_invoke = 0.0
                for item in loads:
                    if isinstance(item, dict):
                        total_load_invoke += float(item.get("load_ms") or 0.0)
                        total_load_invoke += float(item.get("trampoline_ms") or 0.0)
                        total_load_invoke += float(item.get("call_ms") or 0.0)
                        if item.get("symbol") == "libvlc_get_version" and item.get("return_str"):
                            version_seen = str(item["return_str"])
                cold_load_invoke_ms_list.append(total_load_invoke)
            if idx == 0:
                wb = parsed.get("warm_bench") or {}
                if isinstance(wb, dict) and isinstance(wb.get("iter_us"), list):
                    warm_iter_us_first = [float(x) for x in wb["iter_us"]]

    # 20-cycle startup/shutdown stability
    stab_cmd = stability_cmd or cmd
    stab_passes = 0
    stab_fails = 0
    stab_durations_ms: list[float] = []
    stab_rss_kb: list[float] = []
    for _ in range(stability_cycles):
        sres = run_chroot_cmd(merged, stab_cmd, env_vars=env_vars, timeout=30.0)
        ok = False
        if stability_cmd is None:
            sp = parse_last_json_line(str(sres["stdout"]))
            ok = bool(sres["rc"] == 0 and sp and sp.get("ok") is True)
            if sp and isinstance(sp.get("telemetry"), dict):
                hwm = sp["telemetry"].get("vm_hwm_kb")
                if isinstance(hwm, (int, float)) and hwm > 0:
                    stab_rss_kb.append(float(hwm))
        else:
            combined = (str(sres["stdout"]) + "\n" + str(sres["stderr"])).lower()
            ok = bool(sres["rc"] == 0 and (stability_expect is None or stability_expect.lower() in combined))
        if ok:
            stab_passes += 1
        else:
            stab_fails += 1
        stab_durations_ms.append(float(sres["duration_sec"]) * 1000.0)

    rss_delta_kb = None
    if len(stab_rss_kb) >= 2:
        rss_delta_kb = round(stab_rss_kb[-1] - stab_rss_kb[0], 1)

    return {
        "label": label,
        "abi": abi_tag,
        "bridge": bridge_so or "native_x86_64_bionic",
        "libvlc_get_version": version_seen,
        "repeat_runs": repeat_runs,
        "repeat_passes": run_passes,
        "cold_load_invoke_ms": summarize_samples(cold_load_invoke_ms_list),
        "process_wall_ms": summarize_samples(wall_ms_list),
        "warm_in_process_invoke_us": summarize_samples(warm_iter_us_first),
        "cpu_user_ms": summarize_samples(cpu_user_ms_list),
        "cpu_sys_ms": summarize_samples(cpu_sys_ms_list),
        "peak_rss_vm_hwm_kb": summarize_samples(vm_hwm_kb_list),
        "stability_cycles": {
            "mode": "external_elf" if stability_cmd else "nb_exec_probe",
            "total": stability_cycles,
            "passed": stab_passes,
            "failed": stab_fails,
            "duration_ms": summarize_samples(stab_durations_ms),
            "peak_rss_vm_hwm_kb": summarize_samples(stab_rss_kb),
            "first_to_last_rss_delta_kb": rss_delta_kb,
        },
    }


def main() -> int:
    for req in (ARCH_ENV, MARK_ARM_BRIDGE, SYSTEM_IMG, VENDOR_IMG):
        if not req.is_file():
            print(f"ERROR: Missing required file: {req}", file=sys.stderr)
            return 2

    # All 5 payloads are strictly pinned in mark-arm-bridge PINNED_ARCHIVES
    payloads: list[dict[str, object]] = [
        {
            "id": "libndk_a13_68734c52",
            "variant": "libndk-13",
            "description": "Google libndk_translation 0.2.3 prebuilt for Android 13 (ARM32 + ARM64)",
            "backend": "libndk",
            "zip": DOWNLOADS_DIR / "libndk-android13-68734c52.zip",
            "expected_sha256": "a142d1586c9eafb5edf62277110f2128bc03066179a6783bcaa33ee322e1cbd0",
            "safe_mode": True,
            "arm32_runner": "/system/bin/ndk_translation_program_runner_binfmt_misc",
            "arm64_runner": "/system/bin/ndk_translation_program_runner_binfmt_misc_arm64",
            "bridge_so64": "/system/lib64/libndk_translation.so",
            "bridge_so32": "/system/lib/libndk_translation.so",
            "nb_env64": {"NDK_TRANSLATION_MODE": "interpret-only"},
            "nb_env32": {"NDK_TRANSLATION_MODE": "interpret-only"},
            "benchmark": True,
        },
        {
            "id": "libhoudini_hpe_2f8f0886",
            "variant": "houdini-hpe14",
            "description": "Intel libhoudini HPE-14 Google Play Games on PC UKW1.260829.001 (ARM32 + ARM64)",
            "backend": "libhoudini",
            "zip": DOWNLOADS_DIR / "libhoudini-android13-2f8f0886.zip",
            "expected_sha256": "2e82cdc88ddc4d418f7fb861aeebb7c49c83a91b97f57da10510b5e1146a4ed5",
            "safe_mode": False,
            "arm32_runner": "/system/bin/houdini",
            "arm64_runner": "/system/bin/houdini64",
            "bridge_so64": "/system/lib64/libhoudini.so",
            "bridge_so32": "/system/lib/libhoudini.so",
            "nb_env64": {},
            "nb_env32": {},
            "benchmark": True,
        },
        {
            "id": "libhoudini_r130_740353bf",
            "variant": "houdini-chromeos-r130",
            "description": "Intel libhoudini ChromeOS R130 volteer/octopus 13.0.1 (ARM32 + ARM64)",
            "backend": "libhoudini",
            "zip": DOWNLOADS_DIR / "libhoudini-android13-r130-740353bf.zip",
            "expected_sha256": "a1503c46f4836ebaa7ae9b24752fcd0820d2d395ea181b14f75c9919cbae1413",
            "safe_mode": False,
            "arm32_runner": "/system/bin/houdini",
            "arm64_runner": "/system/bin/houdini64",
            "bridge_so64": "/system/lib64/libhoudini.so",
            "bridge_so32": "/system/lib/libhoudini.so",
            "nb_env64": {},
            "nb_env32": {},
            "benchmark": False,
        },
        {
            "id": "libhoudini_hpe_ukw1_7e21ea3f",
            "variant": "houdini-hpe-ukw1-250103",
            "description": "Intel libhoudini HPE Android 14 kiwi_x86_64 UKW1.250103.001 (NOT WSA 13; ARM32 + ARM64)",
            "backend": "libhoudini",
            "zip": DOWNLOADS_DIR / "libhoudini-wsa13-7e21ea3f.zip",
            "expected_sha256": "2459a1d39ffde2d19ce3d45196f2d92c222f7ba09db2048f26449eb310c3bd84",
            "safe_mode": False,
            "arm32_runner": "/system/bin/houdini",
            "arm64_runner": "/system/bin/houdini64",
            "bridge_so64": "/system/lib64/libhoudini.so",
            "bridge_so32": "/system/lib/libhoudini.so",
            "nb_env64": {},
            "nb_env32": {},
            "benchmark": False,
        },
        {
            "id": "teto_a13_v1_0_0",
            "variant": "teto-a13-v1.0.0",
            "description": "Berberis/Teto 16.0.0 adapted for Android 13 via nbpoke shim (Apache-2.0, ARM64-only)",
            "backend": "teto",
            "zip": DOWNLOADS_DIR / "teto-a13-files-v1.0.0.zip",
            "expected_sha256": "8a70cd0129ab9a6fedc3c53088ae031e9e3db0797df41e99990463080b085030",
            "safe_mode": False,
            "arm32_runner": None,
            "arm64_runner": None,
            "bridge_so64": "/system/lib64/libberberis_arm64.so",
            "bridge_so32": None,
            "nb_env64": {"BERBERIS_FLAGS": "android-mmap-noreserve"},
            "nb_env32": {},
            "benchmark": True,
        },
    ]

    report: dict[str, object] = {
        "schema_version": 2,
        "harness": "scripts/testing/test_arm_translation_native.py",
        "execution_mode": "native_x86_64_real_cpu_android13_overlayfs_chroot_pid_ge_2",
        "started_utc": time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime()),
        "host_cpu": read_cpu_info(),
        "android_images": {
            "system_img": str(SYSTEM_IMG.relative_to(ROOT)),
            "vendor_img": str(VENDOR_IMG.relative_to(ROOT)),
        },
        "native_x86_64_control": {},
        "backends": {},
        "go127_crash_forensics": {},
        "benchmarks": {},
        "lifecycle": {},
        "scope_note": (
            "Executed natively on the real host x86_64 CPU (AMD Ryzen 5 5600X; physical_intel_tested=false) "
            "against the real Android 13 system.img/vendor.img overlayfs and real Bionic dynamic linker "
            "with guaranteed PID >= 2 execution. Full Waydroid Android Framework / BinderFS / SurfaceFlinger "
            "GUI and physical Intel host validation require bare-metal execution via "
            "scripts/testing/run_waydroid_arm_apk_matrix.sh."
        ),
    }

    work_base = ARCH_ROOT / "var/tmp/mai-arm-native"
    sys_ro = work_base / "sys_ro"
    vnd_ro = work_base / "vnd_ro"
    waydroid_dir = work_base / "waydroid"
    backup_dir = work_base / "backups"
    staging_dir = work_base / "staging"
    ovl_up = work_base / "ovl_up"
    ovl_work = work_base / "ovl_work"
    merged = work_base / "merged"
    staged_root = work_base / "staged_guest"

    t_all = time.monotonic()
    try:
        print("[1/8] Mounting Arch ext4 workspace and real Android 13 system.img + vendor.img ...")
        run(["bash", str(ARCH_ENV), "mount"], check=True)
        # Ensure clean slate even if a prior run was interrupted
        unmount_android_overlay(merged)
        for mp in (vnd_ro, sys_ro):
            if mp.exists():
                run(["umount", "-l", str(mp)], timeout=15.0)
        shutil.rmtree(work_base, ignore_errors=True)
        for d in (sys_ro, vnd_ro, waydroid_dir, backup_dir, staging_dir, staged_root):
            d.mkdir(parents=True, exist_ok=True)

        run(["mount", "-t", "ext4", "-o", "loop,ro", str(SYSTEM_IMG), str(sys_ro)], check=True)
        run(["mount", "-t", "ext4", "-o", "loop,ro", str(VENDOR_IMG), str(vnd_ro)], check=True)

        sys_props = parse_prop_file(sys_ro / "system/build.prop")
        vnd_props = parse_prop_file(vnd_ro / "build.prop")
        rel = sys_props.get("ro.build.version.release", "13")
        sdk = sys_props.get("ro.build.version.sdk", "33")
        vfp = vnd_props.get(
            "ro.vendor.build.fingerprint",
            "waydroid/lineage_waydroid_x86_64/waydroid_x86_64:13/TQ3A.230901.001/userdebug/test-keys",
        )
        report["android_images"]["ro.build.version.release"] = rel
        report["android_images"]["ro.build.version.sdk"] = sdk
        report["android_images"]["ro.vendor.build.fingerprint"] = vfp

        (waydroid_dir / "waydroid.cfg").write_text(
            "[waydroid]\n"
            "arch = x86_64\n"
            "mount_overlays = True\n"
            "images_path = /var/lib/waydroid/images\n"
            "\n"
            "[properties]\n",
            encoding="utf-8",
        )
        (waydroid_dir / "waydroid_base.prop").write_text(
            f"ro.build.version.release={rel}\n"
            f"ro.build.version.sdk={sdk}\n"
            f"ro.vendor.build.fingerprint={vfp}\n"
            "ro.product.cpu.abilist=x86_64,x86\n"
            "ro.product.cpu.abilist32=x86\n"
            "ro.product.cpu.abilist64=x86_64\n"
            "ro.dalvik.vm.native.bridge=0\n",
            encoding="utf-8",
        )

        print("[2/8] Extracting real FOSS APK libraries (VLC 3.7.1, KeePassDX, NewPipe, Termux, Syncthing) and compiling 64/32-bit Bionic probes ...")
        report["staged_apk_libraries"] = stage_apk_libraries(staged_root)
        probe_builds = build_bionic_probes(ARCH_ROOT, sys_ro, staged_root)
        report["bionic_probe_build"] = probe_builds
        tracer_path, tracer_meta = build_mini_strace(work_base)
        report["syscall_tracer"] = tracer_meta
        tracer_tuple = (str(tracer_meta["mode"]), tracer_path) if tracer_path else None
        probe32_ok = bool((probe_builds["probe32"] or {}).get("ok"))
        print(
            f"       nb_exec_probe64_ok={probe_builds['probe64']['ok']} "
            f"nb_exec_probe32_ok={probe32_ok} tracer={tracer_meta['mode']}"
        )
        if not probe_builds["probe64"]["ok"]:
            raise RuntimeError(f"nb_exec_probe64 compilation failed: {probe_builds['probe64']['stderr']}")

        print("[3/8] Running stock detect + native x86_64 VLC-Android 3.7.1 control (baseline & post-bridge-failure) ...")
        stock_detect = run_bridge(waydroid_dir, ["detect", "--android-version", "13", "--json"])
        report["stock_detect"] = {
            "rc": stock_detect["rc"],
            "parsed": stock_detect.get("parsed_json"),
        }

        mount_android_overlay(sys_ro, vnd_ro, waydroid_dir, merged, ovl_up, ovl_work, staged_root)
        try:
            native_ctrl = run_native_x86_64_control(merged)
            report["native_x86_64_control"] = native_ctrl
            print(
                f"       x86_64 control all_ok={native_ctrl['all_ok']} "
                f"libvlc_get_version={native_ctrl['baseline'].get('libvlc_get_version')!r}"
            )
            # Native x86_64 baseline performance benchmark
            report["benchmarks"]["x86_64_native_control"] = run_perf_and_stability_bench(
                merged,
                label="x86_64_native_control",
                probe_bin="/data/local/tmp/nb_exec_probe64",
                bridge_so=None,
                isa=None,
                abi_tag="x86_64",
                repeat_runs=10,
                warm_iters=10,
                stability_cycles=20,
            )
        finally:
            unmount_android_overlay(merged)

        # Exercise all 5 payloads sequentially with strict pinned SHA-256 (NO --allow-custom-hash!)
        for idx, p in enumerate(payloads):
            pid = str(p["id"])
            backend = str(p["backend"])
            zip_path = pathlib.Path(str(p["zip"]))
            exp_sha = str(p["expected_sha256"])
            print(f"[4/8] ({idx + 1}/{len(payloads)}) Testing {pid} ({backend}, variant={p['variant']}) ...")

            entry: dict[str, object] = {
                "variant": p["variant"],
                "description": p["description"],
                "backend": backend,
                "zip": str(zip_path.relative_to(ROOT)),
                "zip_sha256": sha256_file(zip_path),
                "expected_sha256": exp_sha,
                "zip_size_bytes": zip_path.stat().st_size,
            }

            subcmd = "install" if idx == 0 else "switch-backend"
            cli_args = [
                subcmd,
                "--backend", backend,
                "--android-version", "13",
                "--zip", str(zip_path),
                "--expected-sha256", exp_sha,
                "--backup-dir", str(backup_dir),
                "--staging-dir", str(staging_dir),
                "--no-upgrade",
                "--yes",
            ]
            if p["safe_mode"]:
                cli_args.append("--safe-translator-mode")

            inst_res = run_bridge(waydroid_dir, cli_args)
            entry["install_cmd"] = subcmd
            entry["install_rc"] = inst_res["rc"]
            entry["install_parsed"] = inst_res.get("parsed_json")
            entry["install_stderr_tail"] = str(inst_res["stderr"])[-600:]

            ver_res = run_bridge(waydroid_dir, ["verify", "--android-version", "13", "--json"])
            entry["verify_rc"] = ver_res["rc"]
            entry["verify"] = ver_res.get("parsed_json")

            ovl_root = waydroid_dir / "overlay/system"
            entry["leftover_check"] = {
                "libndk_present": (ovl_root / "lib64/libndk_translation.so").exists()
                or (ovl_root / "lib/libndk_translation.so").exists(),
                "libhoudini_present": (ovl_root / "lib64/libhoudini.so").exists()
                or (ovl_root / "lib/libhoudini.so").exists(),
                "teto_present": (ovl_root / "lib64/libberberis_arm64.so").exists(),
            }

            mount_android_overlay(sys_ro, vnd_ro, waydroid_dir, merged, ovl_up, ovl_work, staged_root)
            try:
                # A. Real Android 13 NativeBridge 64-bit execution suite (VLC, KeePassDX, NewPipe, Termux)
                nb64 = run_nb_apk_suite(
                    merged,
                    probe_bin="/data/local/tmp/nb_exec_probe64",
                    bridge_so=str(p["bridge_so64"]),
                    isa="arm64",
                    abi_tag="arm64",
                    env_vars=dict(p["nb_env64"]),  # type: ignore[arg-type]
                )
                entry["native_bridge_exec_arm64"] = nb64

                # B. Real Android 13 NativeBridge 32-bit execution suite (when backend supports ARM32)
                if p["bridge_so32"] and probe32_ok:
                    nb32 = run_nb_apk_suite(
                        merged,
                        probe_bin="/data/local/tmp/nb_exec_probe32",
                        bridge_so=str(p["bridge_so32"]),
                        isa="arm",
                        abi_tag="arm32",
                        env_vars=dict(p["nb_env32"]),  # type: ignore[arg-type]
                    )
                    entry["native_bridge_exec_arm32"] = nb32
                else:
                    entry["native_bridge_exec_arm32"] = {
                        "supported": False,
                        "note": f"{backend} is ARM64-only (no 32-bit bridge)" if not p["bridge_so32"] else "nb_exec_probe32 build failed",
                    }

                # C. Symmetric direct ELF execution (linker --list, app_process, syncthing --version) at PID >= 2
                entry["arm64_elf_exec"] = run_symmetric_elf_exec(
                    merged,
                    backend=backend,
                    abi="arm64",
                    runner=p["arm64_runner"],  # type: ignore[arg-type]
                    env_vars=dict(p["nb_env64"]),  # type: ignore[arg-type]
                )
                entry["arm32_elf_exec"] = run_symmetric_elf_exec(
                    merged,
                    backend=backend,
                    abi="arm32",
                    runner=p["arm32_runner"],  # type: ignore[arg-type]
                    env_vars=dict(p["nb_env32"]),  # type: ignore[arg-type]
                )

                # D. Go 1.27 libsyncthingnative.so crash forensics on libndk
                if pid == "libndk_a13_68734c52":
                    print("       Running Go 1.27 libsyncthingnative.so crash forensics (ARM64 + ARM32 + syscall trace) ...")
                    report["go127_crash_forensics"] = run_libndk_go127_forensics(merged, tracer_tuple)

                # E. Real performance & 20-cycle stability benchmarks for working production backends
                if p["benchmark"]:
                    print(f"       Running perf & 20-cycle stability benchmarks for {pid} ...")
                    if nb64["vlc_multilib_exec"]["ok"]:
                        report["benchmarks"][f"{pid}_arm64"] = run_perf_and_stability_bench(
                            merged,
                            label=f"{pid}_arm64",
                            probe_bin="/data/local/tmp/nb_exec_probe64",
                            bridge_so=str(p["bridge_so64"]),
                            isa="arm64",
                            abi_tag="arm64",
                            env_vars=dict(p["nb_env64"]),  # type: ignore[arg-type]
                            repeat_runs=10,
                            warm_iters=10,
                            stability_cycles=20,
                        )
                        if backend == "libhoudini" and entry["arm64_elf_exec"].get("ok_syncthing_go127"):
                            # Also record 20-cycle syncthing ELF stability for libhoudini HPE-14
                            report["benchmarks"][f"{pid}_arm64_syncthing_elf"] = run_perf_and_stability_bench(
                                merged,
                                label=f"{pid}_arm64_syncthing_elf",
                                probe_bin="/data/local/tmp/nb_exec_probe64",
                                bridge_so=str(p["bridge_so64"]),
                                isa="arm64",
                                abi_tag="arm64",
                                env_vars={},
                                repeat_runs=1,
                                warm_iters=1,
                                stability_cycles=20,
                                stability_cmd=[
                                    str(p["arm64_runner"]),
                                    "/data/local/tmp/apks/syncthing/libsyncthingnative_arm64.so",
                                    "--home=/data/local/tmp/st",
                                    "--version",
                                ],
                                stability_expect="syncthing",
                            )
                    if isinstance(entry["native_bridge_exec_arm32"], dict) and (
                        entry["native_bridge_exec_arm32"].get("vlc_multilib_exec") or {}
                    ).get("ok"):
                        report["benchmarks"][f"{pid}_arm32"] = run_perf_and_stability_bench(
                            merged,
                            label=f"{pid}_arm32",
                            probe_bin="/data/local/tmp/nb_exec_probe32",
                            bridge_so=str(p["bridge_so32"]),
                            isa="arm",
                            abi_tag="arm32",
                            env_vars=dict(p["nb_env32"]),  # type: ignore[arg-type]
                            repeat_runs=10,
                            warm_iters=10,
                            stability_cycles=20,
                        )
            finally:
                unmount_android_overlay(merged)

            report["backends"][pid] = entry
            v64 = nb64["vlc_multilib_exec"].get("libvlc_get_version")
            v32 = (
                (entry["native_bridge_exec_arm32"].get("vlc_multilib_exec") or {}).get("libvlc_get_version")
                if isinstance(entry["native_bridge_exec_arm32"], dict)
                else None
            )
            print(
                f"       -> install_rc={entry['install_rc']} verify_rc={entry['verify_rc']} "
                f"nb64_all_ok={nb64['all_ok']} vlc64={v64!r} "
                f"nb32_all_ok={entry['native_bridge_exec_arm32'].get('all_ok')} vlc32={v32!r} "
                f"elf64_sync={entry['arm64_elf_exec'].get('ok_syncthing_go127')} "
                f"elf32_sync={entry['arm32_elf_exec'].get('ok_syncthing_go127')}"
            )

        # Lifecycle & hardening enforcement checks
        print("[5/8] Running --replace enforcement, repair, rollback, and uninstall lifecycle checks ...")
        # Active backend is currently teto; verify `install --backend libndk` WITHOUT --replace is rejected!
        no_rep = run_bridge(
            waydroid_dir,
            [
                "install",
                "--backend", "libndk",
                "--android-version", "13",
                "--zip", str(DOWNLOADS_DIR / "libndk-android13-68734c52.zip"),
                "--expected-sha256", "a142d1586c9eafb5edf62277110f2128bc03066179a6783bcaa33ee322e1cbd0",
                "--backup-dir", str(backup_dir),
                "--staging-dir", str(staging_dir),
                "--no-upgrade",
                "--yes",
            ],
        )
        # Verify `install --backend libndk --replace` succeeds cleanly!
        with_rep = run_bridge(
            waydroid_dir,
            [
                "install",
                "--backend", "libndk",
                "--android-version", "13",
                "--zip", str(DOWNLOADS_DIR / "libndk-android13-68734c52.zip"),
                "--expected-sha256", "a142d1586c9eafb5edf62277110f2128bc03066179a6783bcaa33ee322e1cbd0",
                "--backup-dir", str(backup_dir),
                "--staging-dir", str(staging_dir),
                "--safe-translator-mode",
                "--replace",
                "--no-upgrade",
                "--yes",
            ],
        )
        rep = run_bridge(waydroid_dir, ["repair", "--android-version", "13", "--no-upgrade", "--yes"])
        rep_ver = run_bridge(waydroid_dir, ["verify", "--android-version", "13", "--json"])
        rb = run_bridge(waydroid_dir, ["rollback", "--backup-dir", str(backup_dir), "--no-upgrade", "--yes"])
        rb_det = run_bridge(waydroid_dir, ["detect", "--android-version", "13", "--json"])
        un = run_bridge(waydroid_dir, ["uninstall", "--backup-dir", str(backup_dir), "--no-upgrade", "--yes"])
        un_det = run_bridge(waydroid_dir, ["detect", "--android-version", "13", "--json"])

        report["lifecycle"] = {
            "install_without_replace_refused": no_rep["rc"] != 0,
            "install_without_replace_rc": no_rep["rc"],
            "install_with_replace_rc": with_rep["rc"],
            "repair_rc": rep["rc"],
            "repair_verify_rc": rep_ver["rc"],
            "rollback_rc": rb["rc"],
            "rollback_backend": (rb_det.get("parsed_json") or {}).get("backend"),
            "uninstall_rc": un["rc"],
            "uninstall_backend": (un_det.get("parsed_json") or {}).get("backend"),
            "uninstall_active_backends": (un_det.get("parsed_json") or {}).get("active_backends"),
        }
        print(
            f"       -> no_replace_refused={report['lifecycle']['install_without_replace_refused']} "
            f"with_replace_rc={with_rep['rc']} repair_rc={rep['rc']} "
            f"rollback_rc={rb['rc']} (backend={report['lifecycle']['rollback_backend']}) "
            f"uninstall_rc={un['rc']} (backend={report['lifecycle']['uninstall_backend']})"
        )

    finally:
        print("[6/8] Unmounting overlayfs, Android loop images, and Arch ext4 environment ...")
        unmount_android_overlay(merged)
        for mp in (vnd_ro, sys_ro):
            if mp.exists():
                run(["umount", str(mp)], timeout=30.0)
        shutil.rmtree(work_base, ignore_errors=True)
        shutil.rmtree(ARCH_ROOT / "var/tmp/bionic-libs64", ignore_errors=True)
        shutil.rmtree(ARCH_ROOT / "var/tmp/bionic-libs32", ignore_errors=True)
        for p_clean in (
            ARCH_ROOT / "var/tmp/nb_exec_probe.c",
            ARCH_ROOT / "var/tmp/nb_exec_probe64",
            ARCH_ROOT / "var/tmp/nb_exec_probe32",
        ):
            p_clean.unlink(missing_ok=True)
        run(["bash", str(ARCH_ENV), "umount"], timeout=30.0)
        still_mounted = run(["mountpoint", "-q", str(ARCH_ROOT)])["rc"] == 0
        leftover_mounts = [
            ln for ln in run(["mount"])["stdout"].splitlines() if "arm-native" in ln  # type: ignore[union-attr]
        ]
        report["cleanup"] = {
            "arch_env_unmounted_cleanly": not still_mounted,
            "leftover_arm_native_mounts": leftover_mounts,
        }
        print(
            f"       ARCH_ENV_MOUNTED={'YES' if still_mounted else 'NO'} "
            f"LEFTOVER_ARM_NATIVE_MOUNTS={len(leftover_mounts)}"
        )

    report["finished_utc"] = time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime())
    report["total_duration_sec"] = round(time.monotonic() - t_all, 2)
    OUT_JSON.parent.mkdir(parents=True, exist_ok=True)
    OUT_JSON.write_text(json.dumps(report, indent=2) + "\n", encoding="utf-8")
    print(f"[7/8] Saved validation evidence -> {OUT_JSON}")
    print(f"[8/8] Completed in {report['total_duration_sec']}s")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
