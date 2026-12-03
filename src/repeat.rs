use crate::Direction;

/// Timing for auto-repeat while a direction is held down.
#[derive(Clone, Copy, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(default))]
pub struct RepeatConfig {
    /// Seconds between the first step and the start of repetition.
    pub initial_delay: f64,
    /// Seconds between repeated steps once repetition has started.
    pub interval: f64,
}

impl Default for RepeatConfig {
    fn default() -> Self {
        Self {
            initial_delay: 0.4,
            interval: 0.08,
        }
    }
}

/// Turns a held direction into discrete navigation steps: one immediately,
/// then more after [`RepeatConfig::initial_delay`], every
/// [`RepeatConfig::interval`].
#[derive(Clone, Debug, Default)]
pub struct DirectionalRepeat {
    config: RepeatConfig,
    held: Option<Direction>,
    next_step_at: f64,
}

impl DirectionalRepeat {
    pub fn new(config: RepeatConfig) -> Self {
        Self {
            config,
            held: None,
            next_step_at: 0.0,
        }
    }

    pub fn config(&self) -> &RepeatConfig {
        &self.config
    }

    /// The direction being held, as of the last update.
    pub fn held(&self) -> Option<Direction> {
        self.held
    }

    /// Feed the currently held direction (if any) at time `now`, in seconds.
    /// Returns the direction to step in, if a step is due.
    pub fn update(&mut self, held: Option<Direction>, now: f64) -> Option<Direction> {
        let Some(direction) = held else {
            self.held = None;
            return None;
        };

        if self.held != Some(direction) {
            self.held = Some(direction);
            self.next_step_at = now + self.config.initial_delay;
            return Some(direction);
        }

        if now < self.next_step_at {
            return None;
        }
        self.next_step_at += self.config.interval;
        if self.next_step_at <= now {
            // We fell behind (e.g. the app was not polled for a while):
            // emit one step and resynchronise instead of bursting.
            self.next_step_at = now + self.config.interval;
        }
        Some(direction)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Direction::*;

    fn repeat() -> DirectionalRepeat {
        DirectionalRepeat::new(RepeatConfig {
            initial_delay: 0.5,
            interval: 0.1,
        })
    }

    #[test]
    fn steps_immediately_on_press() {
        let mut r = repeat();
        assert_eq!(r.update(Some(Down), 0.0), Some(Down));
        assert_eq!(r.update(Some(Down), 0.01), None);
    }

    #[test]
    fn repeats_after_delay_then_at_interval() {
        let mut r = repeat();
        r.update(Some(Down), 0.0);
        assert_eq!(r.update(Some(Down), 0.49), None);
        assert_eq!(r.update(Some(Down), 0.5), Some(Down));
        assert_eq!(r.update(Some(Down), 0.55), None);
        assert_eq!(r.update(Some(Down), 0.6), Some(Down));
    }

    #[test]
    fn release_and_press_again_steps_again() {
        let mut r = repeat();
        r.update(Some(Left), 0.0);
        assert_eq!(r.update(None, 0.05), None);
        assert_eq!(r.update(Some(Left), 0.1), Some(Left));
    }

    #[test]
    fn changing_direction_steps_immediately() {
        let mut r = repeat();
        r.update(Some(Up), 0.0);
        assert_eq!(r.update(Some(Right), 0.05), Some(Right));
    }

    #[test]
    fn does_not_burst_after_a_stall() {
        let mut r = repeat();
        r.update(Some(Down), 0.0);
        assert_eq!(r.update(Some(Down), 5.0), Some(Down));
        assert_eq!(r.update(Some(Down), 5.01), None);
        assert_eq!(r.update(Some(Down), 5.1), Some(Down));
    }
}
