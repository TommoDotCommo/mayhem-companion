//! Heal relics on the minimap: recognising the "+" by its shape, and the respawn clock.
//! Nothing here touches the screen or the game, so the rules can be tested on their own.

/// What the minimap shows where a relic belongs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Icon {
    Up,
    /// Bare ground: the relic is down.
    Gone,
    /// A champion, a minion, a ping or a skull is in the way.
    Covered,
    /// The screen is dimmed or greyed: only a visible "+" means anything.
    Blind,
}

/// Correlation with the "+" from here up is a relic. Measured on 652 relic positions in 163
/// captures: every "+" in the open scored 0.60 to 0.80, the green skulls 0.53 at most.
pub const PLUS: f32 = 0.57;
/// Between this and `PLUS` something green is partly hidden, so don't call it gone.
pub const PARTIAL: f32 = 0.42;

/// How much the green at (cx, cy) looks like the relic's "+": normalised correlation with a
/// cross (arms 4 px long and 2 px thick on a 429 px map), best over a few pixels of slack.
/// Brightness cancels out, so a dimmed screen reads the same. Also returns how green the
/// cross is compared with its surroundings. BGRA buffer `w` x `h`.
pub fn plus_score(buf: &[u8], w: i32, h: i32, cx: i32, cy: i32, map: f32) -> (f32, f32) {
    const R: i32 = 6;
    const N: f32 = ((2 * R + 1) * (2 * R + 1)) as f32;
    let k = map / 429.0;
    let arm = |u: i32, v: i32| ((0..2).contains(&u) && v.abs() <= 4) || ((0..2).contains(&v) && u.abs() <= 4);
    let at = |x: i32, y: i32| {
        if x < 0 || y < 0 || x >= w || y >= h {
            return (0.0, 0.0);
        }
        let i = ((y * w + x) * 4) as usize;
        let (b, g, r) = (buf[i] as f32, buf[i + 1] as f32, buf[i + 2] as f32);
        (g - (r + b) / 2.0, (r + g + b) / 3.0)
    };
    let cells = (-R..=R).flat_map(|v| (-R..=R).map(move |u| (u, v))).filter(|(u, v)| arm(*u, *v)).count() as f32;
    let spread = (cells * (1.0 - cells / N)).sqrt();
    let slack = (3.0 * k).round().max(2.0) as i32;
    let mut best = (0.0, 0.0);
    for dy in -slack..=slack {
        for dx in -slack..=slack {
            let (mut sum, mut squares, mut on, mut light) = (0.0, 0.0, 0.0, 0.0);
            for v in -R..=R {
                for u in -R..=R {
                    let (green, l) = at(cx + dx + (u as f32 * k).round() as i32, cy + dy + (v as f32 * k).round() as i32);
                    sum += green;
                    squares += green * green;
                    light += l;
                    if arm(u, v) {
                        on += green;
                    }
                }
            }
            let norm = (squares - sum * sum / N).max(0.0).sqrt();
            let score = (on - sum * cells / N) / (norm * spread + 1e-3);
            if score > best.0 {
                best = (score, on / cells / (light / N + 5.0));
            }
        }
    }
    best
}

/// Notices when the whole screen is dimmed (augment cards, the shop, a menu) by comparing a
/// grid of map pixels with how bright they normally are this game.
#[derive(Default)]
pub struct Ambient {
    usual: Vec<f32>,
}

impl Ambient {
    pub fn dimmed(&mut self, buf: &[u8], w: i32, h: i32) -> bool {
        let sample: Vec<f32> = (0..256)
            .map(|i| {
                let (x, y) = ((i % 16) * w / 16 + w / 32, (i / 16) * h / 16 + h / 32);
                let k = ((y * w + x) * 4) as usize;
                buf.get(k..k + 3).map(|p| p.iter().map(|v| *v as f32).sum()).unwrap_or(0.0)
            })
            .collect();
        if self.usual.len() != sample.len() {
            self.usual = sample;
            return false;
        }
        let mut ratio: Vec<f32> = sample.iter().zip(&self.usual).map(|(a, b)| (a + 6.0) / (b + 6.0)).collect();
        ratio.sort_by(f32::total_cmp);
        let median = ratio[ratio.len() / 2];
        if median > 1.25 {
            self.usual = sample; // the first look was at a dimmed screen
        } else if median > 0.8 {
            for (u, s) in self.usual.iter_mut().zip(&sample) {
                *u += (s - *u) * 0.02;
            }
        }
        median < 0.8
    }
}

/// One look at one relic.
#[derive(Clone, Copy, Debug)]
pub struct Look {
    pub icon: Icon,
    /// A champion is standing on it.
    pub reached: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Event {
    /// Taken at this time, give or take the margin.
    Taken { relic: usize, at: f64, margin: f64 },
    /// The "+" is back earlier than the timer said.
    UpEarly { relic: usize, by: f64 },
}

#[derive(Clone, Copy, Default)]
struct Slot {
    /// The timer as we last left it: if it differs, a hotkey or a restart changed it.
    ready: f64,
    /// Read off the scoreboard, set by hand, or the first spawn: only a lasting "+" overrules it.
    trusted: bool,
    up_since: Option<f64>,
    last_up: Option<f64>,
    gone_since: Option<f64>,
    gone_looks: u32,
    reach: Option<f64>,
    /// Kept until the scoreboard shows the real timer, to learn the delays from.
    learn_pickup: Option<f64>,
    learn_reach: Option<f64>,
    absent: u8,
}

/// Turns looks at the minimap and scoreboard reads into respawn times, each with a margin of
/// error. It would rather say it doesn't know than show a confident wrong number.
pub struct Tracker {
    slots: [Slot; 4],
    /// The "+" has been recognised this game. Until then a missing one proves nothing: some
    /// games draw the relics differently.
    recognised: bool,
    respawn: f64,
    looked: f64,
}

/// What a scoreboard read taught us: seconds from the moment seen to the timer's start.
#[derive(Default, Debug, PartialEq)]
pub struct Lesson {
    pub from_vanish: Option<f64>,
    pub from_reach: Option<f64>,
}

impl Tracker {
    pub fn new(respawn: f64) -> Self {
        Self { slots: Default::default(), recognised: false, respawn, looked: 0.0 }
    }

    fn adopt(&mut self, i: usize, ready: f64) {
        let s = &mut self.slots[i];
        if (s.ready - ready).abs() > 0.01 {
            *s = Slot { ready, trusted: true, ..Default::default() };
        }
    }

    /// One look at all four relics. `beam`: a champion arriving -> the timer starting.
    /// `offset`: the "+" vanishing -> the timer starting.
    pub fn step(&mut self, now: f64, ready: &mut [f64; 4], margin: &mut [f64; 4], looks: [Look; 4], beam: f64, offset: f64) -> Vec<Event> {
        let mut events = vec![];
        if now - self.looked > 1.0 {
            // back from a death or another window: streaks don't carry over the gap
            for s in &mut self.slots {
                (s.up_since, s.gone_since) = (None, None);
            }
        }
        self.looked = now;
        for i in 0..4 {
            self.adopt(i, ready[i]);
            let recognised = self.recognised;
            let s = &mut self.slots[i];
            let due = now >= ready[i];
            match looks[i].icon {
                Icon::Up => {
                    let since = *s.up_since.get_or_insert(now);
                    s.gone_since = None;
                    if now - since >= 0.5 {
                        self.recognised = true;
                    }
                    if !due {
                        if ready[i] - now <= 1.5 || now - since < if s.trusted { 3.0 } else { 0.5 } {
                            continue;
                        }
                        events.push(Event::UpEarly { relic: i, by: ready[i] - now });
                        ready[i] = now;
                        s.ready = now;
                        s.trusted = false;
                        s.learn_pickup = None;
                    }
                    margin[i] = 0.0;
                    s.last_up = Some(now);
                    s.reach = None;
                }
                Icon::Blind => s.up_since = None,
                Icon::Covered => {
                    s.up_since = None;
                    s.gone_since = None;
                    if looks[i].reached && due && s.reach.is_none() {
                        s.reach = Some(now);
                        s.learn_reach = Some(now);
                    }
                }
                Icon::Gone => {
                    s.up_since = None;
                    if !due {
                        s.gone_since = None;
                        s.last_up = None;
                        s.reach = None;
                        continue;
                    }
                    // Seen up, then gone. Or never seen since it was due, although we know what
                    // a "+" looks like: someone took it out of our sight.
                    let from = match s.last_up {
                        Some(t) => t,
                        None if recognised && now > ready[i] + margin[i] + 2.0 => ready[i],
                        None => continue,
                    };
                    if s.gone_since.is_none() {
                        s.gone_looks = 0;
                    }
                    let to = *s.gone_since.get_or_insert(now);
                    s.gone_looks += 1;
                    if now - to < 1.0 || s.gone_looks < 5 {
                        continue;
                    }
                    // It is down now, so the last pickup was within one respawn.
                    let from = from.max(to - self.respawn);
                    let (at, error) = if to - from <= 0.35 {
                        (to, 0.5)
                    } else if let Some(t) = s.reach.filter(|t| *t <= to) {
                        // `beam` is all the way to the timer, and `offset` is added to every one of these below
                        ((t + beam - offset).clamp(from, to), 2.0)
                    } else {
                        ((from + to) / 2.0, (to - from) / 2.0)
                    };
                    ready[i] = at + offset + self.respawn;
                    margin[i] = error;
                    *s = Slot {
                        ready: ready[i],
                        learn_pickup: (error <= 0.5).then_some(at),
                        learn_reach: s.learn_reach,
                        ..Default::default()
                    };
                    events.push(Event::Taken { relic: i, at, margin: error });
                }
            }
        }
        events
    }

    /// The scoreboard's own countdown for a relic, as the earliest and latest it can be back: the truth.
    /// A timer that fits already stays, so each look can only make it more exact.
    pub fn board(&mut self, i: usize, (from, to): (f64, f64), ready: &mut [f64; 4], margin: &mut [f64; 4]) -> Lesson {
        let s = self.slots[i];
        let near = ready[i].clamp(from, to);
        let exact = if (ready[i] - near).abs() < 1.0 { near } else { (from + to) / 2.0 };
        let start = exact - self.respawn;
        let lesson = Lesson {
            from_vanish: s.learn_pickup.map(|t| start - t).filter(|d| (-3.0..3.0).contains(d)),
            from_reach: s.learn_reach.map(|t| start - t).filter(|d| (0.0..6.0).contains(d)),
        };
        self.slots[i] = Slot { ready: exact, trusted: true, ..Default::default() };
        ready[i] = exact;
        margin[i] = 0.5;
        lesson
    }

    /// The scoreboard is open and shows no countdown for this relic. One or two misses are OCR
    /// flicker; about a second of them means it's up.
    pub fn board_blank(&mut self, i: usize, now: f64, ready: &mut [f64; 4], margin: &mut [f64; 4]) {
        let s = &mut self.slots[i];
        s.absent = s.absent.saturating_add(1);
        if s.absent >= 4 && ready[i] > now {
            ready[i] = now;
            margin[i] = 0.0;
            *s = Slot { ready: now, trusted: true, last_up: Some(now), ..Default::default() };
        }
    }
}

/// When a relic can be back if the scoreboard said `secs`, seen at some moment from `before` to `after`.
/// The game rounds up, so "1:17" is anything over 76 seconds.
pub fn board_span(secs: u32, before: f64, after: f64) -> (f64, f64) {
    (before + secs as f64 - 0.99, after + secs as f64)
}

/// The countdown to draw over a relic that's down. Past a few seconds of doubt it says so.
pub fn countdown(left: f64, margin: f64) -> String {
    let secs = left.ceil().max(0.0) as u32;
    let clock = format!("{}:{:02}", secs / 60, secs % 60);
    if margin > 12.0 {
        "?".into()
    } else if margin > 3.0 {
        format!("~{clock}")
    } else {
        clock
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const GROUND: [u8; 3] = [48, 57, 62];

    fn canvas() -> Vec<u8> {
        (0..60 * 60).flat_map(|_| [GROUND[0], GROUND[1], GROUND[2], 255]).collect()
    }
    fn put(buf: &mut [u8], x: i32, y: i32, c: [u8; 3]) {
        let k = ((y * 60 + x) * 4) as usize;
        buf[k..k + 3].copy_from_slice(&c);
    }
    /// The icon as the game draws it: a lit green cross in a dark outline.
    fn plus(buf: &mut [u8], cx: i32, cy: i32) {
        for v in -6..=7i32 {
            for u in -6..=7i32 {
                if (u.abs() < 3 || v.abs() < 3) && u.abs() + v.abs() < 8 {
                    put(buf, cx + u, cy + v, [20, 25, 25]);
                }
            }
        }
        for t in -4..=4 {
            for s in 0..2 {
                put(buf, cx + t, cy + s, [80, 170, 125]);
                put(buf, cx + s, cy + t, [80, 175, 125]);
            }
        }
    }

    #[test]
    fn a_plus_is_recognised_bright_or_dimmed_and_blobs_are_not() {
        let mut buf = canvas();
        assert!(plus_score(&buf, 60, 60, 30, 30, 429.0).0 < PARTIAL);
        plus(&mut buf, 31, 29);
        let bright = plus_score(&buf, 60, 60, 30, 30, 429.0);
        assert!(bright.0 > PLUS, "{bright:?}");
        let dim: Vec<u8> = buf.iter().map(|v| v / 2).collect();
        assert!((plus_score(&dim, 60, 60, 30, 30, 429.0).0 - bright.0).abs() < 0.05);
        // a green skull: a solid blob with bones sticking out diagonally
        let mut skull = canvas();
        for v in -7..=7i32 {
            for u in -7..=7i32 {
                if u * u + v * v <= 16 || (u.abs() - v.abs()).abs() <= 1 {
                    put(&mut skull, 30 + u, 30 + v, [30, 95, 25]);
                }
            }
        }
        assert!(plus_score(&skull, 60, 60, 30, 30, 429.0).0 < PLUS);
    }

    #[test]
    fn dimming_is_noticed_even_when_the_game_opens_dimmed() {
        let bright: Vec<u8> = (0..64 * 64 * 4).map(|i| 60 + (i % 90) as u8).collect();
        let dim: Vec<u8> = bright.iter().map(|v| v / 2).collect();
        let mut a = Ambient::default();
        a.dimmed(&dim, 64, 64);
        assert!(!a.dimmed(&bright, 64, 64));
        assert!(a.dimmed(&dim, 64, 64));
        assert!(!a.dimmed(&bright, 64, 64));
    }

    struct Sim {
        t: Tracker,
        ready: [f64; 4],
        margin: [f64; 4],
        now: f64,
        offset: f64,
        events: Vec<Event>,
    }
    impl Sim {
        fn new() -> Self {
            Self { t: Tracker::new(90.0), ready: [10.0; 4], margin: [0.0; 4], now: 0.0, offset: 0.0, events: vec![] }
        }
        fn run(&mut self, secs: f64, icons: [Icon; 4]) -> &mut Self {
            self.run_reached(secs, icons, false)
        }
        fn run_reached(&mut self, secs: f64, icons: [Icon; 4], reached: bool) -> &mut Self {
            let end = self.now + secs;
            while self.now < end {
                self.now += 0.1;
                let looks = icons.map(|icon| Look { icon, reached: reached && icon == Icon::Covered });
                self.events.extend(self.t.step(self.now, &mut self.ready, &mut self.margin, looks, 3.0, self.offset));
            }
            self
        }
    }
    use Icon::*;

    #[test]
    fn seen_vanishing_is_exact() {
        let mut s = Sim::new();
        s.run(9.9, [Gone; 4]).run(10.0, [Up; 4]).run(2.0, [Gone, Up, Up, Up]);
        assert!((s.ready[0] - 110.0).abs() < 0.4, "{}", s.ready[0]);
        assert!(s.margin[0] <= 0.5);
        assert_eq!(s.events.len(), 1);
    }

    #[test]
    fn every_relic_that_was_up_can_be_taken_at_once() {
        let mut s = Sim::new();
        s.run(9.9, [Gone; 4]).run(10.0, [Up; 4]).run(2.0, [Gone; 4]);
        assert_eq!(s.events.len(), 4);
        assert!(s.ready.iter().all(|r| (r - 110.0).abs() < 0.4));
    }

    #[test]
    fn a_dimmed_screen_is_not_a_pickup() {
        let mut s = Sim::new();
        s.run(9.9, [Gone; 4]).run(10.0, [Up; 4]).run(20.0, [Blind; 4]).run(5.0, [Up; 4]);
        assert!(s.events.is_empty());
        // taken while the cards were open: known only to within that window
        s.run(20.0, [Blind; 4]).run(2.0, [Gone, Up, Up, Up]);
        assert!((s.margin[0] - 10.0).abs() < 0.3, "{}", s.margin[0]);
    }

    #[test]
    fn a_pickup_nobody_saw_is_bounded_not_missed() {
        let mut s = Sim::new();
        s.run(9.9, [Gone; 4]).run(10.0, [Up; 4]).run(2.0, [Gone, Up, Up, Up]);
        // back at ~110 s, but covered until 130 s, then bare ground
        s.run(108.0, [Covered, Up, Up, Up]).run(2.0, [Gone, Up, Up, Up]);
        assert!(s.ready[0] > s.now && s.ready[0] < s.now + 90.0);
        assert!(s.margin[0] > 3.0);
        assert!(countdown(s.ready[0] - s.now, s.margin[0]).starts_with(['~', '?']));
    }

    #[test]
    fn unfamiliar_icons_never_invent_pickups() {
        let mut s = Sim::new();
        s.run(200.0, [Gone; 4]);
        assert!(s.events.is_empty() && s.ready == [10.0; 4]);
    }

    #[test]
    fn arriving_champion_places_the_pickup() {
        let mut s = Sim::new();
        s.run(9.9, [Gone; 4]).run(10.0, [Up; 4]).run_reached(12.0, [Covered, Up, Up, Up], true).run(2.0, [Gone, Up, Up, Up]);
        assert!((s.ready[0] - 113.0).abs() < 0.5, "{}", s.ready[0]);
        assert_eq!(s.margin[0], 2.0);
        // how long the "+" takes to go has nothing to do with it
        for offset in [-1.6, 0.8] {
            let mut s = Sim { offset, ..Sim::new() };
            s.run(9.9, [Gone; 4]).run(10.0, [Up; 4]).run_reached(12.0, [Covered, Up, Up, Up], true).run(2.0, [Gone, Up, Up, Up]);
            assert!((s.ready[0] - 113.0).abs() < 0.5, "{offset}: {}", s.ready[0]);
        }
    }

    #[test]
    fn the_scoreboard_wins_and_only_a_lasting_plus_overrules_it() {
        let mut s = Sim::new();
        s.run(9.9, [Gone; 4]).run(10.0, [Up; 4]).run(2.0, [Gone, Up, Up, Up]);
        let lesson = s.t.board(0, (110.6, 110.6), &mut s.ready, &mut s.margin);
        assert!((lesson.from_vanish.unwrap() - 0.6).abs() < 0.4);
        s.run(2.0, [Up; 4]);
        assert_eq!(s.ready[0], 110.6);
        s.run(2.0, [Up; 4]);
        assert!(s.ready[0] < s.now && s.margin[0] == 0.0);
        // a hotkey changes the timer behind our back
        s.ready[1] = s.now + 90.0;
        s.run(1.0, [Up; 4]);
        assert!(s.ready[1] > s.now + 80.0);
    }

    #[test]
    fn the_timer_says_what_the_scoreboard_says() {
        // whatever it was before, and however often the scoreboard is read
        for was in [104.3, 105.0, 105.6, 90.0, 130.0] {
            let mut s = Sim::new();
            s.ready[0] = was;
            for look in 0..200 {
                let now = 28.0 + look as f64 * 0.13;
                let secs = (105.0 - now).ceil() as u32;
                s.t.board(0, board_span(secs, now, now + 0.05), &mut s.ready, &mut s.margin);
                // just as the number changes it can still be the one before, for as long as reading it took
                if (105.0 - now).fract() > 0.06 && (105.0 - now).fract() < 0.94 {
                    assert_eq!(countdown(s.ready[0] - now, s.margin[0]), format!("{}:{:02}", secs / 60, secs % 60), "{was}, {now}");
                }
            }
            assert!((s.ready[0] - 105.0).abs() < 0.2, "{was}: {}", s.ready[0]);
        }
    }

    #[test]
    fn doubt_is_shown() {
        assert_eq!(countdown(64.2, 0.5), "1:05");
        assert_eq!(countdown(9.0, 5.0), "~0:09");
        assert_eq!(countdown(40.0, 30.0), "?");
    }
}
