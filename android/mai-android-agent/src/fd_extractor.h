// Android Buffer Acquisition Agent - FD extractor
// Extracts exactly one DMA-BUF fd from an AHardwareBuffer's native_handle.

#pragma once

#include <android/hardware_buffer.h>
#include "native_handle_compat.h"
#include <cstdint>
#include <string>

// Result of attempting to extract a DMA-BUF fd from an AHardwareBuffer.
struct FdExtractionResult {
    int dma_buf_fd = -1;          // dup'd DMA-BUF fd (caller closes), -1 on failure
    uint32_t fourcc = 0;
    uint32_t width = 0;
    uint32_t height = 0;
    uint32_t stride = 0;
    uint64_t modifier = 0;
    int num_fds = 0;              // total fds in native_handle
    bool exportable = false;
    std::string error;            // precise failure reason if not exportable
};

// Extract exactly one DMA-BUF fd from the buffer's native_handle.
// The returned fd is dup'd so the caller owns an independent reference.
// Returns false (with error set) if extraction is not possible.
bool extract_dma_buf_fd(AHardwareBuffer* buffer, FdExtractionResult& result);
