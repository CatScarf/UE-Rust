/// Scale definitions used by the MIDI note quantizer.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[allow(non_camel_case_types)]
pub enum EMusicalScale {
    #[default]
    Major,
    Minor_Dorian,
    Phrygian,
    Lydian,
    Dominant7th_Mixolydian,
    NaturalMinor_Aeolian,
    HalfDiminished_Locrian,
    Chromatic,
    WholeTone,
    DiminishedWholeTone,
    MajorPentatonic,
    MinorPentatonic,
    Blues,
    Bebop_Major,
    Bebop_Minor,
    Bebop_MinorNumber2,
    Bebop_Dominant,
    HarmonicMajor,
    HarmonicMinor,
    MelodicMinor,
    SixthModeOfHarmonicMinor,
    LydianAugmented,
    LydianDominant,
    Augmented,
    Diminished,
    Diminished_BeginWithHalfStep,
    Diminished_BeginWithWholeStep,
    HalfDiminished_LocrianNumber2,
    Spanish_or_Jewish,
    Hindu,
    Count,
}

/// Scale degrees and optional chord-tone subset for one musical scale.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ScaleDegreeSet {
    scale_degrees: Vec<f32>,
    chord_tones: Vec<f32>,
}

impl ScaleDegreeSet {
    /// Create a scale degree set from scale and chord tone arrays.
    pub fn new(scale_degrees: &[f32], chord_tones: &[f32]) -> Self {
        Self {
            scale_degrees: scale_degrees.to_vec(),
            chord_tones: chord_tones.to_vec(),
        }
    }

    /// Return the chord tones when requested and available, otherwise all scale degrees.
    pub fn get_scale_degree_set(&self, chord_tones_only_if_applicable: bool) -> &[f32] {
        if chord_tones_only_if_applicable && !self.chord_tones.is_empty() {
            &self.chord_tones
        } else {
            &self.scale_degrees
        }
    }
}

/// MIDI note quantization against musical scales and chord tones.
pub struct FMidiNoteQuantizer;

impl FMidiNoteQuantizer {
    /// Quantize a MIDI note against the built-in scale definition.
    pub fn quantize_midi_note(
        in_note: f32,
        in_root: f32,
        scale: EMusicalScale,
        chord_tones_only_if_applicable: bool,
    ) -> f32 {
        let degree_set = scale_degree_set(scale);
        let degrees = degree_set.get_scale_degree_set(chord_tones_only_if_applicable);
        Self::quantize_midi_note_with_scale_degrees(in_note, in_root, degrees, 12.0)
    }

    /// Quantize a MIDI note against an explicit scale degree array.
    pub fn quantize_midi_note_with_scale_degrees(
        in_note: f32,
        in_root: f32,
        scale_degrees: &[f32],
        semitone_scale_range: f32,
    ) -> f32 {
        let note_root_delta = in_note - in_root;
        let clamped_range = semitone_scale_range.max(1.0);
        let note_octave = (note_root_delta / clamped_range).floor();
        let value_to_quant = note_root_delta - (semitone_scale_range * note_octave);
        let quantized_value = Self::quantize_value_to_scale_degree(
            value_to_quant,
            scale_degrees,
            semitone_scale_range,
        );
        (semitone_scale_range * note_octave + quantized_value) + in_root
    }

    /// Quantize a single octave value to the nearest degree or the scale range endpoint.
    pub fn quantize_value_to_scale_degree(
        in_value: f32,
        scale_degrees: &[f32],
        semitone_scale_range: f32,
    ) -> f32 {
        if scale_degrees.is_empty() {
            return in_value;
        }
        let mut quantized_value = semitone_scale_range;
        let mut current_min_delta = (in_value - semitone_scale_range).abs();
        for degree in scale_degrees {
            let new_delta = (in_value - *degree).abs();
            if new_delta < current_min_delta {
                current_min_delta = new_delta;
                quantized_value = *degree;
            }
        }
        quantized_value
    }
}

/// Return the built-in scale and chord-tone definitions for a scale.
pub fn scale_degree_set(scale: EMusicalScale) -> ScaleDegreeSet {
    let (degrees, chord_tones): (&[f32], &[f32]) = match scale {
        EMusicalScale::Major => (
            &[0.0, 2.0, 4.0, 5.0, 7.0, 9.0, 11.0],
            &[0.0, 4.0, 7.0, 11.0],
        ),
        EMusicalScale::Minor_Dorian => (
            &[0.0, 2.0, 3.0, 5.0, 7.0, 9.0, 10.0],
            &[0.0, 3.0, 7.0, 10.0],
        ),
        EMusicalScale::Phrygian => (
            &[0.0, 1.0, 3.0, 5.0, 7.0, 8.0, 10.0],
            &[0.0, 3.0, 7.0, 10.0],
        ),
        EMusicalScale::Lydian => (
            &[0.0, 2.0, 4.0, 6.0, 7.0, 9.0, 11.0],
            &[0.0, 4.0, 7.0, 11.0],
        ),
        EMusicalScale::Dominant7th_Mixolydian => (
            &[0.0, 2.0, 4.0, 5.0, 7.0, 9.0, 10.0],
            &[0.0, 4.0, 7.0, 10.0],
        ),
        EMusicalScale::NaturalMinor_Aeolian => (
            &[0.0, 2.0, 3.0, 5.0, 7.0, 8.0, 10.0],
            &[0.0, 3.0, 7.0, 10.0],
        ),
        EMusicalScale::HalfDiminished_Locrian => (
            &[0.0, 1.0, 3.0, 5.0, 6.0, 8.0, 10.0],
            &[0.0, 3.0, 6.0, 10.0],
        ),
        EMusicalScale::Chromatic => (
            &[0.0, 1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0, 9.0, 10.0, 11.0],
            &[0.0, 2.0, 4.0, 6.0, 8.0, 10.0],
        ),
        EMusicalScale::WholeTone => (&[0.0, 2.0, 4.0, 6.0, 8.0, 10.0], &[0.0, 4.0, 6.0, 10.0]),
        EMusicalScale::DiminishedWholeTone => (
            &[0.0, 1.0, 3.0, 4.0, 6.0, 8.0, 10.0],
            &[0.0, 3.0, 6.0, 10.0],
        ),
        EMusicalScale::MajorPentatonic => (&[0.0, 2.0, 4.0, 7.0, 9.0], &[0.0, 4.0, 7.0]),
        EMusicalScale::MinorPentatonic => (&[0.0, 3.0, 5.0, 7.0, 10.0], &[0.0, 3.0, 7.0, 10.0]),
        EMusicalScale::Blues => (&[0.0, 3.0, 5.0, 6.0, 7.0, 10.0], &[0.0, 3.0, 7.0, 10.0]),
        EMusicalScale::Bebop_Major => (
            &[0.0, 2.0, 4.0, 6.0, 7.0, 8.0, 9.0, 11.0],
            &[0.0, 4.0, 7.0, 11.0],
        ),
        EMusicalScale::Bebop_Minor => (
            &[0.0, 2.0, 3.0, 5.0, 7.0, 8.0, 9.0, 11.0],
            &[0.0, 3.0, 7.0, 11.0],
        ),
        EMusicalScale::Bebop_MinorNumber2 => (
            &[0.0, 2.0, 3.0, 5.0, 7.0, 8.0, 9.0, 11.0],
            &[0.0, 3.0, 7.0, 11.0],
        ),
        EMusicalScale::Bebop_Dominant => (
            &[0.0, 2.0, 4.0, 5.0, 7.0, 9.0, 10.0, 11.0],
            &[0.0, 4.0, 7.0, 11.0],
        ),
        EMusicalScale::HarmonicMajor => (
            &[0.0, 2.0, 4.0, 5.0, 7.0, 8.0, 11.0],
            &[0.0, 4.0, 7.0, 11.0],
        ),
        EMusicalScale::HarmonicMinor => (
            &[0.0, 2.0, 3.0, 5.0, 7.0, 8.0, 11.0],
            &[0.0, 3.0, 7.0, 11.0],
        ),
        EMusicalScale::MelodicMinor => (
            &[0.0, 2.0, 3.0, 5.0, 7.0, 9.0, 11.0],
            &[0.0, 3.0, 7.0, 11.0],
        ),
        EMusicalScale::SixthModeOfHarmonicMinor => (
            &[0.0, 3.0, 4.0, 6.0, 7.0, 9.0, 11.0],
            &[0.0, 4.0, 7.0, 11.0],
        ),
        EMusicalScale::LydianAugmented => (
            &[0.0, 2.0, 4.0, 6.0, 8.0, 9.0, 11.0],
            &[0.0, 4.0, 8.0, 11.0],
        ),
        EMusicalScale::LydianDominant => (
            &[0.0, 2.0, 4.0, 6.0, 7.0, 9.0, 10.0],
            &[0.0, 4.0, 7.0, 10.0],
        ),
        EMusicalScale::Augmented => (&[0.0, 3.0, 4.0, 7.0, 8.0, 11.0], &[0.0, 4.0, 8.0, 11.0]),
        EMusicalScale::Diminished => (
            &[0.0, 2.0, 3.0, 5.0, 6.0, 8.0, 9.0, 11.0],
            &[0.0, 3.0, 6.0, 9.0],
        ),
        EMusicalScale::Diminished_BeginWithHalfStep => (
            &[0.0, 1.0, 3.0, 4.0, 6.0, 7.0, 9.0, 10.0],
            &[0.0, 4.0, 7.0, 10.0],
        ),
        EMusicalScale::Diminished_BeginWithWholeStep => (
            &[0.0, 2.0, 3.0, 5.0, 6.0, 8.0, 9.0, 11.0],
            &[0.0, 3.0, 6.0, 11.0],
        ),
        EMusicalScale::HalfDiminished_LocrianNumber2 => (
            &[0.0, 2.0, 3.0, 5.0, 6.0, 8.0, 10.0],
            &[0.0, 3.0, 6.0, 10.0],
        ),
        EMusicalScale::Spanish_or_Jewish => (
            &[0.0, 1.0, 4.0, 5.0, 7.0, 8.0, 10.0],
            &[0.0, 4.0, 7.0, 10.0],
        ),
        EMusicalScale::Hindu => (
            &[0.0, 2.0, 4.0, 5.0, 7.0, 8.0, 10.0],
            &[0.0, 4.0, 7.0, 10.0],
        ),
        EMusicalScale::Count => (&[], &[]),
    };
    ScaleDegreeSet::new(degrees, chord_tones)
}
