//! Where the game draws the minimap, from League's own settings file
//! (`Config/game.cfg` in the install folder). The overlay uses it to place
//! the widgets that sit on the minimap.

/// The settings of the `[HUD]` section the overlay needs.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HudSettings {
    /// Minimap size (`MinimapScale`), 0 to 3.
    pub minimap_scale: f32,
    /// The minimap is in the left corner (`FlipMiniMap`).
    pub minimap_left: bool,
    /// The allies' portraits are on the left edge of the screen instead of
    /// above the minimap (`ShowTeamFramesOnLeft`).
    pub team_frames_left: bool,
}

impl Default for HudSettings {
    /// The minimap size the overlay's reference screenshots were taken
    /// with. Used until the settings file has been read.
    fn default() -> Self {
        HudSettings {
            minimap_scale: 2.25,
            minimap_left: false,
            team_frames_left: false,
        }
    }
}

impl HudSettings {
    /// Reads the `[HUD]` section of `game.cfg`. Values that are missing or
    /// not numbers keep their default.
    pub fn parse(text: &str) -> HudSettings {
        let mut hud = HudSettings::default();
        let mut in_hud = false;
        for line in text.lines() {
            let line = line.trim();
            if line.starts_with('[') {
                in_hud = line.eq_ignore_ascii_case("[HUD]");
                continue;
            }
            let Some((key, value)) = line.split_once('=').filter(|_| in_hud) else {
                continue;
            };
            let value = value.trim();
            match key.trim() {
                "MinimapScale" => {
                    if let Some(scale) = value.parse::<f32>().ok().filter(|s| s.is_finite()) {
                        hud.minimap_scale = scale.clamp(0.0, 3.0);
                    }
                }
                "FlipMiniMap" => hud.minimap_left = value == "1",
                "ShowTeamFramesOnLeft" => hud.team_frames_left = value == "1",
                _ => {}
            }
        }
        hud
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_hud_section_only() {
        let text = "[General]\r\nMinimapScale=9\r\n[HUD]\r\nMinimapScale=1.4700\r\n\
                    FlipMiniMap=1\r\nShowTeamFramesOnLeft=1\r\n[Replay]\r\nFlipMiniMap=0\r\n";
        assert_eq!(
            HudSettings::parse(text),
            HudSettings {
                minimap_scale: 1.47,
                minimap_left: true,
                team_frames_left: true,
            }
        );
    }

    #[test]
    fn bad_values_keep_the_default() {
        let default = HudSettings::default();
        assert_eq!(HudSettings::parse(""), default);
        assert_eq!(HudSettings::parse("[HUD]\nMinimapScale=big\n"), default);
        assert_eq!(HudSettings::parse("[HUD]\nMinimapScale=NaN\n"), default);
        assert_eq!(
            HudSettings::parse("[HUD]\nMinimapScale=7\n").minimap_scale,
            3.0
        );
    }
}
