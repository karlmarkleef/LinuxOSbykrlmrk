// Android Buffer Acquisition Agent - Buffer source abstraction
// Part of MAI M3.8 Phase 3: Native Android Agent

#pragma once

#include <android/hardware_buffer.h>
#include <cstdint>
#include <string>

// Metadata describing one acquired graphics buffer, matching the MAI
// Android DMA-BUF protocol v1 48-byte header layout.
struct BufferFrame {
    int32_t dma_buf_fd = -1;          // Owned DMA-BUF fd (caller closes)
    uint32_t fourcc = 0;              // DRM fourcc code
    uint32_t width = 0;               // Width in pixels
    uint32_t height = 0;              // Height in pixels
    uint32_t stride = 0;              // Row stride in bytes
    uint64_t modifier = 0;            // DRM format modifier
    int64_t timestamp_ns = 0;         // Producer timestamp (CLOCK_MONOTONIC)
    uint64_t surface_id = 0;          // Android surface ID
    std::string package_name;         // Owning package (diagnostic)
    std::string activity_name;        // Owning activity (diagnostic)
    bool exportable = false;          // Whether DMA-BUF export succeeded
    std::string export_error;         // Precise reason if not exportable

    AHardwareBuffer* hardware_buffer = nullptr;  // Retained buffer (caller releases)
};

// Abstract source of graphics buffers. Implementations are responsible for
// acquiring a real AHardwareBuffer and filling in a BufferFrame.
class BufferSource {
public:
    virtual ~BufferSource() = default;

    // Initialize the source. Returns true on success.
    virtual bool initialize() = 0;

    // Acquire the next available buffer. Returns true if a frame was acquired.
    // On failure, populate frame.export_error and return false.
    virtual bool acquire(BufferFrame& frame) = 0;

    // Release a previously acquired frame's retained resources.
    virtual void release(BufferFrame& frame) = 0;

    // Human-readable source name (for logging).
    virtual std::string name() const = 0;
};
