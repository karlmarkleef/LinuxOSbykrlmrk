// Android Buffer Acquisition Agent - Agent-owned buffer source header
#pragma once

#include "buffer_source.h"

class AgentOwnedBufferSource : public BufferSource {
public:
    AgentOwnedBufferSource(uint32_t width, uint32_t height, uint64_t surface_id);
    ~AgentOwnedBufferSource() override;

    bool initialize() override;
    bool acquire(BufferFrame& frame) override;
    void release(BufferFrame& frame) override;
    std::string name() const override { return "agent-owned"; }

private:
    static int64_t monotonic_now_ns();

    uint32_t width_;
    uint32_t height_;
    uint64_t surface_id_;
    AHardwareBuffer* buffer_ = nullptr;
};
