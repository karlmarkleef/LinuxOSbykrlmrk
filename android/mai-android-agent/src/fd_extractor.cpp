// Android Buffer Acquisition Agent - FD extractor implementation

#include "fd_extractor.h"

#include <android/hardware_buffer.h>
#include <cstring>
#include <iostream>
#include <unistd.h>

static uint32_t hardware_buffer_format_to_fourcc(int32_t format) {
    switch (format) {
        case AHARDWAREBUFFER_FORMAT_R8G8B8A8_UNORM:  return 0x41425241;
        case AHARDWAREBUFFER_FORMAT_R8G8B8X8_UNORM:  return 0x58524241;
        case AHARDWAREBUFFER_FORMAT_R5G6B5_UNORM:    return 0x36314252;
        case AHARDWAREBUFFER_FORMAT_R8G8B8_UNORM:    return 0x20424752;
        default:                                     return 0;
    }
}

bool extract_dma_buf_fd(AHardwareBuffer* buffer, FdExtractionResult& result) {
    result = FdExtractionResult{};  // reset

    if (!buffer) {
        result.error = "buffer is NULL";
        return false;
    }

    AHardwareBuffer_Desc desc{};
    AHardwareBuffer_describe(buffer, &desc);
    result.width = desc.width;
    result.height = desc.height;
    result.stride = desc.stride;
    result.fourcc = hardware_buffer_format_to_fourcc(desc.format);
    result.modifier = 0;  // linear; modifier-aware allocation not exposed via NDK

    const native_handle_t* handle = AHardwareBuffer_getNativeHandle(buffer);
    if (!handle) {
        result.error = "AHardwareBuffer_getNativeHandle returned NULL";
        return false;
    }

    result.num_fds = handle->numFds;

    if (handle->numFds < 1) {
        result.error = "native_handle has no DMA-BUF fd (numFds=" +
                       std::to_string(handle->numFds) + ")";
        return false;
    }

    if (handle->numFds > 1) {
        // Multi-planar: MAI protocol v1 carries exactly one fd. We dup the
        // primary plane fd but report the limitation so the host can decide.
        std::cerr << "[agent] WARNING: multi-planar buffer with "
                  << handle->numFds << " fds; sending primary plane only" << std::endl;
    }

    int dma_buf_fd = static_cast<int>(handle->data[0]);
    int dup_fd = dup(dma_buf_fd);
    if (dup_fd < 0) {
        result.error = "failed to dup DMA-BUF fd: " + std::to_string(errno);
        return false;
    }

    result.dma_buf_fd = dup_fd;
    result.exportable = true;
    return true;
}
