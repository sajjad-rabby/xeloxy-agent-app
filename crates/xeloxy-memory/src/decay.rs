//! Confidence decay for remembered facts.

/// Decay a confidence value over time.
///
/// `confidence(t) = confidence_0 * 0.5 ^ (age_hours / (half_life_days * 24))`
///
/// The result is clamped to the 0..=1 range and never drops below `floor`.
pub fn decay_confidence(confidence: f32, age_hours: f32, half_life_days: f32) -> f32 {
    if confidence <= 0.0 {
        return 0.0;
    }
    if half_life_days <= 0.0 {
        return confidence.clamp(0.0, 1.0);
    }
    let half_life_hours = half_life_days * 24.0;
    let factor = 0.5f32.powf(age_hours.max(0.0) / half_life_hours);
    (confidence * factor).clamp(0.0, 1.0)
}

/// Default half life used for ordinary wiki entries.
pub const DEFAULT_HALF_LIFE_DAYS: f32 = 30.0;

/// Decay with the default half life.
pub fn decay_default(confidence: f32, age_hours: f32) -> f32 {
    decay_confidence(confidence, age_hours, DEFAULT_HALF_LIFE_DAYS)
}
