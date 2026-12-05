// Android Buffer Acquisition Agent - MAI protocol v1 sender implementation

#include "mai_protocol.h"

#include "buffer_source.h"

#include <cstring>
#include <iostream>
#include <sys/socket.h>
#include <sys/uio.h>
#include <unistd.h>

bool encode_mai_header(const struct BufferFrame& frame, uint8_t out[kMaiHeaderLen]) {
    if (!out) return false;

    std::memset(out, 0, kMaiHeaderLen);

    // Offset 0: magic (4 bytes, LE)
    out[0] = static_cast<uint8_t>((kMaiMagic >> 0) & 0xFF);
    out[1] = static_cast<uint8_t>((kMaiMagic >> 8) & 0xFF);
    out[2] = static_cast<uint8_t>((kMaiMagic >> 16) & 0xFF);
    out[3] = static_cast<uint8_t>((kMaiMagic >> 24) & 0xFF);

    // Offset 4: version (2 bytes, LE)
    out[4] = static_cast<uint8_t>((kMaiVersion >> 0) & 0xFF);
    out[5] = static_cast<uint8_t>((kMaiVersion >> 8) & 0xFF);

    // Offset 6: header length (2 bytes, LE)
    uint16_t header_len = static_cast<uint16_t>(kMaiHeaderLen);
    out[6] = static_cast<uint8_t>((header_len >> 0) & 0xFF);
    out[7] = static_cast<uint8_t>((header_len >> 8) & 0xFF);

    // Offset 8: DRM fourcc (4 bytes, LE)
    uint32_t fourcc = frame.fourcc;
    out[8]  = static_cast<uint8_t>((fourcc >> 0) & 0xFF);
    out[9]  = static_cast<uint8_t>((fourcc >> 8) & 0xFF);
    out[10] = static_cast<uint8_t>((fourcc >> 16) & 0xFF);
    out[11] = static_cast<uint8_t>((fourcc >> 24) & 0xFF);

    // Offset 12: width (4 bytes, LE)
    uint32_t width = frame.width;
    out[12] = static_cast<uint8_t>((width >> 0) & 0xFF);
    out[13] = static_cast<uint8_t>((width >> 8) & 0xFF);
    out[14] = static_cast<uint8_t>((width >> 16) & 0xFF);
    out[15] = static_cast<uint8_t>((width >> 24) & 0xFF);

    // Offset 16: height (4 bytes, LE)
    uint32_t height = frame.height;
    out[16] = static_cast<uint8_t>((height >> 0) & 0xFF);
    out[17] = static_cast<uint8_t>((height >> 8) & 0xFF);
    out[18] = static_cast<uint8_t>((height >> 16) & 0xFF);
    out[19] = static_cast<uint8_t>((height >> 24) & 0xFF);

    // Offset 20: stride (4 bytes, LE)
    uint32_t stride = frame.stride;
    out[20] = static_cast<uint8_t>((stride >> 0) & 0xFF);
    out[21] = static_cast<uint8_t>((stride >> 8) & 0xFF);
    out[22] = static_cast<uint8_t>((stride >> 16) & 0xFF);
    out[23] = static_cast<uint8_t>((stride >> 24) & 0xFF);

    // Offset 24: modifier (8 bytes, LE)
    uint64_t modifier = frame.modifier;
    for (size_t i = 0; i < 8; ++i) {
        out[24 + i] = static_cast<uint8_t>((modifier >> (8 * i)) & 0xFF);
    }

    // Offset 32: timestamp (8 bytes, LE)
    uint64_t timestamp = static_cast<uint64_t>(frame.timestamp_ns);
    for (size_t i = 0; i < 8; ++i) {
        out[32 + i] = static_cast<uint8_t>((timestamp >> (8 * i)) & 0xFF);
    }

    // Offset 40: surface ID (8 bytes, LE)
    uint64_t surface_id = frame.surface_id;
    for (size_t i = 0; i < 8; ++i) {
        out[40 + i] = static_cast<uint8_t>((surface_id >> (8 * i)) & 0xFF);
    }

    return true;
}

bool send_mai_frame(int sockfd, const BufferFrame& frame) {
    if (frame.dma_buf_fd < 0) {
        std::cerr << "[agent] cannot send frame: no DMA-BUF fd" << std::endl;
        return false;
    }

    uint8_t header[kMaiHeaderLen];
    if (!encode_mai_header(frame, header)) {
        std::cerr << "[agent] failed to encode MAI header" << std::endl;
        return false;
    }

    struct iovec iov{};
    iov.iov_base = header;
    iov.iov_len = kMaiHeaderLen;

    // Control message buffer large enough for one int fd.
    char cmsg_buf[CMSG_SPACE(sizeof(int))];
    struct msghdr msg{};
    msg.msg_iov = &iov;
    msg.msg_iovlen = 1;
    msg.msg_control = cmsg_buf;
    msg.msg_controllen = sizeof(cmsg_buf);

    struct cmsghdr* cmsg = CMSG_FIRSTHDR(&msg);
    cmsg->cmsg_level = SOL_SOCKET;
    cmsg->cmsg_type = SCM_RIGHTS;
    cmsg->cmsg_len = CMSG_LEN(sizeof(int));
    std::memcpy(CMSG_DATA(cmsg), &frame.dma_buf_fd, sizeof(int));

    ssize_t sent = sendmsg(sockfd, &msg, 0);
    if (sent < 0) {
        std::cerr << "[agent] sendmsg failed: " << errno << std::endl;
        return false;
    }
    if (static_cast<size_t>(sent) != kMaiHeaderLen) {
        std::cerr << "[agent] sendmsg sent " << sent << " bytes, expected "
                  << kMaiHeaderLen << std::endl;
        return false;
    }

    return true;
}
