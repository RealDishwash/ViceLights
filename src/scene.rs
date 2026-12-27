//! What the lights show. Pure functions of the game's state and the time, so they can be tested anywhere.

use crate::config::Config;

/// Red, green, blue, 0..=1.
pub type Rgb = [f32; 3];

/// What the script last read from the game.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Game {
    /// The player is in the world and the readings below are fresh. False in menus and while loading.
    pub playing: bool,
    pub dead: bool,
    pub stars: i32,
    /// 0..=1.
    pub health: f32,
    /// Hour of the in-game day, 0..24.
    pub hour: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Mode {
    Menu,
    Dead,
    LowHealth,
    Police(i32),
    Glow,
}

pub fn mode(g: &Game, c: &Config) -> Mode {
    if !g.playing {
        Mode::Menu
    } else if g.dead {
        Mode::Dead
    } else if c.low_health && g.health < c.low_health_at {
        Mode::LowHealth
    } else if c.police && g.stars > 0 {
        Mode::Police(g.stars)
    } else {
        Mode::Glow
    }
}

/// Red-blue rounds per second. Never above 2, so no lamp gets near the 3 flashes a second that can cause seizures.
pub fn police_rate(stars: i32) -> f32 {
    (0.6 + 0.25 * stars.max(1) as f32).min(2.0)
}

impl Mode {
    /// How fast the lights follow, as a time constant in seconds.
    pub fn smoothing(self) -> f32 {
        match self {
            Mode::Police(_) => 0.04,
            Mode::LowHealth => 0.10,
            Mode::Dead => 0.70,
            Mode::Menu | Mode::Glow => 0.60,
        }
    }

    /// Rounds per second of the effect's own clock.
    pub fn rate(self) -> f32 {
        match self {
            Mode::Police(stars) => police_rate(stars),
            Mode::LowHealth => 1.0,
            Mode::Dead | Mode::Menu | Mode::Glow => 0.05,
        }
    }
}

const fn hex(v: u32) -> Rgb {
    [((v >> 16) & 255) as f32 / 255.0, ((v >> 8) & 255) as f32 / 255.0, (v & 255) as f32 / 255.0]
}

/// Hour, left colour, right colour.
const SKY: &[(f32, Rgb, Rgb)] = &[
    (0.0, hex(0x0A0A50), hex(0x1E0A5A)),
    (4.5, hex(0x0E0A5A), hex(0x320A64)),
    (6.0, hex(0xFF5A5A), hex(0xFF8246)),
    (7.5, hex(0xFFA050), hex(0xFFBE78)),
    (10.0, hex(0x46BEDC), hex(0x5AD2C8)),
    (16.5, hex(0x46BEDC), hex(0x82D2B4)),
    (18.5, hex(0xFF8C28), hex(0xFF5A3C)),
    (19.5, hex(0xFF3278), hex(0xFF6432)),
    (20.5, hex(0xC81EB4), hex(0x6E1EC8)),
    (22.0, hex(0x140F64), hex(0x3C0F78)),
    (24.0, hex(0x0A0A50), hex(0x1E0A5A)),
];
const NEON: (Rgb, Rgb) = (hex(0xFF1E96), hex(0x14B4DC));

fn mix(a: Rgb, b: Rgb, t: f32) -> Rgb {
    std::array::from_fn(|i| a[i] + (b[i] - a[i]) * t)
}

fn scale(a: Rgb, by: f32) -> Rgb {
    a.map(|v| (v * by).clamp(0.0, 1.0))
}

fn sky(hour: f32) -> (Rgb, Rgb) {
    let hour = if hour.is_finite() { hour.rem_euclid(24.0) } else { 12.0 };
    for w in SKY.windows(2) {
        if hour <= w[1].0 {
            let t = (hour - w[0].0) / (w[1].0 - w[0].0);
            return (mix(w[0].1, w[1].1, t), mix(w[0].2, w[1].2, t));
        }
    }
    (SKY[0].1, SKY[0].2)
}

/// The colour of a lamp at `x` (0 left, 1 right), with the effect's clock at `phase` (rounds, any size).
pub fn colour(mode: Mode, hour: f32, x: f32, phase: f32, c: &Config) -> Rgb {
    use std::f32::consts::TAU;
    let x = if c.swap_sides { 1.0 - x } else { x };
    let wave = (phase * TAU).sin();
    let two = |(left, right): (Rgb, Rgb)| {
        // The border between the two colours drifts slowly.
        scale(mix(left, right, (x + 0.2 * wave).clamp(0.0, 1.0)), c.glow)
    };
    let out = match mode {
        Mode::Menu => two(NEON),
        Mode::Glow => two(sky(hour)),
        Mode::Dead => [0.0; 3],
        Mode::LowHealth => [0.08 + 0.92 * (0.5 + 0.5 * wave).powi(2), 0.0, 0.0],
        Mode::Police(_) => {
            // Left is red, then right is blue. A square root makes each side come on fast and hold.
            let red = x < 0.5;
            let lit = (if red { wave } else { -wave }).max(0.0).sqrt();
            if red { [lit, 0.0, 0.0] } else { [0.0, 0.05 * lit, lit] }
        }
    };
    scale(out, c.brightness)
}

/// One step of the smoothing towards `target`.
pub fn follow(now: Rgb, target: Rgb, dt: f32, time_constant: f32) -> Rgb {
    mix(now, target, 1.0 - (-dt / time_constant).exp())
}

/// Lamp places as 0..=1 from left to right. Lamps in one column, or with no places, go by their number.
pub fn spread(xs: &[f32]) -> Vec<f32> {
    let (min, max) = xs.iter().fold((f32::MAX, f32::MIN), |(a, b), &x| (a.min(x), b.max(x)));
    let n = xs.len();
    if n > 1 && max - min > 1e-4 {
        xs.iter().map(|x| (x - min) / (max - min)).collect()
    } else {
        (0..n).map(|i| if n > 1 { i as f32 / (n - 1) as f32 } else { 0.0 }).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const C: Config = Config {
        enabled: true, brightness: 1.0, glow: 0.6, police: true, low_health: true, low_health_at: 0.25, swap_sides: false,
    };
    fn game() -> Game {
        Game { playing: true, dead: false, stars: 0, health: 1.0, hour: 12.0 }
    }

    #[test]
    fn the_most_urgent_effect_wins() {
        assert_eq!(mode(&Game::default(), &C), Mode::Menu);
        assert_eq!(mode(&game(), &C), Mode::Glow);
        assert_eq!(mode(&Game { stars: 3, ..game() }, &C), Mode::Police(3));
        assert_eq!(mode(&Game { stars: 3, health: 0.1, ..game() }, &C), Mode::LowHealth);
        assert_eq!(mode(&Game { stars: 3, health: 0.0, dead: true, ..game() }, &C), Mode::Dead);
        assert_eq!(mode(&Game { stars: 3, ..game() }, &Config { police: false, ..C }), Mode::Glow);
    }

    #[test]
    fn police_sides_take_turns() {
        let at = |x, phase| colour(Mode::Police(1), 12.0, x, phase, &C);
        assert!(at(0.0, 0.25)[0] > 0.9 && at(1.0, 0.25) == [0.0; 3]);
        assert!(at(1.0, 0.75)[2] > 0.9 && at(0.0, 0.75) == [0.0; 3]);
        let swapped = Config { swap_sides: true, ..C };
        assert!(colour(Mode::Police(1), 12.0, 1.0, 0.25, &swapped)[0] > 0.9);
    }

    #[test]
    fn flashing_stays_under_three_a_second() {
        for stars in -1..100 {
            assert!(police_rate(stars) <= 2.0);
        }
        assert!(police_rate(5) > police_rate(1));
        assert!(Mode::LowHealth.rate() <= 2.0);
    }

    #[test]
    fn colours_are_always_in_range() {
        for m in [Mode::Menu, Mode::Dead, Mode::LowHealth, Mode::Police(6), Mode::Glow] {
            for h in [-1.0, 0.0, 5.9, 19.5, 23.99, 24.0, 99.0, f32::NAN] {
                for i in 0..200 {
                    let c = colour(m, h, (i % 11) as f32 / 10.0, i as f32 * 0.037, &C);
                    assert!(c.iter().all(|v| (0.0..=1.0).contains(v)), "{m:?} {h} {c:?}");
                }
            }
        }
    }

    #[test]
    fn the_glow_has_no_jumps() {
        let mut last = sky(0.0);
        for i in 1..=2400 {
            let now = sky(i as f32 / 100.0);
            let step = (0..3).map(|k| (now.0[k] - last.0[k]).abs().max((now.1[k] - last.1[k]).abs())).fold(0.0, f32::max);
            assert!(step < 0.02, "at {}", i as f32 / 100.0);
            last = now;
        }
    }

    #[test]
    fn dying_fades_to_black() {
        let mut c = [1.0, 0.5, 0.2];
        for _ in 0..(5.0 / 0.033) as i32 {
            c = follow(c, colour(Mode::Dead, 0.0, 0.5, 0.0, &C), 0.033, Mode::Dead.smoothing());
        }
        assert!(c.iter().all(|v| *v < 0.01));
    }

    #[test]
    fn lamps_spread_out() {
        assert_eq!(spread(&[0.3, 0.1, 0.2]).iter().map(|v| (v * 10.0).round()).collect::<Vec<_>>(), [10.0, 0.0, 5.0]);
        assert_eq!(spread(&[0.0; 3]), [0.0, 0.5, 1.0]);
        assert_eq!(spread(&[0.4]), [0.0]);
        assert!(spread(&[]).is_empty());
    }
}
