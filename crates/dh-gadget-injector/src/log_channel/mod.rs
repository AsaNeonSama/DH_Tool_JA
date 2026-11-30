//! Authenticated `127.0.0.1:0` loopback NDJSON log and initialization handshake TCP server.

mod client;

use std::fmt::Write as _;
use std::net::SocketAddr;
use std::sync::Arc;

use rand::rngs::{SysError, SysRng};
use rand::TryRng;
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::{oneshot, Mutex, OwnedSemaphorePermit, Semaphore};
use tokio::task::{JoinHandle, JoinSet};

use crate::consts::log_channel::{MAX_CONCURRENT_LOG_CLIENTS, SESSION_NONCE_BYTES};
use crate::error::{InjectorError, Result};
pub use crate::structs::log_channel::{InitHandshakeOutcome, LogServerHandle};
use crate::EventCallback;
use client::handle_log_client;

impl LogServerHandle {
    /// Returns the ephemeral localhost TCP port bound by this log server.
    #[must_use]
    pub fn port(&self) -> u16 {
        self.port
    }

    /// Returns the 32-character hex session nonce required on incoming NDJSON packets.
    #[must_use]
    pub fn session_nonce(&self) -> &str {
        &self.session_nonce
    }

    /// Gracefully stops the accept loop and aborts all active background reader tasks.
    pub async fn shutdown(mut self) {
        if let Some(tx) = self.shutdown_tx.take() {
            let _ = tx.send(());
        }
        if let Some(handle) = self.task.take() {
            let _ = handle.await;
        }
    }
}

impl Drop for LogServerHandle {
    /// Signals shutdown and aborts the background accept-loop task if still active.
    fn drop(&mut self) {
        if let Some(tx) = self.shutdown_tx.take() {
            let _ = tx.send(());
        }
        if let Some(handle) = self.task.take() {
            handle.abort();
        }
    }
}

/// Generates a 128-bit OS-CSPRNG session nonce encoded as lowercase hex.
fn generate_session_nonce() -> Result<String> {
    let mut bytes: [u8; SESSION_NONCE_BYTES] = [0u8; SESSION_NONCE_BYTES];
    SysRng.try_fill_bytes(&mut bytes).map_err(|e: SysError| {
        InjectorError::Inject(format!("OS CSPRNG failed to generate nonce: {e}"))
    })?;
    let mut hex: String = String::with_capacity(SESSION_NONCE_BYTES * 2);
    for b in bytes {
        let _ = write!(&mut hex, "{b:02x}");
    }
    Ok(hex)
}

/// Binds an ephemeral `127.0.0.1:0` NDJSON listener authenticated by a 128-bit
/// random `session_nonce`.
///
/// Returns the running [`LogServerHandle`] plus a oneshot receiver that resolves
/// when `INIT_OK` or `INIT_ERR` is received from the injected Gadget script.
pub async fn start_log_server(
    on_event: Option<EventCallback>,
) -> Result<(LogServerHandle, oneshot::Receiver<InitHandshakeOutcome>)> {
    let listener: TcpListener = TcpListener::bind("127.0.0.1:0").await?;
    let port: u16 = listener.local_addr()?.port();
    let session_nonce: String = generate_session_nonce()?;

    let (init_tx, init_rx): (
        oneshot::Sender<InitHandshakeOutcome>,
        oneshot::Receiver<InitHandshakeOutcome>,
    ) = oneshot::channel::<InitHandshakeOutcome>();
    let (shutdown_tx, mut shutdown_rx): (oneshot::Sender<()>, oneshot::Receiver<()>) =
        oneshot::channel::<()>();

    let shared_init_tx: Arc<Mutex<Option<oneshot::Sender<InitHandshakeOutcome>>>> =
        Arc::new(Mutex::new(Some(init_tx)));
    let expected_nonce: String = session_nonce.clone();
    // Semaphore caps simultaneous loopback connections to bound memory/task usage.
    let client_limit: Arc<Semaphore> = Arc::new(Semaphore::new(MAX_CONCURRENT_LOG_CLIENTS));

    let task: JoinHandle<()> = tokio::spawn(async move {
        let mut client_tasks: JoinSet<()> = JoinSet::new();
        loop {
            tokio::select! {
                _ = &mut shutdown_rx => {
                    break;
                }
                _ = client_tasks.join_next(), if !client_tasks.is_empty() => {}
                accept_res = listener.accept() => {
                    let Ok((stream, _addr)): std::io::Result<(TcpStream, SocketAddr)> = accept_res else {
                        break;
                    };
                    let Ok(permit): std::result::Result<OwnedSemaphorePermit, tokio::sync::TryAcquireError> =
                        Arc::clone(&client_limit).try_acquire_owned()
                    else {
                        drop(stream);
                        continue;
                    };
                    let nonce: String = expected_nonce.clone();
                    let cb: Option<EventCallback> = on_event.clone();
                    let init_tx_slot: Arc<Mutex<Option<oneshot::Sender<InitHandshakeOutcome>>>> =
                        Arc::clone(&shared_init_tx);

                    let _: tokio::task::AbortHandle = client_tasks.spawn(handle_log_client(
                        stream,
                        nonce,
                        cb,
                        init_tx_slot,
                        permit,
                    ));
                }
            }
        }
        client_tasks.abort_all();
        while client_tasks.join_next().await.is_some() {}
    });

    Ok((
        LogServerHandle {
            port,
            session_nonce,
            shutdown_tx: Some(shutdown_tx),
            task: Some(task),
        },
        init_rx,
    ))
}
