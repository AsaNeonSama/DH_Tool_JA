use std::net::{TcpListener, UdpSocket};

use dh_win32::net_table::{
    bounded_ip_table_row_count, fetch_growing_buffer_bounded, find_udp_listener_pid,
    is_tcp_port_listening,
};

#[test]
fn udp_listener_lookup_matches_ipv4_and_ipv6() {
    let my_pid = std::process::id();

    let sock_v4 = UdpSocket::bind("127.0.0.1:0").expect("bind ipv4 udp");
    let port_v4 = sock_v4.local_addr().unwrap().port();
    let res_v4 = find_udp_listener_pid(port_v4, Some(my_pid));
    assert!(res_v4.available);
    assert_eq!(res_v4.pid, Some(my_pid));

    // Wrong expected PID must return None
    let wrong = find_udp_listener_pid(port_v4, Some(my_pid.wrapping_add(999_999)));
    assert!(wrong.available);
    assert_eq!(wrong.pid, None);

    drop(sock_v4);

    if let Ok(sock_v6) = UdpSocket::bind("[::1]:0") {
        let port_v6 = sock_v6.local_addr().unwrap().port();
        let res_v6 = find_udp_listener_pid(port_v6, Some(my_pid));
        assert!(res_v6.available);
        assert_eq!(res_v6.pid, Some(my_pid));
        drop(sock_v6);
    }
}

#[test]
fn tcp_listener_lookup_detects_bound_port() {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind ipv4 tcp");
    let port = listener.local_addr().unwrap().port();
    assert!(is_tcp_port_listening(port));
    drop(listener);
    assert!(!is_tcp_port_listening(port));
}

#[test]
fn ip_table_retry_cap_prevents_infinite_loop_and_bounds_buffer_growth() {
    const ERR_INSUFFICIENT_BUFFER: u32 = 122;
    const STATUS_NO_ERROR: u32 = 0;
    const ERR_ACCESS_DENIED: u32 = 5;

    // 1. Infinite ERROR_INSUFFICIENT_BUFFER must terminate after max_retries attempts.
    let mut calls: u32 = 0;
    let res = fetch_growing_buffer_bounded(3, 64, 32, 4096, |buf_opt, size| {
        calls += 1;
        *size = buf_opt.map_or(64, |b| u32::try_from(b.len()).unwrap() + 64);
        ERR_INSUFFICIENT_BUFFER
    });
    assert!(res.is_none());
    // 1 initial sizing probe + 3 retry attempts = 4 total calls.
    assert_eq!(calls, 4);

    // 2. Buffer request exceeding max_buf_size must abort safely without huge allocation.
    let oom_guard = fetch_growing_buffer_bounded(4, 64, 32, 256, |_buf_opt, size| {
        *size = 1024;
        ERR_INSUFFICIENT_BUFFER
    });
    assert!(oom_guard.is_none());

    // 3. Zero retries must make zero calls and return None.
    let mut zero_calls: u32 = 0;
    assert!(fetch_growing_buffer_bounded(0, 64, 32, 4096, |_b, _s| {
        zero_calls += 1;
        STATUS_NO_ERROR
    })
    .is_none());
    assert_eq!(zero_calls, 0);

    // 4. Non-buffer Win32 error aborts immediately on first fill call.
    let mut err_calls: u32 = 0;
    assert!(
        fetch_growing_buffer_bounded(4, 64, 32, 4096, |buf_opt, size| {
            err_calls += 1;
            if buf_opt.is_none() {
                *size = 64;
                ERR_INSUFFICIENT_BUFFER
            } else {
                ERR_ACCESS_DENIED
            }
        })
        .is_none()
    );
    assert_eq!(err_calls, 2);

    // 5. Growth succeeds when a subsequent attempt returns NO_ERROR.
    let mut grow_calls: u32 = 0;
    let ok_buf = fetch_growing_buffer_bounded(4, 64, 32, 4096, |buf_opt, size| {
        grow_calls += 1;
        if buf_opt.is_none() {
            *size = 64;
            return ERR_INSUFFICIENT_BUFFER;
        }
        if grow_calls == 2 {
            *size = 200;
            return ERR_INSUFFICIENT_BUFFER;
        }
        STATUS_NO_ERROR
    })
    .expect("should succeed on retry #2");
    assert_eq!(grow_calls, 3);
    assert!(ok_buf.len() >= 232);
}

#[test]
fn ip_table_row_count_clamps_declared_count_and_rejects_short_buffers() {
    assert_eq!(bounded_ip_table_row_count(&[], 16), None);
    assert_eq!(bounded_ip_table_row_count(&[1, 0, 0], 16), None);
    assert_eq!(bounded_ip_table_row_count(&[1, 0, 0, 0, 0, 0], 0), None);

    // Header declares u32::MAX entries, but buffer only fits 2 rows of 12 bytes after 4-byte header.
    let mut buf: Vec<u8> = vec![0u8; 4 + 2 * 12 + 5];
    buf[0..4].copy_from_slice(&u32::MAX.to_le_bytes());
    assert_eq!(bounded_ip_table_row_count(&buf, 12), Some(2));
}
