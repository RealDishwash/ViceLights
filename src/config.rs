//! `ViceLights.ini`: `Key=Value` lines. Unknown keys and bad values are ignored.

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Config {
    pub enabled: bool,
    /// Everything, 0..=1.
    pub brightness: f32,
    /// The time-of-day glow, 0..=1.
    pub glow: f32,
    pub police: bool,
    pub low_health: bool,
    /// Health share below which the red pulse starts, 0..=1.
    pub low_health_at: f32,
    pub swap_sides: bool,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            enabled: true,
            brightness: 1.0,
            glow: 0.6,
            police: true,
            low_health: true,
            low_health_at: 0.25,
            swap_sides: false,
        }
    }
}

impl Config {
    pub fn parse(text: &str) -> Self {
        let mut c = Self::default();
        for line in text.trim_start_matches('\u{feff}').lines() {
            let line = line.split([';', '#']).next().unwrap_or("");
            let Some((key, value)) = line.split_once('=') else { continue };
            let Ok(v) = value.trim().parse::<f32>() else { continue };
            if !v.is_finite() {
                continue;
            }
            let (on, share) = (v != 0.0, (v / 100.0).clamp(0.0, 1.0));
            match key.trim().to_ascii_lowercase().as_str() {
                "enabled" => c.enabled = on,
                "brightness" => c.brightness = share,
                "glow" => c.glow = share,
                "police" => c.police = on,
                "lowhealth" => c.low_health = on,
                "lowhealthpercent" => c.low_health_at = share,
                "swapsides" => c.swap_sides = on,
                _ => {}
            }
        }
        c
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_values_and_ignores_nonsense() {
        let c = Config::parse("\u{feff}[Lights]\r\nBrightness = 50 ; half\r\nPolice=0\nGlow=nan\nGlow=900\nWhat=1\nEnabled=yes\n");
        assert_eq!(c, Config { brightness: 0.5, police: false, glow: 1.0, ..Config::default() });
        assert_eq!(Config::parse(""), Config::default());
    }

    #[test]
    fn shipped_file_is_the_defaults() {
        assert_eq!(Config::parse(include_str!("../ViceLights.ini")), Config::default());
    }
}
