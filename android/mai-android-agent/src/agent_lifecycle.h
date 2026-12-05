// Android Buffer Acquisition Agent - Agent lifecycle
// Socket connection, reconnect, shutdown, and main acquisition loop.

#pragma once

#include <atomic>
#include <string>
#include <cstdint>

struct BufferFrame;
class BufferSource;

// Runs the agent: connects to the MAI host socket, acquires buffers, sends
// them via SCM_RIGHTS, and handles reconnect/shutdown.
class AgentLifecycle {
public:
    AgentLifecycle();
    ~AgentLifecycle();

    // Initialize the agent with a buffer source (caller retains ownership).
    bool init(BufferSource* source, uint64_t surface_id,
              const std::string& host_socket_path);

    // Run the main loop until stop() is called or a fatal error occurs.
    // Returns the exit code.
    int run();

    // Request a graceful shutdown (thread-safe).
    void stop();

private:
    bool connect_socket();
    void close_socket();
    bool send_frame(const BufferFrame& frame);

    BufferSource* source_ = nullptr;
    uint64_t surface_id_ = 0;
    std::string host_socket_path_;
    int sockfd_ = -1;
    std::atomic<bool> running_{false};
};
