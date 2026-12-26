use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};

use crate::consts::spirit_vision::SUMMONED_RAT_CACHE_CAP;

/// Classification of a `BP_Prey_Rat_C` actor's Thrall summon provenance on the client.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RatSummonOrigin {
    /// No Thrall `Summoner` observed (wild map rat, console-spawned rat, or non-Thrall summoner).
    WildOrUnknown,
    /// `ADH_AnimalCharacter::Summoner (+0x9D8)` currently points to a live Thrall `ADH_PlayerState`.
    LiveThrallSummoner,
    /// `Summoner` is currently absent/cleared (e.g. summoner disconnected), but the unique
    /// `(InternalIndex, SerialNumber)` token was previously verified as Thrall-summoned.
    CachedThrallSummoner,
}

/// Lock-free fixed-size ring buffer storing packed `(InternalIndex, SerialNumber)` tokens of
/// `BP_Prey_Rat_C` actors previously verified as Thrall-summoned (`Summoner->bIsThrall != 0`).
///
/// Keeps already-verified bomb rats highlighted in friendly blue even if the summoning Thrall
/// disconnects mid-swarm and UE4 clears `ADH_AnimalCharacter::Summoner (+0x9D8)`. Because UE4
/// assigns a monotonically unique `SerialNumber` inside `FUObjectItem (+0x10)` on weak-pointer
/// creation, recycled `InternalIndex` slots never falsely match an evicted rat.
pub struct SummonedRatCache {
    /// Ring slots holding `0` (empty) or `(serial_number << 32) | internal_index`.
    slots: [AtomicU64; SUMMONED_RAT_CACHE_CAP],
    /// Monotonic write cursor masked by `SUMMONED_RAT_CACHE_CAP - 1`.
    next_slot: AtomicUsize,
}

impl SummonedRatCache {
    /// Creates an empty [`SummonedRatCache`].
    #[must_use]
    pub const fn new() -> Self {
        Self {
            slots: [const { AtomicU64::new(0) }; SUMMONED_RAT_CACHE_CAP],
            next_slot: AtomicUsize::new(0),
        }
    }

    /// Inserts a non-zero packed identity token if not already present.
    pub fn record(&self, token: u64) {
        if token == 0 || self.contains(token) {
            return;
        }
        let cursor: usize = self.next_slot.fetch_add(1, Ordering::Relaxed);
        let slot_idx: usize = cursor & (SUMMONED_RAT_CACHE_CAP - 1);
        self.slots[slot_idx].store(token, Ordering::Release);
    }

    /// Returns `true` when `token` is non-zero and currently stored in the ring buffer.
    #[must_use]
    pub fn contains(&self, token: u64) -> bool {
        if token == 0 {
            return false;
        }
        let mut idx: usize = 0;
        while idx < SUMMONED_RAT_CACHE_CAP {
            if self.slots[idx].load(Ordering::Acquire) == token {
                return true;
            }
            idx += 1;
        }
        false
    }

    /// Resets every slot to empty (`0`).
    pub fn clear(&self) {
        let mut idx: usize = 0;
        while idx < SUMMONED_RAT_CACHE_CAP {
            self.slots[idx].store(0, Ordering::Release);
            idx += 1;
        }
        self.next_slot.store(0, Ordering::Release);
    }
}

impl Default for SummonedRatCache {
    fn default() -> Self {
        Self::new()
    }
}
