// SPDX-License-Identifier: GPL-3.0-only
use std::time::{Duration, Instant};

pub const DELAY: u64 = 300;
const BRIDGE: Duration = Duration::from_millis(180);
const REFRESH: Duration = Duration::from_millis(100);

#[derive(Default, Clone, Debug)]
pub struct Pointer {
    icon: Option<u32>,
    generation: u64,
    over_popup: bool,
    left: Option<Instant>,
}

impl Pointer {
    pub fn icon(&self) -> Option<u32> {
        self.icon
    }

    pub fn leave_surface(&mut self, now: Instant) {
        if let Some(icon) = self.icon {
            self.leave(icon, now);
        }
    }

    pub fn enter(&mut self, icon: u32) -> u64 {
        self.generation += 1;
        self.icon = Some(icon);
        self.left = None;
        self.generation
    }

    pub fn leave(&mut self, icon: u32, now: Instant) {
        if self.icon == Some(icon) {
            self.icon = None;
            if !self.over_popup {
                self.left = Some(now);
            }
        }
    }

    pub fn popup(&mut self, inside: bool, now: Instant) {
        self.over_popup = inside;
        self.left = (!inside && self.icon.is_none()).then_some(now);
    }

    pub fn pending(&self, icon: u32, generation: u64) -> bool {
        self.icon == Some(icon) && self.generation == generation
    }

    pub fn cancel(&mut self) {
        self.generation += 1;
        self.icon = None;
        self.over_popup = false;
        self.left = None;
    }

    pub fn away(&self, now: Instant) -> bool {
        self.left
            .is_some_and(|t| now.saturating_duration_since(t) >= BRIDGE)
    }
}

#[derive(Clone, Debug)]
pub struct Motion {
    last: Instant,
    captured: Instant,
    pub amount: f32,
}

impl Motion {
    pub fn new(now: Instant) -> Self {
        Self {
            last: now,
            captured: now,
            amount: 0.,
        }
    }

    pub fn advance(&mut self, now: Instant, closing: bool) -> bool {
        let dt = now.saturating_duration_since(self.last).as_secs_f32();
        self.last = now;
        let target = if closing { 0. } else { 1. };
        self.amount += (target - self.amount) * (1. - (-32. * dt).exp());
        if (target - self.amount).abs() < 0.01 {
            self.amount = target;
        }
        if !closing && now.saturating_duration_since(self.captured) >= REFRESH {
            self.captured = now;
            true
        } else {
            false
        }
    }

    pub fn scale(&self) -> f32 {
        // Small spring overshoot, with a fixed input region.
        let t = self.amount - 1.;
        1. + 0.12 * t * t * (2.5 * t + 1.5)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn stale_timers_cannot_open_another_preview() {
        let mut p = Pointer::default();
        let a = p.enter(1);
        p.leave(1, Instant::now());
        assert!(!p.pending(1, a));
        let b = p.enter(1);
        assert!(!p.pending(1, a));
        assert!(p.pending(1, b));
        let c = p.enter(2);
        p.leave(1, Instant::now());
        assert!(p.pending(2, c));
        p.cancel();
        assert!(!p.pending(2, c));
    }
    #[test]
    fn surface_exit_cancels_pending_and_expires_active() {
        let t = Instant::now();
        let mut p = Pointer::default();
        let generation = p.enter(4);
        p.leave_surface(t);
        assert!(!p.pending(4, generation));
        assert!(p.away(t + BRIDGE));
        p.enter(4);
        assert!(!p.away(t + BRIDGE));
    }
    #[test]
    fn bridge_in_both_directions() {
        let t = Instant::now();
        let mut p = Pointer::default();
        p.enter(1);
        p.leave(1, t);
        assert!(!p.away(t + BRIDGE / 2));
        p.popup(true, t);
        assert!(!p.away(t + BRIDGE));
        p.enter(1);
        p.popup(false, t);
        assert!(!p.away(t + BRIDGE));
        p.leave(1, t);
        assert!(p.away(t + BRIDGE));
    }
    #[test]
    fn bounded_refresh_and_reversible_motion() {
        let t = Instant::now();
        let mut m = Motion::new(t);
        assert_eq!(
            (1..=1000)
                .filter(|i| m.advance(t + Duration::from_millis(*i), false))
                .count(),
            10
        );
        assert_eq!(m.scale(), 1.);
        assert!(!m.advance(t + Duration::from_millis(1020), true));
        let mid = m.amount;
        assert!(mid > 0. && mid < 1.);
        m.advance(t + Duration::from_millis(1040), false);
        assert!(m.amount > mid);
        assert!(!m.advance(t + Duration::from_millis(1300), true));
        assert_eq!(m.amount, 0.);
    }
}

pub fn peek_delay() -> Option<u64> {
    let path = std::env::var_os("XDG_CONFIG_HOME")
        .filter(|p| !p.is_empty())
        .map(std::path::PathBuf::from)
        .or_else(|| {
            std::env::var_os("HOME").map(|h| std::path::PathBuf::from(h).join(".config"))
        })?;
    parse_delay(&std::fs::read_to_string(path.join("cosmic-slop/peek_ms")).unwrap_or_default())
}

fn parse_delay(value: &str) -> Option<u64> {
    let ms = value.trim().parse::<u64>().unwrap_or(350);
    (ms > 0).then_some(ms.clamp(100, 2000))
}

#[test]
fn peek_can_be_disabled_or_delayed() {
    assert_eq!(parse_delay("0\n"), None);
    assert_eq!(parse_delay("500"), Some(500));
    assert_eq!(parse_delay("bad"), Some(350));
    assert_eq!(parse_delay("9999"), Some(2000));
}
