//! The voices of an Appel: raw sound, 16 bits, mono, 48 kHz, in frames of
//! 20 ms.

use std::collections::VecDeque;
use std::time::{Duration, Instant};

/// How long a frame lasts, and its size: 960 samples of 2 bytes.
pub const FRAME: Duration = Duration::from_millis(20);
pub const FRAME_BYTES: usize = 1920;

/// The frames a voice waits for before it is heard: what the network's
/// irregularities may take.
const RESERVE: usize = 3;
/// Over it, the voice is late: only the last of it is kept.
const LATE: usize = 10;

/// The mean level from which a frame is a voice, of 32 768.
const VOICE: f64 = 350.0;
/// How long a voice goes on between two words.
const BREATH: Duration = Duration::from_millis(500);

/// The frames received from a Participant, until Claude hears them.
#[derive(Default)]
pub struct Reserve {
    frames: VecDeque<Vec<u8>>,
    flowing: bool,
}

impl Reserve {
    pub fn push(&mut self, frame: Vec<u8>) {
        self.frames.push_back(frame);
        if self.frames.len() > LATE {
            self.frames.drain(..LATE + 1 - RESERVE);
        }
    }

    /// The next frame; `None` while the reserve fills.
    pub fn next(&mut self) -> Option<Vec<u8>> {
        self.flowing = !self.frames.is_empty() && (self.flowing || self.frames.len() >= RESERVE);
        self.flowing.then(|| self.frames.pop_front()).flatten()
    }

    pub fn clear(&mut self) {
        *self = Self::default();
    }
}

/// Whether somebody speaks, by the frames heard.
#[derive(Default)]
pub struct Speech {
    heard: Option<Instant>,
    speaks: bool,
}

impl Speech {
    pub fn hear(&mut self, frame: &[u8]) {
        if level(frame) > VOICE {
            self.heard = Some(Instant::now());
        }
    }

    pub fn stop(&mut self) {
        self.heard = None;
    }

    pub fn speaks(&self) -> bool {
        self.speaks
    }

    /// Looks again; whether it changed.
    pub fn look(&mut self) -> bool {
        let speaks = self.heard.is_some_and(|at| at.elapsed() < BREATH);
        std::mem::replace(&mut self.speaks, speaks) != speaks
    }
}

fn samples(frame: &[u8]) -> impl Iterator<Item = i16> + '_ {
    let (samples, _) = frame.as_chunks();
    samples.iter().map(|sample| i16::from_le_bytes(*sample))
}

fn level(frame: &[u8]) -> f64 {
    let power: f64 = samples(frame).map(|s| f64::from(s).powi(2)).sum();
    (power / (frame.len() / 2).max(1) as f64).sqrt()
}

/// The sum of `voices`; silence without any.
pub fn mix(voices: impl IntoIterator<Item = Vec<u8>>) -> Vec<u8> {
    let mut voices = voices.into_iter();
    let first = voices.next().unwrap_or_else(|| vec![0; FRAME_BYTES]);
    voices.fold(first, |sum, voice| {
        samples(&sum)
            .zip(samples(&voice))
            .flat_map(|(a, b)| a.saturating_add(b).to_le_bytes())
            .collect()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(value: i16) -> Vec<u8> {
        value.to_le_bytes().repeat(FRAME_BYTES / 2)
    }

    #[test]
    fn a_voice_waits_for_its_reserve_then_flows() {
        let mut reserve = Reserve::default();
        reserve.push(frame(1));
        reserve.push(frame(2));
        assert_eq!(reserve.next(), None);
        reserve.push(frame(3));
        for value in [1, 2, 3] {
            assert_eq!(reserve.next(), Some(frame(value)));
        }
        assert_eq!(reserve.next(), None);
        reserve.push(frame(4));
        assert_eq!(reserve.next(), None, "it fills again");
    }

    #[test]
    fn a_late_voice_catches_up() {
        let mut reserve = Reserve::default();
        for value in 0..=LATE as i16 {
            reserve.push(frame(value));
        }
        assert_eq!(reserve.next(), Some(frame((LATE + 1 - RESERVE) as i16)));
    }

    #[test]
    fn only_a_voice_is_speech() {
        let mut speech = Speech::default();
        speech.hear(&frame(100));
        assert!(!speech.look() && !speech.speaks());
        speech.hear(&frame(2_000));
        assert!(speech.look() && speech.speaks());
        speech.hear(&frame(0));
        assert!(!speech.look(), "it goes on between two words");
        speech.stop();
        assert!(speech.look() && !speech.speaks());
    }

    #[test]
    fn voices_add_up_without_wrapping() {
        assert_eq!(mix([]), frame(0));
        assert_eq!(mix([frame(5)]), frame(5));
        assert_eq!(mix([frame(5), frame(-7)]), frame(-2));
        assert_eq!(mix([frame(30_000), frame(30_000)]), frame(i16::MAX));
    }
}
