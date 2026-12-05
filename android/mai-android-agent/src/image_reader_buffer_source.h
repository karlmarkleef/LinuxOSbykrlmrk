// Android Buffer Acquisition Agent - ImageReader buffer source header
#pragma once

#include "buffer_source.h"

#include <android/native_window.h>
#include <media/NdkImage.h>
#include <media/NdkImageReader.h>

class ImageReaderBufferSource : public BufferSource {
public:
    ImageReaderBufferSource(uint32_t width, uint32_t height, uint64_t surface_id);
    ~ImageReaderBufferSource() override;

    bool initialize() override;
    bool acquire(BufferFrame& frame) override;
    void release(BufferFrame& frame) override;

    // Return the ANativeWindow* that a producer should render into.
    ANativeWindow* producer_window();

    std::string name() const override { return "image-reader"; }

private:
    static int64_t monotonic_now_ns();

    uint32_t width_;
    uint32_t height_;
    uint64_t surface_id_;
    AImageReader* reader_ = nullptr;
    AImage* image_ = nullptr;
};
