// Android Buffer Acquisition Agent - ImageReader buffer source
// Acquires real frames from an AImageReader whose ANativeWindow is fed by a
// cooperating producer (e.g., an Android app rendering into a SurfaceView).

#include "image_reader_buffer_source.h"

#include <android/hardware_buffer.h>
#include "native_handle_compat.h"
#include <media/NdkMediaError.h>
#include <cstring>
#include <iostream>
#include <unistd.h>
#include <time.h>

ImageReaderBufferSource::ImageReaderBufferSource(uint32_t width, uint32_t height,
                                                  uint64_t surface_id)
    : width_(width), height_(height), surface_id_(surface_id),
      reader_(nullptr), image_(nullptr) {}

ImageReaderBufferSource::~ImageReaderBufferSource() {
    if (image_) {
        AImage_delete(image_);
    }
    if (reader_) {
        AImageReader_delete(reader_);
    }
}

bool ImageReaderBufferSource::initialize() {
    media_status_t status = AImageReader_newWithUsage(
        static_cast<int32_t>(width_),
        static_cast<int32_t>(height_),
        AIMAGE_FORMAT_RGBA_8888,
        AHARDWAREBUFFER_USAGE_GPU_COLOR_OUTPUT |
        AHARDWAREBUFFER_USAGE_CPU_READ_OFTEN,
        2,  // maxImages
        &reader_);
    if (status != AMEDIA_OK) {
        std::cerr << "[agent] AImageReader_newWithUsage failed: " << status
                  << std::endl;
        return false;
    }
    std::cout << "[agent] ImageReader created " << width_ << "x" << height_
              << std::endl;
    return true;
}

ANativeWindow* ImageReaderBufferSource::producer_window() {
    ANativeWindow* window = nullptr;
    media_status_t status = AImageReader_getWindow(reader_, &window);
    if (status != AMEDIA_OK) {
        std::cerr << "[agent] AImageReader_getWindow failed: " << status
                  << std::endl;
        return nullptr;
    }
    return window;
}

bool ImageReaderBufferSource::acquire(BufferFrame& frame) {
    if (!reader_) {
        frame.export_error = "no ImageReader";
        return false;
    }

    if (image_) {
        AImage_delete(image_);
        image_ = nullptr;
    }

    media_status_t status = AImageReader_acquireNextImage(reader_, &image_);
    if (status != AMEDIA_OK) {
        frame.export_error = "AImageReader_acquireNextImage failed";
        return false;
    }

    AHardwareBuffer* buffer = nullptr;
    status = AImage_getHardwareBuffer(image_, &buffer);
    if (status != AMEDIA_OK || !buffer) {
        AImage_delete(image_);
        image_ = nullptr;
        frame.export_error = "AImage_getHardwareBuffer failed";
        return false;
    }

    const native_handle_t* handle = AHardwareBuffer_getNativeHandle(buffer);
    if (!handle) {
        frame.export_error = "AHardwareBuffer_getNativeHandle returned NULL";
        return false;
    }

    if (handle->numFds < 1) {
        frame.export_error = "native_handle has no DMA-BUF fd";
        return false;
    }

    int dma_buf_fd = static_cast<int>(handle->data[0]);
    int dup_fd = dup(dma_buf_fd);
    if (dup_fd < 0) {
        frame.export_error = "failed to dup DMA-BUF fd";
        return false;
    }

    int32_t img_width = 0, img_height = 0;
    AImage_getWidth(image_, &img_width);
    AImage_getHeight(image_, &img_height);
    int64_t timestamp = 0;
    AImage_getTimestamp(image_, &timestamp);

    AHardwareBuffer_Desc desc{};
    AHardwareBuffer_describe(buffer, &desc);

    frame.dma_buf_fd = dup_fd;
    frame.fourcc = 0x41425241;  // ARGB8888 mapping
    frame.width = static_cast<uint32_t>(img_width);
    frame.height = static_cast<uint32_t>(img_height);
    frame.stride = desc.stride;
    frame.modifier = 0;
    frame.timestamp_ns = timestamp;
    frame.surface_id = surface_id_;
    frame.package_name = "image-reader.producer";
    frame.activity_name = "ProducerActivity";
    frame.exportable = true;
    frame.hardware_buffer = buffer;  // retained via image_; release via AImage_delete
    return true;
}

void ImageReaderBufferSource::release(BufferFrame& frame) {
    if (image_) {
        AImage_delete(image_);
        image_ = nullptr;
    }
    frame.hardware_buffer = nullptr;
}

int64_t ImageReaderBufferSource::monotonic_now_ns() {
    struct timespec ts{};
    clock_gettime(CLOCK_MONOTONIC, &ts);
    return static_cast<int64_t>(ts.tv_sec) * 1000000000LL + ts.tv_nsec;
}
