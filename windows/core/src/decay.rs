//! Halving with time, the formula every fading count uses (from Nook's `services::attention`).

/// `value` after `elapsed` seconds, halving every `half_life`; time running backwards fades nothing.
pub fn decay(value: f64, elapsed: f64, half_life: f64) -> f64 {
    if half_life <= 0.0 {
        return value;
    }
    value * 0.5f64.powf(elapsed.max(0.0) / half_life)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn halves() {
        assert_eq!(decay(8.0, 10.0, 10.0), 4.0);
        assert_eq!(decay(8.0, -5.0, 10.0), 8.0);
        assert_eq!(decay(8.0, 5.0, 0.0), 8.0);
    }
}
