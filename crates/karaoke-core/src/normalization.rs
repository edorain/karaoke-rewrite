//! Shared leveling parameters in tenths of a decibel or whole seconds.

/// Host-adjustable normalization parameters.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct NormalizationSettings {
    /// Target loudness in tenths of a LUFS.
    pub target: i32,
    /// Maximum positive gain in tenths of a dB.
    pub boost: i32,
    /// Maximum attenuation in tenths of a dB.
    pub reduction: i32,
    /// Quiet threshold in tenths of a LUFS.
    pub quiet: i32,
    /// Limiter ceiling in tenths of a dBTP.
    pub peak: i32,
    /// Centered smoothing window in seconds.
    pub smoothing: i32,
}

impl Default for NormalizationSettings {
    fn default() -> Self {
        Self::DEFAULT
    }
}

impl NormalizationSettings {
    /// Approved default parameters.
    pub const DEFAULT: Self = Self {
        target: -180,
        boost: 60,
        reduction: 120,
        quiet: -450,
        peak: -20,
        smoothing: 7,
    };
}

/// One adjustable normalization setting.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum NormalizationParameter {
    /// Target loudness.
    Target,
    /// Maximum boost.
    Boost,
    /// Maximum reduction.
    Reduction,
    /// Quiet threshold.
    Quiet,
    /// True peak ceiling.
    Peak,
    /// Smoothing window.
    Smoothing,
}

impl NormalizationSettings {
    /// Checks the approved range and step for every setting.
    #[must_use]
    pub fn valid(self) -> bool {
        (-240..=-120).contains(&self.target)
            && (0..=120).contains(&self.boost)
            && (0..=240).contains(&self.reduction)
            && (-600..=-300).contains(&self.quiet)
            && (-60..=-10).contains(&self.peak)
            && [
                self.target,
                self.boost,
                self.reduction,
                self.quiet,
                self.peak,
            ]
            .iter()
            .all(|value| value % 5_i32 == 0_i32)
            && (1..=21).contains(&self.smoothing)
            && self.smoothing % 2 == 1
    }

    /// Changes one parameter if its value is valid.
    #[must_use]
    pub fn changed(mut self, parameter: NormalizationParameter, value: i32) -> Option<Self> {
        match parameter {
            NormalizationParameter::Target => self.target = value,
            NormalizationParameter::Boost => self.boost = value,
            NormalizationParameter::Reduction => self.reduction = value,
            NormalizationParameter::Quiet => self.quiet = value,
            NormalizationParameter::Peak => self.peak = value,
            NormalizationParameter::Smoothing => self.smoothing = value,
        }
        self.valid().then_some(self)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_parameter_accepts_exactly_the_approved_steps_and_bounds() {
        let defaults = NormalizationSettings::default();
        assert!(defaults.valid());
        let parameters = [
            (NormalizationParameter::Target, -240_i32, -120_i32, 5_i32),
            (NormalizationParameter::Boost, 0_i32, 120_i32, 5_i32),
            (NormalizationParameter::Reduction, 0_i32, 240_i32, 5_i32),
            (NormalizationParameter::Quiet, -600_i32, -300_i32, 5_i32),
            (NormalizationParameter::Peak, -60_i32, -10_i32, 5_i32),
            (NormalizationParameter::Smoothing, 1_i32, 21_i32, 2_i32),
        ];
        for (parameter, min, max, step) in parameters {
            for value in -700_i32..=300_i32 {
                let accepted = value >= min && value <= max && (value - min) % step == 0_i32;
                assert_eq!(defaults.changed(parameter, value).is_some(), accepted);
            }
        }
    }
}
