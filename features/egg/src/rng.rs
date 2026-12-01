//! The pin board, lodger, game and sounds share a random stream. A sound draws its
//! values when requested so playback timing cannot affect the next draw. The default
//! stream uses xorshift64*; `--egg-seed <n>` selects xorshift32 for reproducible runs.

use std::cell::Cell;

/// The stream's state: a copy of it replays what the stream would draw next.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Fork {
    Unseeded,
    X64(u64),
    X32(u32),
}

impl Fork {
    /// A number in [0, 1).
    // Unbounded PRNG draw returning f64 directly, not a fallible Iterator::next.
    #[allow(clippy::should_implement_trait)]
    pub fn next(&mut self) -> f64 {
        match self {
            Fork::X32(s) => {
                let mut x = *s;
                x ^= x << 13;
                x ^= x >> 17;
                x ^= x << 5;
                *s = if x == 0 { 1 } else { x };
                f64::from(x) / 4_294_967_296.0
            }
            Fork::X64(s) => {
                *s ^= *s >> 12;
                *s ^= *s << 25;
                *s ^= *s >> 27;
                (s.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 11) as f64 / (1u64 << 53) as f64
            }
            Fork::Unseeded => {
                *self = Fork::X64(1);
                self.next()
            }
        }
    }
}

thread_local! {
    static STREAM: Cell<Fork> = const { Cell::new(Fork::Unseeded) };
    /// Numbers drawn so far, for `--egg-trace`.
    static DRAWN: Cell<u64> = const { Cell::new(0) };
}

/// Number of draws recorded by the frame trace.
pub fn drawn() -> u64 {
    DRAWN.with(Cell::get)
}

/// A handle on the egg's stream: every handle draws from the same one.
#[derive(Clone, Copy, Debug)]
pub struct Rng(());

impl Rng {
    /// The stream, seeded from `seed` the first time (later wakes keep drawing where it was).
    pub fn new(seed: u64) -> Rng {
        STREAM.with(|s| {
            if s.get() == Fork::Unseeded {
                let proof = crate::arg("--egg-seed").and_then(|v| v.parse::<u32>().ok());
                s.set(proof.map_or(Fork::X64(seed | 1), Fork::X32));
            }
        });
        Rng(())
    }

    /// A handle on the stream as it is (seeded or not).
    pub fn shared() -> Rng {
        Rng(())
    }

    /// A number in [0, 1).
    // Unbounded PRNG draw returning f64 directly, not a fallible Iterator::next.
    #[allow(clippy::should_implement_trait)]
    pub fn next(&mut self) -> f64 {
        STREAM.with(|s| {
            let mut f = s.get();
            let v = f.next();
            s.set(f);
            DRAWN.with(|d| d.set(d.get() + 1));
            v
        })
    }
}

/// The stream as it is now, which then moves on by `n` numbers: what a sound will draw, drawn.
pub fn take(n: usize) -> Fork {
    STREAM.with(|s| {
        let fork = s.get();
        let mut f = fork;
        for _ in 0..n {
            f.next();
        }
        s.set(f);
        DRAWN.with(|d| d.set(d.get() + n as u64));
        fork
    })
}
