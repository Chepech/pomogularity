//! Pure schedule logic: no Windows calls, so it is unit-tested on any host.
//! All times are minutes after local midnight.

use serde::{Deserialize, Serialize};

/// Minutes of warning before a break: the black hole grows during this window.
pub const WARN_MIN: u32 = 5;
/// An override pushes the break this many minutes after the override moment.
pub const SNOOZE_MIN: u32 = 60;

/// Research-based default breaks as (start, minutes). See docs: NIOSH supplementary
/// breaks (5 min each hour plus a longer mid-morning break), Hunter and Wu 2016
/// (mid-morning breaks restore more). Breaks that fall outside office hours or
/// inside lunch for the active config are dropped.
pub const RECOMMENDED: [(u32, u32); 7] = [
    (9 * 60 + 55, 5),
    (10 * 60 + 55, 5),
    (11 * 60 + 45, 15),
    (12 * 60 + 55, 5),
    (13 * 60 + 55, 5),
    (16 * 60 + 55, 5),
    (17 * 60 + 25, 5),
];

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    /// Index 0 = Monday ... 6 = Sunday.
    pub work_days: [bool; 7],
    pub office_start: u32,
    pub office_end: u32,
    pub lunch_start: u32,
    pub lunch_end: u32,
    /// Peak black hole diameter as a fraction of the main screen width.
    pub max_size: f32,
    /// Look of the settings window.
    pub theme: Theme,
}

/// Settings window themes. Unknown names in a hand-edited file fall back to Dark.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Theme {
    #[default]
    Dark,
    Light,
    DwarvenForge,
    #[serde(other)]
    Unknown,
}

impl Theme {
    pub const ALL: [Theme; 3] = [Theme::Dark, Theme::Light, Theme::DwarvenForge];

    pub fn name(self) -> &'static str {
        match self {
            Theme::Dark | Theme::Unknown => "Dark",
            Theme::Light => "Light",
            Theme::DwarvenForge => "Dwarven Forge",
        }
    }
}

impl Default for Config {
    fn default() -> Self {
        Self {
            work_days: [true, true, true, true, true, false, false],
            office_start: 9 * 60,
            office_end: 18 * 60,
            lunch_start: 15 * 60,
            lunch_end: 16 * 60,
            max_size: 0.25,
            theme: Theme::Dark,
        }
    }
}

impl Config {
    fn in_lunch(&self, start: u32, dur: u32) -> bool {
        start < self.lunch_end && start + dur > self.lunch_start
    }

    fn fits(&self, start: u32, dur: u32) -> bool {
        start >= self.office_start && start + dur <= self.office_end && !self.in_lunch(start, dur)
    }

    pub fn is_work_day(&self, weekday: u8) -> bool {
        self.work_days[weekday as usize % 7]
    }

    /// Repair values from a hand-edited file: office hours at least 1 h long,
    /// lunch inside them, size in range. Never panics.
    pub fn sanitize(&mut self) {
        let d = Config::default();
        if self.office_end > 24 * 60 || self.office_end < self.office_start + 60 {
            (self.office_start, self.office_end) = (d.office_start, d.office_end);
        }
        self.lunch_start = self.lunch_start.max(self.office_start).min(self.office_end);
        self.lunch_end = self.lunch_end.max(self.lunch_start).min(self.office_end);
        if !self.max_size.is_finite() {
            self.max_size = d.max_size;
        }
        self.max_size = self.max_size.clamp(0.05, 0.5);
        if self.theme == Theme::Unknown {
            self.theme = Theme::Dark;
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Break {
    pub start: u32,
    pub dur: u32,
    /// The user turned this break off. It stays in the plan and shows in red.
    #[serde(default)]
    pub overridden: bool,
}

impl Break {
    pub fn end(&self) -> u32 {
        self.start + self.dur
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct State {
    /// Local date the plan belongs to, `YYYY-MM-DD`.
    pub date: String,
    pub breaks: Vec<Break>,
    /// All-time override count. Survives the daily reset.
    pub overrides: u32,
}

/// What the black hole does at one moment.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Phase {
    Off,
    /// Break `idx` starts soon. `step` is 1..=WARN_MIN, the growth step.
    Warning {
        idx: usize,
        step: u32,
    },
    Break {
        idx: usize,
    },
}

impl Phase {
    /// Target diameter as a fraction (0..=1) of the configured peak size.
    pub fn size(self) -> f32 {
        match self {
            Phase::Off => 0.0,
            Phase::Warning { step, .. } => step as f32 / (WARN_MIN + 1) as f32,
            Phase::Break { .. } => 1.0,
        }
    }

    pub fn active_idx(self) -> Option<usize> {
        match self {
            Phase::Off => None,
            Phase::Warning { idx, .. } | Phase::Break { idx } => Some(idx),
        }
    }
}

pub fn recommended(cfg: &Config) -> Vec<Break> {
    RECOMMENDED
        .iter()
        .filter(|&&(s, d)| cfg.fits(s, d))
        .map(|&(start, dur)| Break {
            start,
            dur,
            overridden: false,
        })
        .collect()
}

/// Reset the plan when the day changed. Returns true when it did.
pub fn roll_day(state: &mut State, cfg: &Config, today: &str) -> bool {
    if state.date == today {
        return false;
    }
    state.date = today.to_string();
    state.breaks = recommended(cfg);
    true
}

/// `now` is minutes after midnight with a fraction for seconds.
pub fn phase_at(state: &State, cfg: &Config, weekday: u8, now: f64) -> Phase {
    let open = (cfg.office_start.saturating_sub(WARN_MIN) as f64)..(cfg.office_end as f64);
    let lunch = (cfg.lunch_start as f64)..(cfg.lunch_end as f64);
    if !cfg.is_work_day(weekday) || !open.contains(&now) || lunch.contains(&now) {
        return Phase::Off;
    }
    for (idx, b) in state.breaks.iter().enumerate() {
        if b.overridden {
            continue;
        }
        let (start, end) = (b.start as f64, b.end() as f64);
        if now >= start && now < end {
            return Phase::Break { idx };
        }
        let warn = start - WARN_MIN as f64;
        if now >= warn && now < start {
            let step = (now - warn).floor() as u32 + 1;
            return Phase::Warning {
                idx,
                step: step.min(WARN_MIN),
            };
        }
    }
    Phase::Off
}

/// Turn off break `idx`: count it, mark it red, and add a snoozed copy
/// SNOOZE_MIN after `now`. A copy that would start in lunch moves so its warning
/// starts when lunch ends. The copy is dropped when it does not fit before the
/// office closes, or when it overlaps a planned break, which then stands in for it.
pub fn override_break(state: &mut State, cfg: &Config, idx: usize, now: u32) {
    let Some(b) = state.breaks.get_mut(idx) else {
        return;
    };
    if b.overridden {
        return;
    }
    b.overridden = true;
    let dur = b.dur;
    state.overrides += 1;

    let mut start = now + SNOOZE_MIN;
    if cfg.in_lunch(start.saturating_sub(WARN_MIN), dur + WARN_MIN) {
        start = cfg.lunch_end + WARN_MIN;
    }
    let overlaps = state
        .breaks
        .iter()
        .any(|o| !o.overridden && o.start < start + dur && o.end() > start);
    if cfg.fits(start, dur) && !overlaps {
        state.breaks.push(Break {
            start,
            dur,
            overridden: false,
        });
        state.breaks.sort_by_key(|b| b.start);
    }
}

pub fn hhmm(min: u32) -> String {
    format!("{:02}:{:02}", min / 60, min % 60)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn day() -> (State, Config) {
        let cfg = Config::default();
        let mut s = State::default();
        roll_day(&mut s, &cfg, "2026-12-09");
        (s, cfg)
    }

    #[test]
    fn recommended_respects_office_and_lunch() {
        let mut cfg = Config::default();
        assert_eq!(recommended(&cfg).len(), 7);
        cfg.lunch_start = 12 * 60;
        cfg.lunch_end = 13 * 60;
        // 12:55 now overlaps lunch and is dropped.
        assert!(recommended(&cfg).iter().all(|b| b.start != 12 * 60 + 55));
    }

    #[test]
    fn sanitize_repairs_bad_config() {
        let mut cfg = Config {
            office_start: 18 * 60,
            office_end: 9 * 60,
            lunch_start: 0,
            lunch_end: 99_999,
            max_size: f32::NAN,
            ..Config::default()
        };
        cfg.sanitize();
        assert_eq!((cfg.office_start, cfg.office_end), (9 * 60, 18 * 60));
        assert_eq!((cfg.lunch_start, cfg.lunch_end), (9 * 60, 18 * 60));
        assert_eq!(cfg.max_size, 0.25);
        let mut ok = Config::default();
        ok.sanitize();
        assert_eq!(ok, Config::default());
    }

    #[test]
    fn theme_loads_old_unknown_and_named_configs() {
        let old: Config = serde_json::from_str(r#"{"max_size":0.3}"#).unwrap();
        assert_eq!(old.theme, Theme::Dark);
        let mut odd: Config = serde_json::from_str(r#"{"theme":"Neon"}"#).unwrap();
        odd.sanitize();
        assert_eq!(odd.theme, Theme::Dark);
        let forge: Config = serde_json::from_str(r#"{"theme":"DwarvenForge"}"#).unwrap();
        assert_eq!(forge.theme, Theme::DwarvenForge);
    }

    #[test]
    fn day_roll_resets_breaks_but_keeps_counter() {
        let (mut s, cfg) = day();
        s.overrides = 3;
        s.breaks.clear();
        assert!(!roll_day(&mut s, &cfg, "2026-12-09"));
        assert!(roll_day(&mut s, &cfg, "2026-12-10"));
        assert_eq!(s.breaks.len(), 7);
        assert_eq!(s.overrides, 3);
    }

    #[test]
    fn phases_grow_then_hold() {
        let (s, cfg) = day();
        let wed = 2;
        assert_eq!(phase_at(&s, &cfg, wed, 9.0 * 60.0), Phase::Off);
        let p = phase_at(&s, &cfg, wed, 9.0 * 60.0 + 50.5);
        assert_eq!(p, Phase::Warning { idx: 0, step: 1 });
        let p = phase_at(&s, &cfg, wed, 9.0 * 60.0 + 54.9);
        assert_eq!(p, Phase::Warning { idx: 0, step: 5 });
        assert_eq!(
            phase_at(&s, &cfg, wed, 9.0 * 60.0 + 57.0),
            Phase::Break { idx: 0 }
        );
        assert_eq!(phase_at(&s, &cfg, wed, 10.0 * 60.0), Phase::Off);
        // Lunch never fires, even with a break dragged into it.
        let mut lunch = s.clone();
        lunch.breaks.push(Break {
            start: 15 * 60 + 30,
            dur: 5,
            overridden: false,
        });
        assert_eq!(phase_at(&lunch, &cfg, wed, 15.0 * 60.0 + 31.0), Phase::Off);
        // Outside office hours nothing fires, even with a break planned there.
        let mut late = s.clone();
        late.breaks.push(Break {
            start: 19 * 60,
            dur: 5,
            overridden: false,
        });
        assert_eq!(phase_at(&late, &cfg, wed, 19.0 * 60.0 + 1.0), Phase::Off);
        // Saturday is not a work day.
        assert_eq!(phase_at(&s, &cfg, 5, 9.0 * 60.0 + 57.0), Phase::Off);
        assert!(
            Phase::Warning { idx: 0, step: 1 }.size() < Phase::Warning { idx: 0, step: 5 }.size()
        );
    }

    #[test]
    fn override_counts_marks_and_snoozes() {
        let (mut s, cfg) = day();
        override_break(&mut s, &cfg, 0, 9 * 60 + 56);
        assert_eq!(s.overrides, 1);
        assert!(s.breaks[0].overridden);
        // The copy at 10:56 would overlap the 10:55 break, which stands in for it.
        assert_eq!(s.breaks.len(), 7);
        // A second override of the same break is ignored.
        override_break(&mut s, &cfg, 0, 9 * 60 + 57);
        assert_eq!(s.overrides, 1);
        assert_eq!(phase_at(&s, &cfg, 2, 9.0 * 60.0 + 57.0), Phase::Off);
    }

    #[test]
    fn snooze_skips_lunch_and_drops_after_hours() {
        let (mut s, cfg) = day();
        let idx = s
            .breaks
            .iter()
            .position(|b| b.start == 13 * 60 + 55)
            .unwrap();
        override_break(&mut s, &cfg, idx, 14 * 60 + 10);
        assert!(
            s.breaks
                .iter()
                .any(|b| b.start == 16 * 60 + 5 && !b.overridden)
        );

        let last = s
            .breaks
            .iter()
            .position(|b| b.start == 17 * 60 + 25)
            .unwrap();
        let before = s.breaks.len();
        override_break(&mut s, &cfg, last, 17 * 60 + 26);
        assert_eq!(s.breaks.len(), before);
        assert_eq!(s.overrides, 2);
    }
}
