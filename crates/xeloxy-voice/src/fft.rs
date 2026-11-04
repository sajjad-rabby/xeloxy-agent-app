//! FFT based lip sync analysis.
//!
//! [`FftAnalyzer`] turns a window of 16 bit PCM into a [`VisemeFrame`] the
//! avatar can render: a mouth shape derived from loudness and spectral
//! brightness, a normalised spectrum for visualisation, and scalar openness
//! and energy values in the 0..=1 range.

use std::sync::Arc;

use rustfft::num_complex::Complex;
use rustfft::{Fft, FftPlanner};
use xeloxy_core::{Viseme, VisemeFrame};

/// Energy below this level counts as silence.
const SILENCE_ENERGY: f32 = 0.02;
/// Energy below this level (but above silence) keeps the mouth nearly shut.
const QUIET_ENERGY: f32 = 0.15;
/// Energy at or above this level counts as loud speech.
const LOUD_ENERGY: f32 = 0.5;
/// How much of the running loudness peak survives one frame. At the default
/// frame rate this is a release of a few seconds, so a loud syllable sets the
/// scale the quieter speech is measured against.
const PEAK_DECAY: f32 = 0.995;
/// The loudness peak starts here so quiet speech is not amplified into noise.
const PEAK_FLOOR: f32 = 0.1;
/// Normalised spectral centroid at or above this level counts as a bright
/// (sibilant / fricative) sound.
const BRIGHT_CENTROID: f32 = 0.5;
/// Speech energy lives mostly below ~4 kHz, so the centroid is normalised
/// against that band rather than the full Nyquist range.
const CENTROID_REFERENCE_HZ: f32 = 4000.0;
/// Number of spectrum bins returned in every frame.
const SPECTRUM_BINS: usize = 32;

/// Map loudness and spectral brightness onto a mouth shape.
///
/// * low energy -> [`Viseme::Rest`]
/// * very low but non zero energy -> [`Viseme::Closed`]
/// * high energy with a low centroid -> [`Viseme::Open`] (vowels)
/// * high energy with a high centroid -> [`Viseme::Narrow`] (sibilants)
/// * mid energy with a low centroid -> [`Viseme::Round`] (ooh / oh sounds)
/// * mid energy with a high centroid -> [`Viseme::Wide`] (ee / eh sounds)
pub fn viseme_for_energy(openness: f32, spectral_centroid: f32) -> Viseme {
    if openness < SILENCE_ENERGY {
        Viseme::Rest
    } else if openness < QUIET_ENERGY {
        Viseme::Closed
    } else if openness >= LOUD_ENERGY {
        if spectral_centroid < BRIGHT_CENTROID {
            Viseme::Open
        } else {
            Viseme::Narrow
        }
    } else if spectral_centroid < BRIGHT_CENTROID {
        Viseme::Round
    } else {
        Viseme::Wide
    }
}

/// Streaming FFT analyser for lip sync.
///
/// Holds a precomputed forward FFT plan and a Hann window. Call [`FftAnalyzer::analyze`]
/// with successive PCM windows; each call is independent and seek safe.
pub struct FftAnalyzer {
    sample_rate: u32,
    fft_size: usize,
    window: Vec<f32>,
    plan: Arc<dyn Fft<f32>>,
    /// Running loudness peak. The mouth is driven relative to this, so a
    /// quiet speaker gets the same range of motion as a loud one.
    peak: f32,
}

impl FftAnalyzer {
    /// Create an analyser for the given sample rate and FFT size.
    ///
    /// A `fft_size` below 64 is clamped up to 64 so the plan is always valid.
    pub fn new(sample_rate: u32, fft_size: usize) -> Self {
        let fft_size = fft_size.max(64);
        let mut planner = FftPlanner::<f32>::new();
        let plan = planner.plan_fft_forward(fft_size);
        let window: Vec<f32> = (0..fft_size)
            .map(|i| {
                let phase = 2.0 * std::f32::consts::PI * i as f32 / fft_size as f32;
                0.5f32 * (1.0 - phase.cos())
            })
            .collect();
        Self {
            sample_rate,
            fft_size,
            window,
            plan,
            peak: PEAK_FLOOR,
        }
    }

    /// The FFT size actually used (after clamping).
    pub fn fft_size(&self) -> usize {
        self.fft_size
    }

    /// The sample rate the analyser was configured with.
    pub fn sample_rate(&self) -> u32 {
        self.sample_rate
    }

    /// Analyse one window of mono 16 bit PCM.
    ///
    /// Inputs longer than the FFT size use the most recent `fft_size`
    /// samples; shorter inputs are zero padded. Empty input returns a
    /// [`Viseme::Rest`] frame with an empty spectrum.
    pub fn analyze(&mut self, pcm: &[i16]) -> VisemeFrame {
        if pcm.is_empty() {
            return VisemeFrame {
                viseme: Viseme::Rest,
                openness: 0.0,
                energy: 0.0,
                spectrum: Vec::new(),
            };
        }

        let n = self.fft_size;
        let start = pcm.len().saturating_sub(n);
        let tail = &pcm[start..];

        // RMS loudness on the raw (unwindowed) samples, normalised to full scale.
        let mean_square = tail
            .iter()
            .map(|&s| (s as f32 / 32768.0) * (s as f32 / 32768.0))
            .sum::<f32>()
            / tail.len() as f32;
        let energy = mean_square.sqrt().clamp(0.0, 1.0);

        // Adaptive normalisation: attack instantly, release slowly. Speech
        // recorded at any level then spans the full viseme range instead of
        // clustering near the bottom of it.
        if energy > self.peak {
            self.peak = energy;
        } else {
            self.peak = self.peak * PEAK_DECAY + energy * (1.0 - PEAK_DECAY);
        }
        let loudness = if self.peak > 1e-6 {
            (energy / self.peak).clamp(0.0, 1.0)
        } else {
            0.0
        };

        // Windowed forward FFT.
        let mut buffer: Vec<Complex<f32>> = Vec::with_capacity(n);
        for (i, &sample) in tail.iter().enumerate() {
            buffer.push(Complex::new(sample as f32 * self.window[i], 0.0));
        }
        buffer.resize(n, Complex::new(0.0, 0.0));
        self.plan.process(&mut buffer);

        // Magnitude spectrum, normalised to 0..=1 by the strongest bin.
        let bins = n / 2;
        let mut magnitudes: Vec<f32> = buffer[..bins].iter().map(|c| c.norm()).collect();
        let peak = magnitudes.iter().copied().fold(0.0f32, f32::max);
        if peak > 1e-9 {
            for magnitude in &mut magnitudes {
                *magnitude /= peak;
            }
        }

        // Spectral centroid in Hz, then normalised against the speech band.
        let bin_hz = self.sample_rate as f32 / n as f32;
        let mut weighted = 0.0f32;
        let mut total = 0.0f32;
        for (i, &magnitude) in magnitudes.iter().enumerate() {
            weighted += magnitude * (i as f32 * bin_hz);
            total += magnitude;
        }
        let centroid_hz = if total > 1e-9 { weighted / total } else { 0.0 };
        let centroid = (centroid_hz / CENTROID_REFERENCE_HZ).clamp(0.0, 1.0);

        VisemeFrame {
            viseme: viseme_for_energy(loudness, centroid),
            openness: loudness,
            energy,
            spectrum: downsample(&magnitudes, SPECTRUM_BINS),
        }
    }
}

/// Average pool a magnitude spectrum down to `target` bins.
fn downsample(bins: &[f32], target: usize) -> Vec<f32> {
    if bins.is_empty() {
        return vec![0.0; target];
    }
    (0..target)
        .map(|t| {
            let start = t * bins.len() / target;
            let end = (((t + 1) * bins.len()) / target).clamp(start + 1, bins.len());
            let slice = &bins[start..end];
            (slice.iter().sum::<f32>() / slice.len() as f32).clamp(0.0, 1.0)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn silence_maps_to_rest_with_zero_energy() {
        let mut analyzer = FftAnalyzer::new(24000, 1024);
        let frame = analyzer.analyze(&vec![0i16; 1024]);
        assert_eq!(frame.viseme, Viseme::Rest);
        assert!(frame.energy < 0.01, "energy was {}", frame.energy);
        assert!(frame.openness < 0.01);
        assert_eq!(frame.spectrum.len(), 32);
        assert!(frame.spectrum.iter().all(|bin| *bin < 0.01));
    }

    #[test]
    fn loud_sine_maps_to_a_non_rest_viseme() {
        let mut analyzer = FftAnalyzer::new(24000, 1024);
        let sine: Vec<i16> = (0..4096)
            .map(|i| {
                let t = i as f32 / 24000.0;
                (30000.0 * (2.0 * std::f32::consts::PI * 440.0 * t).sin()) as i16
            })
            .collect();
        let frame = analyzer.analyze(&sine);
        assert_ne!(frame.viseme, Viseme::Rest);
        assert!(frame.energy > 0.5, "energy was {}", frame.energy);
        assert!(frame.openness > 0.5);
        assert_eq!(frame.spectrum.len(), 32);
        // A 440 Hz tone is a low, vowel like sound: the mouth should be open.
        assert_eq!(frame.viseme, Viseme::Open);
    }

    #[test]
    fn empty_input_returns_rest_frame_without_panicking() {
        let mut analyzer = FftAnalyzer::new(24000, 1024);
        let frame = analyzer.analyze(&[]);
        assert_eq!(frame.viseme, Viseme::Rest);
        assert_eq!(frame.energy, 0.0);
        assert!(frame.spectrum.is_empty());
    }

    #[test]
    fn short_input_is_zero_padded_and_does_not_panic() {
        let mut analyzer = FftAnalyzer::new(24000, 1024);
        let frame = analyzer.analyze(&[12000, -12000, 12000]);
        assert_eq!(frame.spectrum.len(), 32);
        assert!(frame.energy >= 0.0 && frame.energy <= 1.0);
    }

    #[test]
    fn quiet_speech_still_spans_the_viseme_range() {
        let mut analyzer = FftAnalyzer::new(24000, 1024);
        // A quiet tone: RMS ~0.09, far below the loud threshold. Adaptive
        // normalisation must still open the mouth for it.
        let sine: Vec<i16> = (0..4096)
            .map(|i| {
                let t = i as f32 / 24000.0;
                (4000.0 * (2.0 * std::f32::consts::PI * 440.0 * t).sin()) as i16
            })
            .collect();
        let frame = analyzer.analyze(&sine);
        assert_eq!(frame.viseme, Viseme::Open);
        assert!(frame.openness > 0.5, "openness was {}", frame.openness);
        // The absolute energy stays small; only the mouth is normalised.
        assert!(frame.energy < 0.2, "energy was {}", frame.energy);
    }

    #[test]
    fn viseme_mapping_matches_documented_cases() {
        assert_eq!(viseme_for_energy(0.0, 0.9), Viseme::Rest);
        assert_eq!(viseme_for_energy(0.01, 0.9), Viseme::Rest);
        assert_eq!(viseme_for_energy(0.05, 0.3), Viseme::Closed);
        assert_eq!(viseme_for_energy(0.7, 0.2), Viseme::Open);
        assert_eq!(viseme_for_energy(0.7, 0.8), Viseme::Narrow);
        assert_eq!(viseme_for_energy(0.3, 0.2), Viseme::Round);
        assert_eq!(viseme_for_energy(0.3, 0.8), Viseme::Wide);
    }
}
