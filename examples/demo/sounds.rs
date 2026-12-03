//! The demo's feedback sounds: short synthesized tones, one per kind of
//! feedback event. egui-pad only reports the events; playing them is the
//! app's job, here with rodio on the desktop and Web Audio in the browser.

use egui_pad::Feedback;

/// A note: frequency in Hz, length in milliseconds.
type Note = (f32, u64);

/// The tones of each feedback event.
fn notes(feedback: Feedback) -> &'static [Note] {
    match feedback {
        Feedback::Moved => &[(880.0, 30)],
        Feedback::Repeated => &[(880.0, 18)],
        Feedback::Activated => &[(660.0, 40), (990.0, 60)],
        Feedback::Back => &[(990.0, 40), (660.0, 60)],
        Feedback::Menu | Feedback::View => &[(523.0, 35), (784.0, 35), (1047.0, 50)],
        Feedback::PreviousTab => &[(740.0, 30), (587.0, 45)],
        Feedback::NextTab => &[(587.0, 30), (740.0, 45)],
    }
}

/// How loud the tones are, 0..=1.
const VOLUME: f32 = 0.12;

pub struct Sounds {
    pub enabled: bool,
    output: Option<backend::Output>,
}

impl Sounds {
    pub fn new() -> Self {
        Self {
            enabled: true,
            output: None,
        }
    }

    pub fn play(&mut self, feedback: Feedback) {
        if !self.enabled {
            return;
        }
        // Opened on first use: in the browser audio may only start after
        // the user interacted with the page.
        if self.output.is_none() {
            self.output = backend::Output::open();
        }
        if let Some(output) = &self.output {
            output.play(notes(feedback));
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
mod backend {
    use std::time::Duration;

    use rodio::{DeviceSinkBuilder, MixerDeviceSink, Source, source::SineWave};

    use super::{Note, VOLUME};

    pub struct Output(MixerDeviceSink);

    impl Output {
        pub fn open() -> Option<Self> {
            let mut sink = DeviceSinkBuilder::open_default_sink().ok()?;
            sink.log_on_drop(false);
            Some(Self(sink))
        }

        pub fn play(&self, notes: &[Note]) {
            let mut start = Duration::ZERO;
            for &(frequency, ms) in notes {
                let length = Duration::from_millis(ms);
                let tone = SineWave::new(frequency)
                    .take_duration(length)
                    .fade_out(length)
                    .amplify(VOLUME)
                    .delay(start);
                self.0.mixer().add(tone);
                start += length;
            }
        }
    }
}

#[cfg(target_arch = "wasm32")]
mod backend {
    use web_sys::{AudioContext, OscillatorType};

    use super::{Note, VOLUME};

    pub struct Output(AudioContext);

    impl Output {
        pub fn open() -> Option<Self> {
            AudioContext::new().ok().map(Self)
        }

        pub fn play(&self, notes: &[Note]) {
            let ctx = &self.0;
            // Browsers start it suspended until the user interacts with the
            // page (a click or a key; gamepad buttons do not count).
            let _ = ctx.resume();
            let mut start = ctx.current_time();
            for &(frequency, ms) in notes {
                let length = ms as f64 / 1000.0;
                let (Ok(oscillator), Ok(gain)) = (ctx.create_oscillator(), ctx.create_gain())
                else {
                    return;
                };
                oscillator.set_type(OscillatorType::Sine);
                oscillator.frequency().set_value(frequency);
                let volume = gain.gain();
                let _ = volume.set_value_at_time(VOLUME, start);
                let _ = volume.linear_ramp_to_value_at_time(0.0, start + length);
                let _ = oscillator.connect_with_audio_node(&gain);
                let _ = gain.connect_with_audio_node(&ctx.destination());
                let _ = oscillator.start_with_when(start);
                let _ = oscillator.stop_with_when(start + length);
                start += length;
            }
        }
    }
}
