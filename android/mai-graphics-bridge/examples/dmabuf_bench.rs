//! CPU-side microbenchmarks for the Android DMA-BUF boundary.
//!
//! These measure only local CPU/syscall costs:
//! - header encode + parse
//! - one `SCM_RIGHTS` fd pass over a Unix datagram socket pair
//!
//! They do **not** measure GPU, compositor or presentation performance.

use std::hint::black_box;
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd, RawFd};
use std::time::Instant;

use mai_graphics_bridge::DrmFormat;
use mai_graphics_bridge::android_dmabuf::AndroidDmabufDescriptor;

fn descriptor() -> AndroidDmabufDescriptor {
    AndroidDmabufDescriptor {
        surface_id: 42,
        format: DrmFormat::ARGB8888,
        width: 1920,
        height: 1080,
        stride: 1920 * 4,
        modifier: 0x0100_0000_0000_0002,
        timestamp_ns: 123_456_789,
    }
}

fn bench_header(iterations: u32) -> f64 {
    let descriptor = descriptor();
    for _ in 0..1_000 {
        let bytes = descriptor.encode();
        black_box(AndroidDmabufDescriptor::parse(&bytes).expect("parse"));
    }

    let start = Instant::now();
    for _ in 0..iterations {
        let bytes = descriptor.encode();
        let parsed = AndroidDmabufDescriptor::parse(black_box(&bytes)).expect("parse");
        black_box(parsed);
    }
    start.elapsed().as_nanos() as f64 / f64::from(iterations)
}

fn send_fd(socket: RawFd, fd: RawFd, payload: &[u8]) {
    let mut iov = libc::iovec {
        iov_base: payload.as_ptr() as *mut libc::c_void,
        iov_len: payload.len(),
    };
    let mut control = [0u8; 64];
    let mut message: libc::msghdr = unsafe { std::mem::zeroed() };
    message.msg_iov = &mut iov;
    message.msg_iovlen = 1;
    message.msg_control = control.as_mut_ptr() as *mut libc::c_void;
    message.msg_controllen =
        unsafe { libc::CMSG_SPACE(std::mem::size_of::<libc::c_int>() as u32) } as usize;

    let header = unsafe { libc::CMSG_FIRSTHDR(&message) };
    assert!(!header.is_null());
    unsafe {
        (*header).cmsg_level = libc::SOL_SOCKET;
        (*header).cmsg_type = libc::SCM_RIGHTS;
        (*header).cmsg_len = libc::CMSG_LEN(std::mem::size_of::<libc::c_int>() as u32) as usize;
        std::ptr::write(libc::CMSG_DATA(header) as *mut libc::c_int, fd);
    }

    let sent = unsafe { libc::sendmsg(socket, &message, 0) };
    assert_eq!(
        sent,
        payload.len() as isize,
        "sendmsg failed: {}",
        std::io::Error::last_os_error()
    );
}

fn recv_fd(socket: RawFd, payload: &mut [u8]) -> OwnedFd {
    let mut iov = libc::iovec {
        iov_base: payload.as_mut_ptr() as *mut libc::c_void,
        iov_len: payload.len(),
    };
    let mut control = [0u8; 64];
    let mut message: libc::msghdr = unsafe { std::mem::zeroed() };
    message.msg_iov = &mut iov;
    message.msg_iovlen = 1;
    message.msg_control = control.as_mut_ptr() as *mut libc::c_void;
    message.msg_controllen = control.len();

    let received = unsafe { libc::recvmsg(socket, &mut message, libc::MSG_CMSG_CLOEXEC) };
    assert_eq!(
        received,
        payload.len() as isize,
        "recvmsg failed: {}",
        std::io::Error::last_os_error()
    );

    let header = unsafe { libc::CMSG_FIRSTHDR(&message) };
    assert!(!header.is_null(), "no SCM_RIGHTS control message");
    let fd = unsafe { *(libc::CMSG_DATA(header) as *const libc::c_int) };
    assert!(fd >= 0);
    unsafe { OwnedFd::from_raw_fd(fd) }
}

fn bench_fd_pass(iterations: u32) -> f64 {
    let mut sockets = [0i32; 2];
    let result =
        unsafe { libc::socketpair(libc::AF_UNIX, libc::SOCK_DGRAM, 0, sockets.as_mut_ptr()) };
    assert_eq!(result, 0, "socketpair failed");

    let source = std::fs::File::open("/dev/null").expect("/dev/null must open");
    let descriptor = descriptor();
    let payload = descriptor.encode();

    // Warmup
    for _ in 0..100 {
        send_fd(sockets[0], source.as_raw_fd(), &payload);
        let fd = recv_fd(sockets[1], &mut [0u8; 48]);
        black_box(fd);
    }

    let start = Instant::now();
    for _ in 0..iterations {
        send_fd(sockets[0], source.as_raw_fd(), &payload);
        let mut received = [0u8; 48];
        let fd = recv_fd(sockets[1], &mut received);
        let parsed = AndroidDmabufDescriptor::parse(&received).expect("parse");
        black_box(parsed);
        black_box(fd);
    }
    let elapsed = start.elapsed().as_nanos() as f64 / f64::from(iterations);

    unsafe {
        libc::close(sockets[0]);
        libc::close(sockets[1]);
    }
    elapsed
}

fn main() {
    let header_iterations = 1_000_000;
    let fd_iterations = 5_000;

    let header_ns = bench_header(header_iterations);
    let fd_ns = bench_fd_pass(fd_iterations);

    println!("header_iterations={header_iterations}");
    println!("header_encode_parse_ns_per_op={header_ns:.2}");
    println!("fd_iterations={fd_iterations}");
    println!("fd_send_recv_parse_ns_per_op={fd_ns:.2}");
    println!("fd_send_recv_parse_us_per_op={:.3}", fd_ns / 1000.0);
    println!("note=CPU/syscall microbenchmark only; not GPU or presentation latency");
}
