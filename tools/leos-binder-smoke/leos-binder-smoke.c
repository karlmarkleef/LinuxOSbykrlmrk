// SPDX-License-Identifier: GPL-2.0-only
/*
 * LEOS Binder smoke test (M4.18.9E)
 *
 * Purpose:
 *   Exercise the Linux Binder driver from userspace without Android
 *   userspace. Used in the disposable validation VM to prove, in order:
 *
 *     1. the Binder device accepts BINDER_VERSION,
 *     2. binderfs can allocate a new device through binder-control,
 *     3. a real one-way Binder transaction reaches a context manager.
 *
 * This is deliberately small and dependency-free (static libc only). It is
 * not a production Binder implementation and does not replace libbinder.
 *
 * Build:
 *   make -C tools/leos-binder-smoke KERNEL_UAPI=<kernel>/include/uapi \
 *        ARCH_UAPI=<kernel>/arch/x86/include/uapi
 *
 * Usage:
 *   leos-binder-smoke version     /dev/binderfs/binder
 *   leos-binder-smoke add         /dev/binderfs/binder-control test-binder
 *   leos-binder-smoke transaction /dev/binderfs/binder
 *   leos-binder-smoke self        /dev/binderfs/binder /dev/binderfs/binder-control
 */

#define _GNU_SOURCE

#include <errno.h>
#include <fcntl.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/ioctl.h>
#include <sys/mman.h>
#include <sys/stat.h>
#include <sys/types.h>
#include <sys/wait.h>
#include <unistd.h>

#include <linux/android/binder.h>
#include <linux/android/binderfs.h>

#define BINDER_MAP_SIZE (1u << 20)
#define READ_WORDS 512

static const char *prog = "leos-binder-smoke";

static void fail(const char *what)
{
	fprintf(stderr, "BINDER_SMOKE: FAIL %s: %s\n", what, strerror(errno));
}

static int open_device(const char *path)
{
	int fd = open(path, O_RDWR | O_CLOEXEC);

	if (fd < 0)
		fail(path);
	return fd;
}

static void *map_device(int fd, const char *path)
{
	void *map = mmap(NULL, BINDER_MAP_SIZE, PROT_READ, MAP_PRIVATE, fd, 0);

	if (map == MAP_FAILED)
		fail(path);
	return map;
}

static int cmd_version(const char *path)
{
	struct binder_version version = { 0 };
	int fd = open_device(path);

	if (fd < 0)
		return 1;
	if (ioctl(fd, BINDER_VERSION, &version) < 0) {
		fail("BINDER_VERSION");
		close(fd);
		return 1;
	}
	printf("BINDER_SMOKE: VERSION ok protocol=%d\n", version.protocol_version);
	close(fd);
	return 0;
}

static int cmd_add(const char *control_path, const char *name)
{
	struct binderfs_device device = { 0 };
	char path[512];
	int fd, ret;

	if (strlen(name) >= sizeof(device.name)) {
		fprintf(stderr, "BINDER_SMOKE: FAIL name too long\n");
		return 1;
	}
	strncpy(device.name, name, sizeof(device.name) - 1);

	fd = open_device(control_path);
	if (fd < 0)
		return 1;
	ret = ioctl(fd, BINDER_CTL_ADD, &device);
	if (ret < 0) {
		fail("BINDER_CTL_ADD");
		close(fd);
		return 1;
	}
	close(fd);

	printf("BINDER_SMOKE: CTL_ADD ok name=%s major=%u minor=%u\n",
	       device.name, device.major, device.minor);

	snprintf(path, sizeof(path), "/dev/binderfs/%s", device.name);
	if (cmd_version(path) != 0) {
		fprintf(stderr, "BINDER_SMOKE: FAIL allocated device unusable\n");
		return 1;
	}

	if (unlink(path) < 0) {
		fail("unlink allocated device");
		return 1;
	}
	printf("BINDER_SMOKE: CTL_REMOVE ok name=%s\n", device.name);
	return 0;
}

/*
 * Read one command from the driver read buffer. Returns the number of bytes
 * consumed, or 0 on a short/invalid buffer.
 */
static size_t parse_read_buffer(const uint8_t *buf, size_t len,
				int *saw_transaction, int *failed, int *code,
				binder_uintptr_t *tr_buffer)
{
	size_t off = 0;

	while (off + sizeof(uint32_t) <= len) {
		uint32_t cmd;
		const uint8_t *payload = buf + off + sizeof(uint32_t);
		size_t payload_len = 0;

		memcpy(&cmd, buf + off, sizeof(cmd));

		switch (cmd) {
		case BR_NOOP:
		case BR_TRANSACTION_COMPLETE:
		case BR_SPAWN_LOOPER:
			break;
		case BR_TRANSACTION: {
			struct binder_transaction_data tr;

			payload_len = sizeof(tr);
			if (off + sizeof(cmd) + payload_len > len)
				return 0;
			memcpy(&tr, payload, sizeof(tr));
			*code = (int)tr.code;
			*saw_transaction = 1;
			*tr_buffer = tr.data.ptr.buffer;
			printf("BINDER_SMOKE: TRANSACTION ok code=%u oneway=%u data_size=%llu sender_pid=%d\n",
			       tr.code, !!(tr.flags & TF_ONE_WAY),
			       (unsigned long long)tr.data_size,
			       (int)tr.sender_pid);
			break;
		}
		case BR_TRANSACTION_SEC_CTX: {
			struct binder_transaction_data_secctx secctx;

			payload_len = sizeof(secctx);
			if (off + sizeof(cmd) + payload_len > len)
				return 0;
			memcpy(&secctx, payload, sizeof(secctx));
			*code = (int)secctx.transaction_data.code;
			*saw_transaction = 1;
			*tr_buffer = secctx.transaction_data.data.ptr.buffer;
			printf("BINDER_SMOKE: TRANSACTION ok code=%u oneway=%u data_size=%llu sender_pid=%d secctx=1\n",
			       secctx.transaction_data.code,
			       !!(secctx.transaction_data.flags & TF_ONE_WAY),
			       (unsigned long long)secctx.transaction_data.data_size,
			       (int)secctx.transaction_data.sender_pid);
			break;
		}
		case BR_REPLY:
			payload_len = sizeof(struct binder_transaction_data);
			break;
		case BR_INCREFS:
		case BR_ACQUIRE:
		case BR_RELEASE:
		case BR_DECREFS:
			payload_len = sizeof(struct binder_ptr_cookie);
			break;
		case BR_DEAD_BINDER:
		case BR_CLEAR_DEATH_NOTIFICATION_DONE:
			payload_len = sizeof(binder_uintptr_t);
			break;
		case BR_ERROR:
			payload_len = sizeof(__s32);
			break;
		case BR_FAILED_REPLY:
		case BR_DEAD_REPLY:
		case BR_FROZEN_REPLY:
		case BR_TRANSACTION_PENDING_FROZEN:
			*failed = 1;
			break;
		default:
			fprintf(stderr,
				"BINDER_SMOKE: FAIL unknown read command 0x%x\n",
				cmd);
			*failed = 1;
			return 0;
		}

		off += sizeof(cmd) + payload_len;
	}
	return off;
}

struct write_cmd {
	uint32_t cmd;
	struct binder_transaction_data tr;
} __attribute__((packed));

struct free_cmd {
	uint32_t cmd;
	binder_uintptr_t ptr;
} __attribute__((packed));

static int binder_write(int fd, const void *buf, size_t len)
{
	struct binder_write_read bwr = { 0 };

	bwr.write_size = len;
	bwr.write_buffer = (binder_uintptr_t)buf;
	if (ioctl(fd, BINDER_WRITE_READ, &bwr) < 0) {
		fail("BINDER_WRITE_READ(write)");
		return 1;
	}
	if (bwr.write_consumed != len) {
		fprintf(stderr,
			"BINDER_SMOKE: FAIL short write consumed=%llu/%zu\n",
			(unsigned long long)bwr.write_consumed, len);
		return 1;
	}
	return 0;
}

static int client_send(int fd)
{
	struct write_cmd wc = { 0 };
	uint8_t readbuf[READ_WORDS * sizeof(uint64_t)];
	struct binder_write_read bwr = { 0 };
	int saw = 0, failed = 0, code = 0;
	uint32_t payload = 0x4c454f53; /* "LEOS" */

	wc.cmd = BC_TRANSACTION;
	wc.tr.target.handle = 0; /* context manager */
	wc.tr.code = 0x4d343138; /* M418 */
	wc.tr.flags = TF_ONE_WAY;
	wc.tr.data_size = sizeof(payload);
	wc.tr.data.ptr.buffer = (binder_uintptr_t)&payload;
	wc.tr.data.ptr.offsets = 0;

	bwr.write_size = sizeof(wc);
	bwr.write_buffer = (binder_uintptr_t)&wc;
	bwr.read_size = sizeof(readbuf);
	bwr.read_buffer = (binder_uintptr_t)readbuf;

	if (ioctl(fd, BINDER_WRITE_READ, &bwr) < 0) {
		fail("BINDER_WRITE_READ(send)");
		return 1;
	}
	parse_read_buffer(readbuf, bwr.read_consumed, &saw, &failed, &code, NULL);
	if (failed) {
		fprintf(stderr, "BINDER_SMOKE: FAIL client transaction rejected\n");
		return 1;
	}
	printf("BINDER_SMOKE: CLIENT_SENT ok consumed=%llu/%zu\n",
	       (unsigned long long)bwr.write_consumed, sizeof(wc));
	return 0;
}

static int server_receive(int fd)
{
	uint8_t readbuf[READ_WORDS * sizeof(uint64_t)];
	int saw = 0, failed = 0, code = 0;
	binder_uintptr_t tr_buffer = 0;

	for (int i = 0; i < 8; i++) {
		struct binder_write_read bwr = { 0 };
		size_t used;

		bwr.read_size = sizeof(readbuf);
		bwr.read_buffer = (binder_uintptr_t)readbuf;
		if (ioctl(fd, BINDER_WRITE_READ, &bwr) < 0) {
			if (errno == EINTR)
				continue;
			fail("BINDER_WRITE_READ(recv)");
			return 1;
		}
		used = parse_read_buffer(readbuf, bwr.read_consumed, &saw,
					 &failed, &code, &tr_buffer);
		(void)used;
		if (failed)
			return 1;
		if (saw) {
			if (tr_buffer) {
				struct free_cmd fc = { 0 };

				fc.cmd = BC_FREE_BUFFER;
				fc.ptr = tr_buffer;
				if (binder_write(fd, &fc, sizeof(fc)) != 0)
					return 1;
				printf("BINDER_SMOKE: BUFFER_FREED ok\n");
			}
			return 0;
		}
	}
	fprintf(stderr, "BINDER_SMOKE: FAIL no transaction received\n");
	return 1;
}

static int cmd_transaction(const char *path)
{
	int fd = open_device(path);
	void *map;
	int zero = 0;
	pid_t child;
	int status;

	if (fd < 0)
		return 1;
	map = map_device(fd, path);
	if (map == MAP_FAILED) {
		close(fd);
		return 1;
	}

	if (ioctl(fd, BINDER_SET_CONTEXT_MGR, &zero) < 0) {
		fail("BINDER_SET_CONTEXT_MGR");
		close(fd);
		return 1;
	}
	printf("BINDER_SMOKE: CONTEXT_MGR ok\n");

	{
		uint32_t enter = BC_ENTER_LOOPER;

		if (binder_write(fd, &enter, sizeof(enter)) != 0) {
			close(fd);
			return 1;
		}
		printf("BINDER_SMOKE: ENTER_LOOPER ok\n");
	}

	child = fork();
	if (child < 0) {
		fail("fork");
		close(fd);
		return 1;
	}
	if (child == 0) {
		int cfd = open_device(path);
		int rc;

		if (cfd < 0)
			_exit(1);
		if (map_device(cfd, path) == MAP_FAILED)
			_exit(1);
		rc = client_send(cfd);
		close(cfd);
		_exit(rc ? 1 : 0);
	}

	status = server_receive(fd);
	if (waitpid(child, &status, 0) < 0) {
		fail("waitpid");
		close(fd);
		return 1;
	}
	close(fd);
	if (status != 0) {
		fprintf(stderr, "BINDER_SMOKE: FAIL client exit=%d\n", status);
		return 1;
	}
	return status;
}

static void usage(void)
{
	fprintf(stderr,
		"usage: %s version <device>\n"
		"       %s add <binder-control> <name>\n"
		"       %s transaction <device>\n"
		"       %s self <device> <binder-control>\n",
		prog, prog, prog, prog);
}

int main(int argc, char **argv)
{
	if (argc < 2) {
		usage();
		return 2;
	}

	if (!strcmp(argv[1], "version") && argc == 3)
		return cmd_version(argv[2]);
	if (!strcmp(argv[1], "add") && argc == 4)
		return cmd_add(argv[2], argv[3]);
	if (!strcmp(argv[1], "transaction") && argc == 3)
		return cmd_transaction(argv[2]);
	if (!strcmp(argv[1], "self") && argc == 4) {
		if (cmd_version(argv[2]) != 0)
			return 1;
		if (cmd_transaction(argv[2]) != 0)
			return 1;
		if (cmd_add(argv[3], "leos-test") != 0)
			return 1;
		printf("BINDER_SMOKE: SELF ok\n");
		return 0;
	}

	usage();
	return 2;
}
