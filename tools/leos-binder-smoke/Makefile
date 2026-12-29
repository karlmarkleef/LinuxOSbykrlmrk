# SPDX-License-Identifier: GPL-2.0-only
# LEOS Binder smoke test — static userspace binary for the validation VM.

KERNEL ?= ../../kernel/linux-gregkh
CC ?= gcc
CFLAGS ?= -O2 -Wall -Wextra
CPPFLAGS += -idirafter $(KERNEL)/include/uapi \
            -idirafter $(KERNEL)/arch/x86/include/uapi
LDFLAGS += -static

BIN := leos-binder-smoke

.PHONY: all clean

all: $(BIN)

$(BIN): leos-binder-smoke.c
	$(CC) $(CFLAGS) $(CPPFLAGS) -o $@ $< $(LDFLAGS)

clean:
	rm -f $(BIN)
