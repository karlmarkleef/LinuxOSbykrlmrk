// Android Buffer Acquisition Agent - Agent-owned buffer source
// Allocates its own AHardwareBuffer via AHardwareBuffer_allocate.
// Useful for development and loopback testing; does NOT prove arbitrary
// application frame acquisition.

#include "agent_owned_buffer_source.h"

#include <android/hardware_buffer.h>
#include "native_handle_compat.h"
#include <cstring>
#include <iostream>
#include <unistd.h>
#include <time.h>

AgentOwnedBufferSource::AgentOwnedBufferSource(uint32_t width, uint32_t height,
                                                uint64_t surface_id)
    : width_(width), height_(height), surface_id_(surface_id),
      buffer_(nullptr) {}

AgentOwnedBufferSource::~AgentOwnedBufferSource() {
    if (buffer_) {
        AHardwareBuffer_release(buffer_);
    }
}

bool AgentOwnedBufferSource::initialize() {
    AHardwareBuffer_Desc desc{};
    desc.width = width_;
    desc.height = height_;
    desc.layers = 1;
    desc.format = AHARDWAREBUFFER_FORMAT_R8G8B8A8_UNORM;
    desc.usage = AHARDWAREBUFFER_USAGE_GPU_COLOR_OUTPUT |
                 AHARDWAREBUFFER_USAGE_CPU_READ_OFTEN |
                 AHARDWAREBUFFER_USAGE_CPU_WRITE_OFTEN;
    desc.stride = 0;  // ignored for allocate
    desc.rfu0 = 0;
    desc.rfu1 = 0;

    int result = AHardwareBuffer_allocate(&desc, &buffer_);
    if (result != 0) {
        std::cerr << "[agent] AHardwareBuffer_allocate failed: " << result
                  << std::endl;
        return false;
    }

    AHardwareBuffer_Desc out_desc{};
    AHardwareBuffer_describe(buffer_, &out_desc);
    std::cout << "[agent] allocated buffer " << width_ << "x" << height_
              << " format=" << out_desc.format
              << " stride=" << out_desc.stride << std::endl;
    return true;
}

bool AgentOwnedBufferSource::acquire(BufferFrame& frame) {
    if (!buffer_) {
        frame.export_error = "no buffer allocated";
        return false;
    }

    // Retain the buffer for this frame.
    AHardwareBuffer_acquire(buffer_);

    const native_handle_t* handle = AHardwareBuffer_getNativeHandle(buffer_);
    if (!handle) {
        AHardwareBuffer_release(buffer_);
        frame.export_error = "AHardwareBuffer_getNativeHandle returned NULL";
        return false;
    }

    if (handle->numFds < 1) {
        AHardwareBuffer_release(buffer_);
        frame.export_error = "native_handle has no DMA-BUF fd";
        return false;
    }

    // Duplicate the DMA-BUF fd so the recipient owns an independent reference.
    int dma_buf_fd = static_cast<int>(handle->data[0]);
    int dup_fd = dup(dma_buf_fd);
    if (dup_fd < 0) {
        AHardwareBuffer_release(buffer_);
        frame.export_error = "failed to dup DMA-BUF fd";
        return false;
    }

    AHardwareBuffer_Desc desc{};
    AHardwareBuffer_describe(buffer_, &desc);

    frame.dma_buf_fd = dup_fd;
    frame.fourcc = 0x41425241;  // ARGB8888 mapping
    frame.width = width_;
    frame.height = height_;
    frame.stride = desc.stride;
    frame.modifier = 0;  // linear allocation from NDK
    frame.timestamp_ns = monotonic_now_ns();
    frame.surface_id = surface_id_;
    frame.package_name = "agent.owned";
    frame.activity_name = "AgentMain";
    frame.exportable = true;
    frame.hardware_buffer = buffer_;  // retained; release() will release it
    return true;
}

void AgentOwnedBufferSource::release(BufferFrame& frame) {
    if (frame.hardware_buffer) {
        AHardwareBuffer_release(frame.hardware_buffer);
        frame.hardware_buffer = nullptr;
    }
}

int64_t AgentOwnedBufferSource::monotonic_now_ns() {
    struct timespec ts{};
    clock_gettime(CLOCK_MONOTONIC, &ts);
    return static_cast<int64_t>(ts.tv_sec) * 1000000000LL + ts.tv_nsec;
}
