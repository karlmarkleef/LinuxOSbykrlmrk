// Android Buffer Acquisition Agent - Entry point
// MAI M3.8 Phase 3: Native Android Agent
//
// Build (cross-compile from Linux host with NDK r27c):
//
//   $NDK=/home/workspace/tools/android-ndk-r27c
//   $NDK/toolchains/llvm/prebuilt/linux-x86_64/bin/aarch64-linux-android35-clang++ \
//     -std=c++17 -O2 -Wall -Wextra \
//     -I$NDK/toolchains/llvm/prebuilt/linux-x86_64/sysroot/usr/include \
//     src/agent_main.cpp src/agent_owned_buffer_source.cpp \
//     src/image_reader_buffer_source.cpp src/fd_extractor.cpp \
//     src/mai_protocol.cpp src/agent_lifecycle.cpp \
//     -o mai_android_agent -llog -landroid -lmedia

#include "buffer_source.h"
#include "agent_owned_buffer_source.h"
#include "image_reader_buffer_source.h"
#include "agent_lifecycle.h"

#include <cstdlib>
#include <iostream>
#include <string>

static constexpr uint64_t kDefaultSurfaceId = 1;
static constexpr uint32_t kDefaultWidth = 640;
static constexpr uint32_t kDefaultHeight = 480;

int main(int argc, char** argv) {
    std::string socket_path = "/tmp/mai-android-dmabuf.sock";
    uint64_t surface_id = kDefaultSurfaceId;
    uint32_t width = kDefaultWidth;
    uint32_t height = kDefaultHeight;
    bool use_image_reader = false;

    for (int i = 1; i < argc; ++i) {
        std::string arg = argv[i];
        if (arg == "--socket" && i + 1 < argc) {
            socket_path = argv[++i];
        } else if (arg == "--surface-id" && i + 1 < argc) {
            surface_id = static_cast<uint64_t>(std::stoul(argv[++i]));
        } else if (arg == "--width" && i + 1 < argc) {
            width = static_cast<uint32_t>(std::stoul(argv[++i]));
        } else if (arg == "--height" && i + 1 < argc) {
            height = static_cast<uint32_t>(std::stoul(argv[++i]));
        } else if (arg == "--image-reader") {
            use_image_reader = true;
        } else if (arg == "--help") {
            std::cout << "Usage: mai_android_agent [--socket PATH] "
                         "[--surface-id ID] [--width W] [--height H] "
                         "[--image-reader]\n";
            return 0;
        }
    }

    std::cout << "[agent] MAI Android Buffer Acquisition Agent starting"
              << std::endl;
    std::cout << "[agent] socket=" << socket_path
              << " surface_id=" << surface_id
              << " " << width << "x" << height
              << " source=" << (use_image_reader ? "image-reader" : "agent-owned")
              << std::endl;

    BufferSource* source = nullptr;
    if (use_image_reader) {
        source = new ImageReaderBufferSource(width, height, surface_id);
    } else {
        source = new AgentOwnedBufferSource(width, height, surface_id);
    }

    AgentLifecycle lifecycle;
    if (!lifecycle.init(source, surface_id, socket_path)) {
        std::cerr << "[agent] lifecycle init failed" << std::endl;
        delete source;
        return 1;
    }

    int exit_code = lifecycle.run();

    delete source;
    std::cout << "[agent] shutdown complete (exit=" << exit_code << ")"
              << std::endl;
    return exit_code;
}
