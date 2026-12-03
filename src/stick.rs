use crate::Direction;

/// Thresholds for reading an analog stick as a direction.
#[derive(Clone, Copy, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(default))]
pub struct StickConfig {
    /// How far the stick must be pushed (0..=1) to start a direction.
    pub press_threshold: f32,
    /// How far back it must return (0..=1) to release it. Lower than
    /// `press_threshold`, so a stick resting near the edge does not flicker.
    pub release_threshold: f32,
}

impl Default for StickConfig {
    fn default() -> Self {
        Self {
            press_threshold: 0.5,
            release_threshold: 0.35,
        }
    }
}

/// Reads an analog stick as a direction.
///
/// `x` grows to the right and `y` grows **up** (the convention of gilrs and
/// most gamepad APIs). `previous` is the value returned last time, used for
/// hysteresis.
pub fn stick_direction(
    x: f32,
    y: f32,
    previous: Option<Direction>,
    config: &StickConfig,
) -> Option<Direction> {
    let (dominant, magnitude) = if x.abs() >= y.abs() {
        let dir = if x >= 0.0 { Direction::Right } else { Direction::Left };
        (dir, x.abs())
    } else {
        let dir = if y >= 0.0 { Direction::Up } else { Direction::Down };
        (dir, y.abs())
    };

    let threshold = if previous == Some(dominant) {
        config.release_threshold
    } else {
        config.press_threshold
    };

    (magnitude >= threshold).then_some(dominant)
}

#[cfg(test)]
mod tests {
    use super::*;
    use Direction::*;

    const CFG: StickConfig = StickConfig {
        press_threshold: 0.5,
        release_threshold: 0.3,
    };

    #[test]
    fn centered_is_none() {
        assert_eq!(stick_direction(0.1, -0.2, None, &CFG), None);
    }

    #[test]
    fn y_up_is_up() {
        assert_eq!(stick_direction(0.0, 0.9, None, &CFG), Some(Up));
        assert_eq!(stick_direction(0.0, -0.9, None, &CFG), Some(Down));
    }

    #[test]
    fn dominant_axis_wins() {
        assert_eq!(stick_direction(0.8, 0.6, None, &CFG), Some(Right));
        assert_eq!(stick_direction(-0.4, -0.7, None, &CFG), Some(Down));
    }

    #[test]
    fn hysteresis_keeps_direction_until_release_threshold() {
        assert_eq!(stick_direction(0.4, 0.0, None, &CFG), None);
        assert_eq!(stick_direction(0.4, 0.0, Some(Right), &CFG), Some(Right));
        assert_eq!(stick_direction(0.2, 0.0, Some(Right), &CFG), None);
    }
}
