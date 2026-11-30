use std::sync::{Arc, Mutex as StdMutex};

use dh_gadget_injector::log_channel::start_log_server;
use dh_gadget_injector::{InitHandshakeOutcome, InjectorEvent, LogLevel};
use tokio::io::AsyncWriteExt;
use tokio::net::TcpStream;

#[tokio::test]
async fn log_channel_validates_nonce_and_streams_events() {
    let events: Arc<StdMutex<Vec<InjectorEvent>>> = Arc::new(StdMutex::new(Vec::new()));
    let events_clone = Arc::clone(&events);

    let (server, init_rx) = start_log_server(Some(Arc::new(move |ev| {
        events_clone.lock().unwrap().push(ev);
    })))
    .await
    .expect("start_log_server");

    let port = server.port();
    let nonce = server.session_nonce().to_string();
    assert_eq!(nonce.len(), 32);

    // Unauthorized client with wrong nonce must be ignored
    {
        let mut bad = TcpStream::connect(("127.0.0.1", port)).await.unwrap();
        bad.write_all(b"{\"n\":\"deadbeef\",\"t\":\"INIT_OK\"}\n")
            .await
            .unwrap();
        let _ = bad.shutdown().await;
    }

    // Authorized client streams MOD_OK, LOG, INIT_OK
    let mut client = TcpStream::connect(("127.0.0.1", port)).await.unwrap();
    let payload = format!(
        concat!(
            "{{\"n\":\"{n}\",\"t\":\"MOD_OK\",\"f\":\"console.js\"}}\n",
            "{{\"n\":\"{n}\",\"t\":\"LOG\",\"l\":\"WARN\",\"f\":\"network.js\",\"m\":\"日本語ログ\"}}\n",
            "{{\"n\":\"{n}\",\"t\":\"INIT_OK\"}}\n"
        ),
        n = nonce
    );
    client.write_all(payload.as_bytes()).await.unwrap();

    let outcome = tokio::time::timeout(std::time::Duration::from_secs(3), init_rx)
        .await
        .expect("init handshake timeout")
        .expect("init channel closed");
    assert_eq!(outcome, InitHandshakeOutcome::Ok);

    let captured = events.lock().unwrap().clone();
    assert!(captured.iter().any(|e| matches!(
        e,
        InjectorEvent::ModLoaded { file_name } if file_name == "console.js"
    )));
    assert!(captured.iter().any(|e| matches!(
        e,
        InjectorEvent::Log { level: LogLevel::Warn, file_name, message }
            if file_name == "network.js" && message == "日本語ログ"
    )));
    assert!(captured.iter().any(|e| matches!(e, InjectorEvent::InitOk)));

    drop(client);
    server.shutdown().await;
}

#[tokio::test]
async fn log_channel_propagates_init_err() {
    let (server, init_rx) = start_log_server(None).await.unwrap();
    let mut client = TcpStream::connect(("127.0.0.1", server.port()))
        .await
        .unwrap();
    let line = format!(
        "{{\"n\":\"{}\",\"t\":\"INIT_ERR\",\"f\":\"broken.js\",\"m\":\"ReferenceError\"}}\n",
        server.session_nonce()
    );
    client.write_all(line.as_bytes()).await.unwrap();

    let outcome = tokio::time::timeout(std::time::Duration::from_secs(3), init_rx)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        outcome,
        InitHandshakeOutcome::Error {
            file_name: "broken.js".to_string(),
            message: "ReferenceError".to_string(),
        }
    );

    server.shutdown().await;
}

#[tokio::test]
async fn log_channel_handles_malformed_utf8_overlong_lines_and_case_insensitive_levels() {
    let events: Arc<StdMutex<Vec<InjectorEvent>>> = Arc::new(StdMutex::new(Vec::new()));
    let events_clone = Arc::clone(&events);

    let (server, init_rx) = start_log_server(Some(Arc::new(move |ev| {
        events_clone.lock().unwrap().push(ev);
    })))
    .await
    .expect("start_log_server");

    let port = server.port();
    let nonce = server.session_nonce().to_string();

    // Unauthenticated client sending >1 MiB without newline must be dropped cleanly without OOM.
    {
        let mut flood = TcpStream::connect(("127.0.0.1", port)).await.unwrap();
        let big_chunk = vec![b'A'; 1024 * 1024 + 4096];
        let _ = flood.write_all(&big_chunk).await;
    }

    // Authenticated client sends valid packet, then invalid UTF-8, malformed JSON, and Warning level.
    let mut client = TcpStream::connect(("127.0.0.1", port)).await.unwrap();
    let first_line = format!("{{\"n\":\"{nonce}\",\"t\":\"MOD_OK\",\"f\":\"a.js\"}}\n");
    client.write_all(first_line.as_bytes()).await.unwrap();
    // Invalid UTF-8 line + malformed JSON line must not terminate the authenticated channel.
    client.write_all(&[0xFF, 0xFE, b'\n']).await.unwrap();
    client.write_all(b"not-valid-json\n").await.unwrap();
    let rest = format!(
        concat!(
            "{{\"n\":\"{n}\",\"t\":\"LOG\",\"l\":\"Warning\",\"f\":\"b.js\",\"m\":\"recovered\"}}\n",
            "{{\"n\":\"{n}\",\"t\":\"INIT_OK\"}}\n"
        ),
        n = nonce
    );
    client.write_all(rest.as_bytes()).await.unwrap();

    let outcome = tokio::time::timeout(std::time::Duration::from_secs(3), init_rx)
        .await
        .expect("init handshake timeout")
        .expect("init channel closed");
    assert_eq!(outcome, InitHandshakeOutcome::Ok);

    let captured = events.lock().unwrap().clone();
    assert!(captured.iter().any(|e| matches!(
        e,
        InjectorEvent::Log { level: LogLevel::Warn, file_name, message }
            if file_name == "b.js" && message == "recovered"
    )));

    // Keep client open while shutting down to verify shutdown aborts active client tasks promptly.
    tokio::time::timeout(std::time::Duration::from_secs(2), server.shutdown())
        .await
        .expect("log server shutdown must not hang with open client");
    drop(client);
}

#[tokio::test]
async fn log_channel_skips_oversized_authenticated_line_and_disconnects_unbounded_flood() {
    let events: Arc<StdMutex<Vec<InjectorEvent>>> = Arc::new(StdMutex::new(Vec::new()));
    let events_clone = Arc::clone(&events);

    let (server, init_rx) = start_log_server(Some(Arc::new(move |ev| {
        events_clone.lock().unwrap().push(ev);
    })))
    .await
    .expect("start_log_server");

    let port = server.port();
    let nonce = server.session_nonce().to_string();

    // 1. Authenticated client sends an oversized (>1 MiB) newline-terminated line, then recovers cleanly.
    let mut client = TcpStream::connect(("127.0.0.1", port)).await.unwrap();
    let auth_line = format!("{{\"n\":\"{nonce}\",\"t\":\"MOD_OK\",\"f\":\"ok.js\"}}\n");
    client.write_all(auth_line.as_bytes()).await.unwrap();

    let mut oversized_line: Vec<u8> = vec![b'X'; 1024 * 1024 + 8192];
    oversized_line.push(b'\n');
    client.write_all(&oversized_line).await.unwrap();

    let after_oversized = format!(
        concat!(
            "{{\"n\":\"{n}\",\"t\":\"LOG\",\"l\":\"INFO\",\"f\":\"ok.js\",\"m\":\"after_big_line\"}}\n",
            "{{\"n\":\"{n}\",\"t\":\"INIT_OK\"}}\n"
        ),
        n = nonce
    );
    client.write_all(after_oversized.as_bytes()).await.unwrap();

    let outcome = tokio::time::timeout(std::time::Duration::from_secs(3), init_rx)
        .await
        .expect("init handshake timeout after oversized line")
        .expect("init channel closed");
    assert_eq!(outcome, InitHandshakeOutcome::Ok);

    assert!(events.lock().unwrap().iter().any(|e| matches!(
        e,
        InjectorEvent::Log { message, .. } if message == "after_big_line"
    )));

    // 2. Authenticated client sending >5 MiB WITHOUT newline must be disconnected cleanly (ChannelClosed).
    let flood_chunk: Vec<u8> = vec![b'Z'; 512 * 1024];
    for _ in 0..12 {
        if client.write_all(&flood_chunk).await.is_err() {
            break;
        }
    }
    let deadline = tokio::time::Instant::now() + std::time::Duration::from_secs(3);
    let mut closed_seen = false;
    while tokio::time::Instant::now() < deadline {
        if events
            .lock()
            .unwrap()
            .iter()
            .any(|e| matches!(e, InjectorEvent::ChannelClosed))
        {
            closed_seen = true;
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
    assert!(
        closed_seen,
        "server must disconnect runaway authenticated client exceeding discard budget"
    );

    drop(client);
    server.shutdown().await;
}
