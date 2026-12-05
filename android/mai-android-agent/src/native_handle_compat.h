// Android Buffer Acquisition Agent - native_handle compatibility
//
// AHardwareBuffer_getNativeHandle() and native_handle_t are NOT part of the
// public NDK header (android/hardware_buffer.h). They are LLNDK system API
// symbols exported by libnativewindow.so on the device. We forward-declare
// them here so the agent cross-compiles against NDK r27c headers and links
// against libnativewindow.so at runtime on a real Android device.
//
// On a real Android device with full AOSP headers, these declarations match
// the system definitions; on NDK-only builds they provide the missing types.

#pragma once

#include <cstdint>

#ifdef __cplusplus
extern "C" {
#endif

struct native_handle {
    int version;     /* sizeof(native_handle_t) */
    int numFds;      /* number of file descriptors at &data[0] */
    int numInts;     /* number of ints at &data[numFds] */
    int data[0];     /* numFds + numInts integers */
};
typedef struct native_handle native_handle_t;

// AHardwareBuffer_getNativeHandle is an LLNDK system API (API 26+), exported
// by libnativewindow.so. Not declared in the public NDK header.
const native_handle_t* AHardwareBuffer_getNativeHandle(const void* buffer);

#ifdef __cplusplus
}  // extern "C"
#endif
