use serde::{Deserialize, Serialize};

use crate::message::Message;
use crate::{CoreError, Result};

pub const DEFAULT_BITRATE_KBPS: u16 = 128;
pub const QUALITY_PRESETS_KBPS: [u16; 6] = [64, 96, 128, 160, 192, 256];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BitrateChoice {
    Preset(u16),
    Auto,
    Custom(u16),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BitratePlan {
    pub bitrate_kbps: u16,
    pub source_kbps: Option<u16>,
    pub automatic: bool,
    pub warning_es: Option<String>,
    /// El mismo aviso como clave traducible para la app.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub warning: Option<Message>,
}

pub fn resolve_bitrate(choice: BitrateChoice) -> Result<u16> {
    match choice {
        BitrateChoice::Preset(kbps) if QUALITY_PRESETS_KBPS.contains(&kbps) => Ok(kbps),
        BitrateChoice::Preset(kbps) => Err(CoreError::Ui(
            Message::new("error.invalidPreset")
                .with("value", kbps)
                .es(format!(
                    "Preset de bitrate no válido: {kbps}. Usa 64, 96, 128, 160, 192 o 256 kbps."
                )),
        )),
        BitrateChoice::Auto => Ok(DEFAULT_BITRATE_KBPS),
        BitrateChoice::Custom(kbps) if (64..=256).contains(&kbps) => Ok(kbps),
        BitrateChoice::Custom(kbps) => Err(CoreError::Ui(
            Message::new("error.customBitrate")
                .with("value", kbps)
                .es(format!(
                    "El bitrate personalizado debe estar entre 64 y 256 kbps; se recibió {kbps}."
                )),
        )),
    }
}

pub fn plan_bitrate(
    choice: BitrateChoice,
    source_kbps: Option<u16>,
    source_is_lossless: bool,
    output_is_lossless: bool,
) -> Result<BitratePlan> {
    plan_bitrate_for_channels(
        choice,
        source_kbps,
        source_is_lossless,
        output_is_lossless,
        None,
    )
}

/// Plans an automatic bitrate with a channel-aware default.
/// Explicit quality choices continue to use their selected value.
pub fn plan_bitrate_for_channels(
    choice: BitrateChoice,
    source_kbps: Option<u16>,
    source_is_lossless: bool,
    output_is_lossless: bool,
    source_channels: Option<u32>,
) -> Result<BitratePlan> {
    let requested = resolve_bitrate(choice)?;
    let automatic = choice == BitrateChoice::Auto;
    let mut bitrate_kbps = if automatic {
        let channel_target = match source_channels {
            Some(1) => 64,
            Some(2) => 128,
            Some(3..=4) => 160,
            Some(5..=6) => 192,
            Some(7..=u32::MAX) => 256,
            _ => DEFAULT_BITRATE_KBPS,
        };
        match source_kbps.filter(|_| !source_is_lossless) {
            Some(source) => {
                let source_ceiling = QUALITY_PRESETS_KBPS
                    .into_iter()
                    .filter(|preset| *preset <= source)
                    .max()
                    .unwrap_or(source);
                channel_target.min(source_ceiling)
            }
            None => channel_target,
        }
    } else {
        requested
    };

    let mut warning_es = None;
    let mut warning = None;
    if !output_is_lossless
        && !source_is_lossless
        && let Some(source) = source_kbps
        && bitrate_kbps > source
    {
        let text = format!(
            "El original es de {source} kbps; se limita la salida para no superar su bitrate."
        );
        warning = Some(
            Message::new("warning.bitrateLimited")
                .with("sourceKbps", source)
                .es(&text),
        );
        warning_es = Some(text);
        bitrate_kbps = source;
    }

    Ok(BitratePlan {
        bitrate_kbps,
        source_kbps,
        automatic,
        warning_es,
        warning,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn automatic_caps_to_best_preset_and_never_upsamples_lossy_audio() {
        let plan = plan_bitrate(BitrateChoice::Auto, Some(150), false, false).unwrap();
        assert_eq!(plan.bitrate_kbps, 128);

        let low_rate = plan_bitrate(BitrateChoice::Auto, Some(40), false, false).unwrap();
        assert_eq!(low_rate.bitrate_kbps, 40);
    }

    #[test]
    fn explicit_bitrate_is_limited_with_a_spanish_warning() {
        let plan = plan_bitrate(BitrateChoice::Preset(256), Some(128), false, false).unwrap();
        assert_eq!(plan.bitrate_kbps, 128);
        assert!(plan.warning_es.unwrap().contains("no superar"));
    }

    #[test]
    fn lossless_output_does_not_apply_a_bitrate_limit() {
        let plan = plan_bitrate(BitrateChoice::Preset(256), Some(128), false, true).unwrap();
        assert_eq!(plan.bitrate_kbps, 256);
        assert!(plan.warning_es.is_none());
    }

    #[test]
    fn lossless_sources_do_not_use_a_file_size_bitrate_as_a_cap() {
        let plan = plan_bitrate(BitrateChoice::Preset(192), Some(900), true, false).unwrap();
        assert_eq!(plan.bitrate_kbps, 192);
        assert!(plan.warning_es.is_none());
    }

    #[test]
    fn rejects_custom_quality_outside_the_ui_range() {
        assert!(resolve_bitrate(BitrateChoice::Custom(320)).is_err());
    }

    #[test]
    fn automatic_opus_quality_uses_channel_count_when_source_rate_is_unavailable() {
        for (channels, expected) in [(1, 64), (2, 128), (4, 160), (6, 192), (8, 256)] {
            let plan =
                plan_bitrate_for_channels(BitrateChoice::Auto, None, true, false, Some(channels))
                    .unwrap();
            assert_eq!(plan.bitrate_kbps, expected, "{channels} channels");
        }
    }

    #[test]
    fn automatic_channel_profile_still_respects_known_lossy_source_rate() {
        let plan = plan_bitrate_for_channels(BitrateChoice::Auto, Some(100), false, false, Some(2))
            .unwrap();
        assert_eq!(plan.bitrate_kbps, 96);

        let high_rate =
            plan_bitrate_for_channels(BitrateChoice::Auto, Some(320), false, false, Some(2))
                .unwrap();
        assert_eq!(high_rate.bitrate_kbps, 128);
    }
}
