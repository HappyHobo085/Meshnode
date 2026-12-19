# mesh-hlc: code reference

The source comments of this area, moved here when comments were removed from the code
(2026-12-13). Each entry names the declaration or line the comment was attached to.

## `crates/mesh-hlc/src/lib.rs`

**Module**

Hybrid logical clock: 48-bit Unix milliseconds | 16-bit logical counter.

**`pub const MAX_SKEW_MS: u64 = 300_000;`**

Maximum tolerated remote-ahead-of-wall skew (5 minutes).

**`pub struct Hlc(u64);`**

48-bit Unix milliseconds | 16-bit logical counter, totally ordered as a `u64`.

`impl Hlc` › **`pub fn new(ms: u64, counter: u16) -> Hlc`**

Panics if `ms >= 2^48`.

**`pub trait WallClock: Send + Sync`**

Source of wall-clock milliseconds.

**`pub struct SystemClock;`**

Wall clock backed by the system time.

**`pub struct ManualClock(Arc<AtomicU64>);`**

Settable clock for tests; clones share the same time.

**`pub struct Skew`**

Returned by [`Clock::observe`] when the remote timestamp is too far ahead.

**`fn next(ms: u64, prev: Option<u16>) -> Hlc`**

Build the next timestamp at `ms`, where `prev` is the highest counter already
used at that `ms` (if any). Overflow carries into `ms`.

`impl<W: WallClock> Clock<W>` › **`pub fn new(wall: W, floor: Hlc) -> Self`**

`floor` is the highest HLC already persisted; the clock never goes below it.

`impl<W: WallClock> Clock<W>` › **`pub fn tick(&mut self) -> Hlc`**

Local event.

`impl<W: WallClock> Clock<W>` › **`pub fn observe(&mut self, remote: Hlc) -> Result<Hlc, Skew>`**

Receive event. Errs (without advancing) if `remote` is more than
[`MAX_SKEW_MS`] ahead of the wall clock.
