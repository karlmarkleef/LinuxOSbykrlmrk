// Android Buffer Acquisition Agent - MAI protocol v1 sender
// Encodes the 48-byte little-endian header and sends it with exactly one
// DMA-BUF fd via SCM_RIGHTS over a Unix-domain socket.

#pragma once

#include <cstdint>
#include <cstddef>
#include <string>
#include <sys/socket.h>

// MAI Android DMA-BUF protocol v1 constants.
static constexpr uint32_t kMaiMagic = 0x4D414942u;  // "MAIB"
static constexpr uint16_t kMaiVersion = 1u;
static constexpr size_t kMaiHeaderLen = 48u;

// Encode a BufferFrame into the 48-byte MAI protocol v1 header.
bool encode_mai_header(const struct BufferFrame& frame, uint8_t out[kMaiHeaderLen]);

// Send one 48-byte header plus exactly one fd via SCM_RIGHTS on sockfd.
// Returns true on success. On failure, the fd is closed and false is returned.
bool send_mai_frame(int sockfd, const struct BufferFrame& frame);
