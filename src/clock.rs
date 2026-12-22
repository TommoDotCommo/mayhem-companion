//! Time for the engine and the scanner. Normally the real clock; in a replay a simulated one
//! that only moves when every seated thread is waiting. One seat runs at a time, so a replay
//! takes the same path on every run and goes as fast as the work allows.
use std::cell::Cell;
use std::sync::mpsc::{Receiver, RecvTimeoutError, TryRecvError};
use std::sync::{Condvar, Mutex, OnceLock};
use std::time::{Duration, Instant};

/// Seats, in the order they run when due at the same moment.
pub const FEEDER: usize = 0;
pub const ENGINE: usize = 1;
pub const SCANNER: usize = 2;
const FOREVER: Duration = Duration::MAX;

#[derive(Clone, Copy, PartialEq)]
enum Seat {
    Empty,
    Running,
    Waiting(Duration),
    Left,
}

struct Sim {
    now: Duration,
    epoch: Instant,
    unix: f64,
    /// Simulated seconds per real second; 0 = as fast as possible.
    speed: f64,
    seats: [Seat; 3],
    /// Woken while running: the next wait returns at once.
    poked: [bool; 3],
    turn: Option<usize>,
}

static SIM: OnceLock<(Mutex<Sim>, Condvar)> = OnceLock::new();
thread_local!(static SEAT: Cell<Option<usize>> = const { Cell::new(None) });

impl Sim {
    /// Hand the turn to whoever is due first. Returns how far time moved.
    fn next(&mut self) -> Duration {
        self.turn = None;
        if self.seats.contains(&Seat::Empty) {
            return Duration::ZERO; // not everyone has sat down yet
        }
        let due = self.seats.iter().enumerate().filter_map(|(i, s)| match s {
            Seat::Waiting(at) => Some((*at, i)),
            _ => None,
        });
        let Some((at, i)) = due.min() else { return Duration::ZERO };
        if at == FOREVER {
            return Duration::ZERO; // nobody will ever wake: the feeder has left
        }
        let step = at.saturating_sub(self.now);
        self.now += step;
        self.seats[i] = Seat::Running;
        self.turn = Some(i);
        step
    }
}

/// Switch this process to simulated time that starts at `unix` (seconds).
pub fn simulate(unix: f64, speed: f64) {
    let sim = Sim { now: Duration::ZERO, epoch: Instant::now(), unix, speed, seats: [Seat::Empty; 3], poked: [false; 3], turn: None };
    let _ = SIM.set((Mutex::new(sim), Condvar::new()));
}

pub fn simulated() -> bool {
    SIM.get().is_some()
}

/// Take a seat. Returns when it's this seat's turn.
pub fn sit(seat: usize) {
    if simulated() {
        SEAT.with(|s| s.set(Some(seat)));
        wait(Duration::ZERO);
    }
}

/// Give the seat up for good.
pub fn leave() {
    if let (Some((sim, turn)), Some(me)) = (SIM.get(), SEAT.with(|s| s.take())) {
        let mut s = sim.lock().unwrap();
        s.seats[me] = Seat::Left;
        s.next();
        turn.notify_all();
    }
}

fn wait(d: Duration) {
    let (sim, turn) = SIM.get().unwrap();
    let me = SEAT.with(|s| s.get()).unwrap();
    let mut s = sim.lock().unwrap();
    let at = if std::mem::take(&mut s.poked[me]) { s.now } else { s.now.checked_add(d).unwrap_or(FOREVER) };
    s.seats[me] = Seat::Waiting(at);
    let step = s.next();
    if s.speed > 0. && !step.is_zero() {
        // holding the lock is fine: nobody else can run before this moment anyway
        std::thread::sleep(step.div_f64(s.speed));
    }
    turn.notify_all();
    while s.turn != Some(me) {
        s = turn.wait(s).unwrap();
    }
}

fn seated() -> bool {
    simulated() && SEAT.with(|s| s.get()).is_some()
}

/// Wake a seat that is waiting, like `Thread::unpark`.
pub fn poke(seat: usize) {
    if let Some((sim, _)) = SIM.get() {
        let mut s = sim.lock().unwrap();
        let now = s.now;
        match &mut s.seats[seat] {
            Seat::Waiting(at) => *at = (*at).min(now),
            _ => s.poked[seat] = true,
        }
    }
}

pub fn now() -> Instant {
    match SIM.get() {
        Some((sim, _)) => {
            let s = sim.lock().unwrap();
            s.epoch + s.now
        }
        None => Instant::now(),
    }
}

/// `Instant::elapsed` on this clock.
pub fn since(at: Instant) -> Duration {
    now().saturating_duration_since(at)
}

/// Unix seconds.
pub fn unix() -> f64 {
    match SIM.get() {
        Some((sim, _)) => {
            let s = sim.lock().unwrap();
            s.unix + s.now.as_secs_f64()
        }
        None => std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs_f64()).unwrap_or(0.),
    }
}

pub fn sleep(d: Duration) {
    if seated() {
        wait(d);
    } else {
        std::thread::sleep(d);
    }
}

pub fn park_timeout(d: Duration) {
    if seated() {
        wait(d);
    } else {
        std::thread::park_timeout(d);
    }
}

pub fn park() {
    if seated() {
        wait(FOREVER);
    } else {
        std::thread::park();
    }
}

/// `Receiver::recv_timeout`; `None` waits for as long as it takes. Senders must `poke` the seat.
pub fn recv<T>(rx: &Receiver<T>, d: Option<Duration>) -> Result<T, RecvTimeoutError> {
    if !seated() {
        return match d {
            Some(d) => rx.recv_timeout(d),
            None => rx.recv().map_err(|_| RecvTimeoutError::Disconnected),
        };
    }
    let end = d.and_then(|d| now().checked_add(d));
    loop {
        match rx.try_recv() {
            Ok(v) => return Ok(v),
            Err(TryRecvError::Disconnected) => return Err(RecvTimeoutError::Disconnected),
            Err(TryRecvError::Empty) => {}
        }
        match end {
            Some(end) if now() >= end => return Err(RecvTimeoutError::Timeout),
            Some(end) => wait(end - now()),
            None => wait(FOREVER),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{mpsc::channel, Arc};

    // the simulation is process-wide, so everything about it is one test
    #[test]
    fn a_simulated_hour_is_instant_ordered_and_wakes_like_real_threads() {
        // other tests share the process: they must not read this clock, so it runs in a child
        if std::env::var_os("MAYHEM_CLOCK_TEST").is_none() {
            let me = std::env::current_exe().unwrap();
            let name = "clock::tests::a_simulated_hour_is_instant_ordered_and_wakes_like_real_threads";
            let ok = std::process::Command::new(me).args([name, "--exact"]).env("MAYHEM_CLOCK_TEST", "1").output().unwrap();
            assert!(ok.status.success(), "{}", String::from_utf8_lossy(&ok.stdout));
            return;
        }
        let real = Instant::now();
        simulate(1000., 0.);
        let log = Arc::new(Mutex::new(vec![]));
        let note = |log: &Arc<Mutex<Vec<(u64, String)>>>, what: String| {
            log.lock().unwrap().push(((unix() - 1000.).round() as u64, what));
        };
        let (tx, rx) = channel();
        std::thread::scope(|s| {
            let (log, note) = (&log, &note);
            s.spawn(move || {
                sit(ENGINE);
                assert_eq!(recv(&rx, Some(Duration::from_secs(5))), Err(RecvTimeoutError::Timeout));
                note(log, "timeout".into());
                while let Ok(v) = recv(&rx, None) {
                    note(log, format!("got {v}"));
                    poke(SCANNER);
                }
                leave();
            });
            s.spawn(move || {
                sit(SCANNER);
                park();
                note(log, "woken".into());
                sleep(Duration::from_secs(3000));
                note(log, "slept".into());
                leave();
            });
            s.spawn(move || {
                sit(FEEDER);
                sleep(Duration::from_secs(600));
                tx.send(7).unwrap();
                poke(ENGINE);
                sleep(Duration::from_secs(3000));
                note(log, "fed".into());
                drop(tx);
                poke(ENGINE);
                leave();
            });
        });
        let want = [(5, "timeout"), (600, "got 7"), (600, "woken"), (3600, "fed"), (3600, "slept")];
        assert_eq!(*log.lock().unwrap(), want.map(|(t, s)| (t, s.to_string())));
        assert!(real.elapsed() < Duration::from_secs(5));
    }
}
