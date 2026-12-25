//! Process-wide accounting for the desktop RAM streaming buffer.
//!
//! Every allocation that is part of the streaming pipeline (torrent piece
//! pages, per-session picker/in-flight arena reservations and HLS MPEG-TS
//! segments) is charged to this single ledger. The hard cap is 1536 MiB.
use std::sync::{
    atomic::{AtomicUsize, Ordering},
    LazyLock,
};

pub const MIB: usize = 1024 * 1024;
pub const HARD_LIMIT_BYTES: usize = 1536 * MIB;
pub const MIN_USER_LIMIT_BYTES: usize = 16 * MIB;
/// Kept unallocated so a fully loaded cache never starves small bookkeeping.
pub const HEADROOM_BYTES: usize = 32 * MIB;
/// Worst-case FX-Torrent piece picker / in-flight block arena per session.
pub const ARENA_PER_SESSION: usize = 32 * MIB;

struct Budget {
    used: AtomicUsize,
    peak: AtomicUsize,
    limit: AtomicUsize,
}

impl Budget {
    fn new() -> Self {
        Self {
            used: AtomicUsize::new(0),
            peak: AtomicUsize::new(0),
            limit: AtomicUsize::new(HARD_LIMIT_BYTES),
        }
    }

    fn limit(&self) -> usize {
        self.limit.load(Ordering::Acquire)
    }

    fn alloc_limit(&self) -> usize {
        let limit = self.limit();
        limit.saturating_sub(headroom_reserve(limit))
    }

    fn used(&self) -> usize {
        self.used.load(Ordering::Acquire)
    }

    fn peak(&self) -> usize {
        self.peak.load(Ordering::Acquire)
    }

    fn try_reserve(&self, bytes: usize) -> bool {
        if bytes == 0 {
            return true;
        }
        let alloc_limit = self.alloc_limit();
        let mut current = self.used.load(Ordering::Acquire);
        loop {
            let Some(next) = current.checked_add(bytes) else {
                return false;
            };
            if next > alloc_limit {
                return false;
            }
            match self.used.compare_exchange_weak(
                current,
                next,
                Ordering::AcqRel,
                Ordering::Acquire,
            ) {
                Ok(_) => {
                    let mut peak = self.peak.load(Ordering::Relaxed);
                    while next > peak {
                        match self.peak.compare_exchange_weak(
                            peak,
                            next,
                            Ordering::Relaxed,
                            Ordering::Relaxed,
                        ) {
                            Ok(_) => break,
                            Err(actual) => peak = actual,
                        }
                    }
                    return true;
                }
                Err(actual) => current = actual,
            }
        }
    }

    fn release(&self, bytes: usize) {
        if bytes == 0 {
            return;
        }
        let mut current = self.used.load(Ordering::Acquire);
        loop {
            let next = current.saturating_sub(bytes);
            match self.used.compare_exchange_weak(
                current,
                next,
                Ordering::AcqRel,
                Ordering::Acquire,
            ) {
                Ok(_) => return,
                Err(actual) => current = actual,
            }
        }
    }

    fn set_limit(&self, bytes: usize) {
        self.limit
            .store(bytes.clamp(MIN_USER_LIMIT_BYTES, HARD_LIMIT_BYTES), Ordering::Release);
    }
}

static GLOBAL: LazyLock<Budget> = LazyLock::new(Budget::new);

/// Headroom scales down for small user limits so a 16 MiB limit still allows
/// real buffering instead of leaving zero allocatable bytes.
pub fn headroom_reserve(limit: usize) -> usize {
    HEADROOM_BYTES.min(limit / 8)
}

/// Per-session picker/in-flight arena charge. Bounded by a quarter of the
/// current user limit so small 16-64 MiB limits remain usable.
pub fn arena_bytes(limit: usize) -> usize {
    ARENA_PER_SESSION.min(limit / 8)
}

pub fn limit_bytes() -> usize {
    GLOBAL.limit()
}

pub fn effective_headroom_bytes() -> usize {
    headroom_reserve(GLOBAL.limit())
}

pub fn session_arena_bytes() -> usize {
    arena_bytes(GLOBAL.limit())
}

pub const HLS_SLOTS: usize = 4;
pub const HLS_MAX_SEGMENT_BYTES: usize = 16 * MIB;

/// MPEG-TS segment slot size, scaled down for small user limits so HLS can
/// still run within a 16-64 MiB shared buffer.
pub fn hls_segment_bytes(limit: usize) -> usize {
    (limit / 12).clamp(MIB, HLS_MAX_SEGMENT_BYTES)
}

pub fn hls_limit_bytes() -> usize {
    hls_segment_bytes(GLOBAL.limit()).saturating_mul(HLS_SLOTS)
}

/// Bytes that may be allocated while preserving the headroom reserve.
pub fn alloc_limit_bytes() -> usize {
    GLOBAL.alloc_limit()
}

pub fn used_bytes() -> usize {
    GLOBAL.used()
}

pub fn peak_bytes() -> usize {
    GLOBAL.peak()
}

/// Test helper: starts a new peak-measurement window at the current usage.
#[cfg(test)]
pub fn reset_peak() {
    GLOBAL.peak.store(GLOBAL.used(), Ordering::Release);
}

pub fn headroom_bytes() -> usize {
    GLOBAL.limit().saturating_sub(GLOBAL.used())
}

pub fn try_reserve(bytes: usize) -> bool {
    GLOBAL.try_reserve(bytes)
}

pub fn release(bytes: usize) {
    GLOBAL.release(bytes)
}

/// Applies the user setting, clamped to the agreed hard cap.
pub fn set_limit_bytes(bytes: usize) -> usize {
    GLOBAL.set_limit(bytes);
    GLOBAL.limit()
}

pub fn clamp_user_mib(mib: u32) -> u32 {
    let min = (MIN_USER_LIMIT_BYTES / MIB) as u32;
    let max = (HARD_LIMIT_BYTES / MIB) as u32;
    mib.clamp(min, max)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ledger_never_exceeds_allocation_limit_and_releases_cleanly() {
        let budget = Budget::new();
        let alloc = budget.alloc_limit();
        assert_eq!(alloc, HARD_LIMIT_BYTES - HEADROOM_BYTES);
        assert!(budget.try_reserve(alloc));
        assert!(!budget.try_reserve(1));
        assert_eq!(budget.peak(), alloc);
        budget.release(alloc);
        assert_eq!(budget.used(), 0);
        assert!(budget.try_reserve(alloc));
        assert_eq!(budget.limit() - budget.used(), HEADROOM_BYTES);
    }

    #[test]
    fn user_limit_is_clamped_to_agreed_cap() {
        let budget = Budget::new();
        budget.set_limit(HARD_LIMIT_BYTES * 4);
        assert_eq!(budget.limit(), HARD_LIMIT_BYTES);
        budget.set_limit(1);
        assert_eq!(budget.limit(), MIN_USER_LIMIT_BYTES);
        assert_eq!(clamp_user_mib(0), 16);
        assert_eq!(clamp_user_mib(4096), 1536);
    }

    #[test]
    fn small_limits_keep_allocatable_space_and_bounded_arena() {
        let budget = Budget::new();
        budget.set_limit(16 * MIB);
        assert_eq!(budget.alloc_limit(), 14 * MIB);
        assert_eq!(arena_bytes(budget.limit()), 2 * MIB);
        assert!(budget.try_reserve(14 * MIB));
        assert!(!budget.try_reserve(1));
        budget.set_limit(64 * MIB);
        assert_eq!(budget.alloc_limit(), 56 * MIB);
        assert_eq!(arena_bytes(budget.limit()), 8 * MIB);
        budget.set_limit(HARD_LIMIT_BYTES);
        assert_eq!(budget.alloc_limit(), HARD_LIMIT_BYTES - HEADROOM_BYTES);
        assert_eq!(arena_bytes(budget.limit()), ARENA_PER_SESSION);
    }
}


