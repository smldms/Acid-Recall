use super::integer;
use nih_plug::prelude::*;

#[derive(Params)]
pub struct Effects {
    #[id = "dist_on"]
    pub distortion: BoolParam,
    #[id = "shape"]
    pub shape: IntParam,
    #[id = "pcf_on"]
    pub pcf: BoolParam,
    #[id = "pcf_route"]
    pub pcf_route: IntParam,
    #[id = "pcf_freq"]
    pub frequency: IntParam,
    #[id = "pcf_res"]
    pub resonance: IntParam,
    #[id = "pcf_amount"]
    pub amount: IntParam,
    #[id = "pcf_pattern"]
    pub pattern: IntParam,
    #[id = "pcf_decay"]
    pub decay: IntParam,
    #[id = "pcf_lp"]
    pub lowpass: BoolParam,
    #[id = "rev_on"]
    pub reverb: BoolParam,
    #[id = "rev_space"]
    pub space: IntParam,
    #[id = "rev_return"]
    pub return_gain: IntParam,
    #[id = "rev_predelay"]
    pub predelay: IntParam,
    #[id = "rev_lowcut"]
    pub low_cut: IntParam,
    #[id = "rev_highcut"]
    pub high_cut: IntParam,
    #[id = "rev_width"]
    pub width: IntParam,
}

impl Default for Effects {
    fn default() -> Self {
        Self {
            distortion: BoolParam::new("Distortion", true),
            shape: integer("Distortion shape", 0, 127),
            pcf: BoolParam::new("PCF", true),
            pcf_route: integer("PCF machine (0 off, 1-4 machines)", 0, 4),
            frequency: integer("PCF frequency", 70, 127),
            resonance: integer("PCF resonance", 64, 127),
            amount: integer("PCF envelope amount", 40, 127),
            pattern: integer("PCF pattern (0-54)", 24, 54),
            decay: integer("PCF decay", 90, 127),
            lowpass: BoolParam::new("PCF low-pass (off: band-pass)", true),
            reverb: BoolParam::new("Reverb", true),
            space: integer("Reverb space", 1, 3)
                .with_value_to_string(std::sync::Arc::new(|i| super::SPACES[i as usize].into())),
            return_gain: integer("Reverb return", 25, 100).with_unit(" %"),
            predelay: integer("Reverb pre-delay", 18, 200).with_unit(" ms"),
            low_cut: IntParam::new(
                "Reverb low cut",
                140,
                IntRange::Linear { min: 20, max: 2000 },
            )
            .with_unit(" Hz"),
            high_cut: IntParam::new(
                "Reverb high cut",
                10000,
                IntRange::Linear {
                    min: 2000,
                    max: 20000,
                },
            )
            .with_unit(" Hz"),
            width: integer("Reverb stereo width", 100, 200).with_unit(" %"),
        }
    }
}
