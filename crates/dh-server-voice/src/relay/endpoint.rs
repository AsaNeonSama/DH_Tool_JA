//! Endpoint address conversion, UID validation, and fixed-point token-bucket rate limiters.

use crate::consts::patch::{
    ADDR_FAMILY_INET, ADDR_FAMILY_INET6, SOCKADDR_IN6_LEN, SOCKADDR_IN_LEN,
};
use crate::consts::relay::{
    IPV4_MAPPED_V6_PREFIX, MAX_SERVER_UID_LEN, TOKEN_MILLI_SCALE, UID_ASCII_MAX, UID_ASCII_MIN,
};
use crate::structs::relay::{PeerEndpoint, PeerKey, TokenBucket};

impl TokenBucket {
    /// Creates a full token bucket initialized at `now_ms` with `burst` tokens.
    #[must_use]
    pub const fn new_full(burst: u64, now_ms: u64) -> Self {
        Self {
            tokens_milli: burst.saturating_mul(TOKEN_MILLI_SCALE),
            last_refill_ms: now_ms,
        }
    }

    /// Refills the bucket up to `burst` tokens at `rate_per_sec` and attempts to consume `cost` tokens.
    ///
    /// Uses integer millitokens (`1 token = 1000 millitokens`), so `elapsed_ms * rate_per_sec`
    /// equals exact millitokens earned without floating-point drift.
    pub fn try_consume(&mut self, cost: u64, now_ms: u64, rate_per_sec: u64, burst: u64) -> bool {
        let elapsed_ms: u64 = now_ms.saturating_sub(self.last_refill_ms);
        let max_milli: u64 = burst.saturating_mul(TOKEN_MILLI_SCALE);
        let earned_milli: u64 = elapsed_ms.saturating_mul(rate_per_sec);
        self.tokens_milli = self
            .tokens_milli
            .saturating_add(earned_milli)
            .min(max_milli);
        if now_ms > self.last_refill_ms {
            self.last_refill_ms = now_ms;
        }

        let cost_milli: u64 = cost.saturating_mul(TOKEN_MILLI_SCALE);
        if self.tokens_milli >= cost_milli {
            self.tokens_milli -= cost_milli;
            true
        } else {
            false
        }
    }
}

/// Validates a `Hello` peer UID against strict server-side rules:
/// non-empty, `<= 128` bytes, printable non-whitespace ASCII (`0x21..=0x7E`) only.
#[must_use]
pub fn is_valid_server_uid(uid: &str) -> bool {
    !uid.is_empty()
        && uid.len() <= MAX_SERVER_UID_LEN
        && uid
            .bytes()
            .all(|byte: u8| (UID_ASCII_MIN..=UID_ASCII_MAX).contains(&byte))
}

impl PeerEndpoint {
    /// Computes the canonical [`PeerKey`] for authorization and peer-table lookups.
    ///
    /// Unifies IPv4 (`AF_INET`) with dual-stack IPv4-mapped IPv6 (`::ffff:a.b.c.d`) and ignores
    /// transient IPv6 `flowinfo` labels while leaving the wire [`PeerEndpoint`] untouched for `sendto`.
    #[must_use]
    pub fn canonical_key(self) -> PeerKey {
        match self {
            Self::V4 { addr, port } => PeerKey::V4 { addr, port },
            Self::V6 {
                addr,
                port,
                flowinfo: _,
                scope_id,
            } => {
                if addr[..12] == IPV4_MAPPED_V6_PREFIX {
                    PeerKey::V4 {
                        addr: [addr[12], addr[13], addr[14], addr[15]],
                        port,
                    }
                } else {
                    PeerKey::V6 {
                        addr,
                        port,
                        scope_id,
                    }
                }
            }
        }
    }
    /// Parses a normalized [`PeerEndpoint`] from a raw `WinSock` `SOCKADDR_STORAGE` byte slice.
    ///
    /// Supports both IPv4 (`AF_INET`, 16 bytes) and IPv6 (`AF_INET6`, 28 bytes).
    #[must_use]
    pub fn from_sockaddr_bytes(bytes: &[u8]) -> Option<Self> {
        let family_bytes: [u8; 2] = bytes.get(0..2)?.try_into().ok()?;
        let family: u16 = u16::from_ne_bytes(family_bytes);
        if family == ADDR_FAMILY_INET {
            let min_len: usize = usize::try_from(SOCKADDR_IN_LEN).ok()?;
            if bytes.len() < min_len {
                return None;
            }
            let port_bytes: [u8; 2] = bytes.get(2..4)?.try_into().ok()?;
            let port: u16 = u16::from_be_bytes(port_bytes);
            if port == 0 {
                return None;
            }
            let addr: [u8; 4] = bytes.get(4..8)?.try_into().ok()?;
            Some(Self::V4 { addr, port })
        } else if family == ADDR_FAMILY_INET6 {
            let min_len: usize = usize::try_from(SOCKADDR_IN6_LEN).ok()?;
            if bytes.len() < min_len {
                return None;
            }
            let port_bytes: [u8; 2] = bytes.get(2..4)?.try_into().ok()?;
            let port: u16 = u16::from_be_bytes(port_bytes);
            if port == 0 {
                return None;
            }
            let flowinfo: [u8; 4] = bytes.get(4..8)?.try_into().ok()?;
            let addr: [u8; 16] = bytes.get(8..24)?.try_into().ok()?;
            let scope_id: [u8; 4] = bytes.get(24..28)?.try_into().ok()?;
            Some(Self::V6 {
                addr,
                port,
                flowinfo,
                scope_id,
            })
        } else {
            None
        }
    }

    /// Serializes this endpoint into an exact `WinSock` `SOCKADDR_IN` (16B) or `SOCKADDR_IN6` (28B)
    /// byte buffer and returns `(buffer, addr_len)`.
    #[must_use]
    pub fn to_sockaddr_bytes(self) -> ([u8; 28], i32) {
        let mut raw: [u8; 28] = [0u8; 28];
        match self {
            Self::V4 { addr, port } => {
                raw[0..2].copy_from_slice(&ADDR_FAMILY_INET.to_ne_bytes());
                raw[2..4].copy_from_slice(&port.to_be_bytes());
                raw[4..8].copy_from_slice(&addr);
                (raw, SOCKADDR_IN_LEN)
            }
            Self::V6 {
                addr,
                port,
                flowinfo,
                scope_id,
            } => {
                raw[0..2].copy_from_slice(&ADDR_FAMILY_INET6.to_ne_bytes());
                raw[2..4].copy_from_slice(&port.to_be_bytes());
                raw[4..8].copy_from_slice(&flowinfo);
                raw[8..24].copy_from_slice(&addr);
                raw[24..28].copy_from_slice(&scope_id);
                (raw, SOCKADDR_IN6_LEN)
            }
        }
    }
}
