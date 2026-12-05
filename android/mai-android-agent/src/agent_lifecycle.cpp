// Android Buffer Acquisition Agent - Agent lifecycle implementation

#include "agent_lifecycle.h"
#include "buffer_source.h"
#include "mai_protocol.h"

#include <arpa/inet.h>
#include <cerrno>
#include <chrono>
#include <cstring>
#include <iostream>
#include <string>
#include <sys/socket.h>
#include <sys/un.h>
#include <unistd.h>

AgentLifecycle::AgentLifecycle() = default;

AgentLifecycle::~AgentLifecycle() {
    stop();
    close_socket();
}

bool AgentLifecycle::init(BufferSource* source, uint64_t surface_id,
                          const std::string& host_socket_path) {
    source_ = source;
    surface_id_ = surface_id;
    host_socket_path_ = host_socket_path;
    return true;
}

void AgentLifecycle::stop() {
    running_ = false;
}

bool AgentLifecycle::connect_socket() {
    close_socket();

    sockfd_ = socket(AF_UNIX, SOCK_SEQPACKET | SOCK_CLOEXEC, 0);
    if (sockfd_ < 0) {
        std::cerr << "[agent] socket() failed: " << errno << std::endl;
        return false;
    }

    struct sockaddr_un addr{};
    addr.sun_family = AF_UNIX;
    if (host_socket_path_.size() >= sizeof(addr.sun_path)) {
        std::cerr << "[agent] socket path too long" << std::endl;
        close_socket();
        return false;
    }
    std::strncpy(addr.sun_path, host_socket_path_.c_str(),
                 sizeof(addr.sun_path) - 1);

    // Retry connection a few times with backoff (host listener may not be ready).
    for (int attempt = 0; attempt < 10; ++attempt) {
        int ret = connect(sockfd_,
                          reinterpret_cast<struct sockaddr*>(&addr),
                          sizeof(addr));
        if (ret == 0) {
            std::cout << "[agent] connected to " << host_socket_path_ << std::endl;
            return true;
        }
        if (errno != ECONNREFUSED && errno != ENOENT) {
            std::cerr << "[agent] connect() failed: " << errno << std::endl;
            close_socket();
            return false;
        }
        std::cout << "[agent] connect attempt " << (attempt + 1)
                  << " failed (" << errno << "), retrying..." << std::endl;
        usleep(500000);  // 500 ms
    }

    std::cerr << "[agent] could not connect to " << host_socket_path_ << std::endl;
    close_socket();
    return false;
}

void AgentLifecycle::close_socket() {
    if (sockfd_ >= 0) {
        close(sockfd_);
        sockfd_ = -1;
    }
}

bool AgentLifecycle::send_frame(const BufferFrame& frame) {
    if (sockfd_ < 0) {
        std::cerr << "[agent] not connected" << std::endl;
        return false;
    }
    return ::send_mai_frame(sockfd_, frame);
}

int AgentLifecycle::run() {
    if (!source_) {
        std::cerr << "[agent] no buffer source" << std::endl;
        return 1;
    }

    if (!source_->initialize()) {
        std::cerr << "[agent] buffer source initialization failed" << std::endl;
        return 1;
    }

    if (!connect_socket()) {
        std::cerr << "[agent] initial connection failed" << std::endl;
        return 1;
    }

    running_ = true;
    std::cout << "[agent] acquisition loop running (source=" << source_->name()
              << ")" << std::endl;

    int exit_code = 0;
    BufferFrame frame{};

    while (running_) {
        frame = BufferFrame{};  // reset

        if (!source_->acquire(frame)) {
            // Source reported a non-fatal acquisition issue (e.g., no frame
            // ready yet). Log and retry after a short delay.
            if (!frame.export_error.empty()) {
                std::cerr << "[agent] acquire: " << frame.export_error << std::endl;
            }
            usleep(16667);  // ~60 fps poll interval
            continue;
        }

        if (!frame.exportable) {
            // Buffer exists but cannot be exported as DMA-BUF. Report reason
            // but do NOT fall back to a CPU copy.
            std::cerr << "[agent] buffer not exportable: " << frame.export_error
                      << std::endl;
            source_->release(frame);
            usleep(16667);
            continue;
        }

        // Override surface_id from agent configuration.
        frame.surface_id = surface_id_;

        if (!send_frame(frame)) {
            std::cerr << "[agent] send failed; attempting reconnect" << std::endl;
            source_->release(frame);
            if (!connect_socket()) {
                std::cerr << "[agent] reconnect failed; exiting" << std::endl;
                exit_code = 1;
                break;
            }
            continue;
        }

        std::cout << "[agent] sent frame surface_id=" << frame.surface_id
                  << " " << frame.width << "x" << frame.height
                  << " fd=" << frame.dma_buf_fd << std::endl;

        // Release the buffer after successful send.
        source_->release(frame);

        // Frame pacing: ~60 fps.
        usleep(16667);
    }

    close_socket();
    return exit_code;
}
