//! Validated units for independent pitch and tempo adjustment.

/// Pitch shift in whole semitones, between -6 and +6.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct Semitones(i8);

impl Semitones {
    /// No pitch shift.
    pub const NEUTRAL: Self = Self(0);

    /// Validates the approved pitch range.
    #[must_use]
    pub const fn new(value: i8) -> Option<Self> {
        if value >= -6 && value <= 6 {
            Some(Self(value))
        } else {
            None
        }
    }

    /// Returns the signed number of semitones.
    #[must_use]
    pub const fn get(self) -> i8 {
        self.0
    }
}

/// Playback tempo as a whole percentage, between 75 and 125.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Tempo(u8);

impl Tempo {
    /// Original playback speed.
    pub const NORMAL: Self = Self(100);

    /// Validates the approved tempo range.
    #[must_use]
    pub const fn new(percent: u8) -> Option<Self> {
        if percent >= 75 && percent <= 125 {
            Some(Self(percent))
        } else {
            None
        }
    }

    /// Returns the percentage of original speed.
    #[must_use]
    pub const fn get(self) -> u8 {
        self.0
    }
}

impl Default for Tempo {
    fn default() -> Self {
        Self::NORMAL
    }
}

/// A request changes just one setting, preserving the other.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PitchTempoChange {
    /// Adjust the musical key.
    Pitch(Semitones),
    /// Adjust the playback rate while preserving pitch.
    Tempo(Tempo),
    /// Adjust video timing relative to audio.
    VideoOffset(VideoOffset),
    /// Select a subtitle track, or turn subtitles off.
    Subtitle(SubtitleChoice),
    /// Adjust lyric timing for the selected track.
    LyricOffset(SubtitleChoice, LyricOffset),
}

/// Signed video timing relative to audio, in 50 ms increments.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct VideoOffset(i16);

impl VideoOffset {
    /// Original audio/video timing.
    pub const NEUTRAL: Self = Self(0);

    /// Validates the approved range and step size.
    #[must_use]
    pub const fn new(milliseconds: i16) -> Option<Self> {
        if milliseconds >= -2000 && milliseconds <= 2000 && milliseconds % 50 == 0 {
            Some(Self(milliseconds))
        } else {
            None
        }
    }

    /// Signed video offset in milliseconds; positive values delay video.
    #[must_use]
    pub const fn get(self) -> i16 {
        self.0
    }
}

/// Subtitle track ID for the current generation. Zero means Off.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct SubtitleChoice(u32);

impl SubtitleChoice {
    /// Creates an engine track choice. Admission checks the current track list.
    #[must_use]
    pub const fn new(id: u32) -> Self {
        Self(id)
    }

    /// Returns the track ID, or zero for Off.
    #[must_use]
    pub const fn get(self) -> u32 {
        self.0
    }
}

/// Signed lyric timing in 50 ms increments, independent of video timing.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct LyricOffset(i16);

impl LyricOffset {
    /// Original subtitle timing.
    pub const NEUTRAL: Self = Self(0);

    /// Validates a signed offset between -2000 and +2000 ms.
    #[must_use]
    pub const fn new(milliseconds: i16) -> Option<Self> {
        if VideoOffset::new(milliseconds).is_some() {
            Some(Self(milliseconds))
        } else {
            None
        }
    }

    /// Signed offset in milliseconds; positive values display lyrics later.
    #[must_use]
    pub const fn get(self) -> i16 {
        self.0
    }
}
