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
/// Over it, what the network held up came at once: the silences are skipped
/// until the delay is gone.
const FULL: usize = RESERVE + 1;

/// The mean level from which a frame is a voice, of 32 768.
const VOICE: f64 = 350.0;
/// How long a voice goes on between two words.
const BREATH: Duration = Duration::from_millis(500);

/// How long a Mélange too loud takes to come down, in samples (2 ms), and how
/// much of its level it takes back in each frame: all of it in half a second at
/// most.
const ATTACK: usize = 96;
const RELEASE: f32 = 0.04;

/// The samples of a frame.
pub type Frame = Vec<i16>;

/// The frame of these bytes; `None` when they are not one.
pub fn frame(bytes: &[u8]) -> Option<Frame> {
    let (samples, _) = bytes.as_chunks();
    (bytes.len() == FRAME_BYTES).then(|| samples.iter().map(|s| i16::from_le_bytes(*s)).collect())
}

/// The frames received from a voice, until they are heard.
#[derive(Default)]
pub struct Reserve {
    frames: VecDeque<Frame>,
    flowing: bool,
}

impl Reserve {
    pub fn push(&mut self, frame: Frame) {
        if self.frames.len() > FULL && level(&frame) <= VOICE {
            return;
        }
        self.frames.push_back(frame);
        if self.frames.len() > LATE {
            self.frames.drain(..LATE + 1 - RESERVE);
        }
    }

    /// The next frame; `None` while the reserve fills.
    pub fn take(&mut self) -> Option<Frame> {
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
    pub fn hear(&mut self, frame: &[i16]) {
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

fn level(frame: &[i16]) -> f64 {
    let power: f64 = frame.iter().map(|s| f64::from(*s).powi(2)).sum();
    (power / frame.len().max(1) as f64).sqrt()
}

/// Voices added up, before they are brought back to what a frame holds.
#[derive(Clone)]
pub struct Sum(Vec<i32>);

impl Sum {
    pub fn of<'a>(voices: impl IntoIterator<Item = &'a Frame>) -> Self {
        let mut sum = Self(vec![0; FRAME_BYTES / 2]);
        for voice in voices {
            sum.add(voice, 1);
        }
        sum
    }

    pub fn with(mut self, voice: &Frame) -> Self {
        self.add(voice, 1);
        self
    }

    pub fn without(mut self, voice: &Frame) -> Self {
        self.add(voice, -1);
        self
    }

    fn add(&mut self, voice: &Frame, times: i32) {
        for (sum, sample) in self.0.iter_mut().zip(voice) {
            *sum += times * i32::from(*sample);
        }
    }
}

/// Brings a Mélange down when it is too loud for a frame, and back up slowly:
/// cut at the top instead, voices that speak together would crackle.
pub struct Limiter {
    gain: f32,
}

impl Default for Limiter {
    fn default() -> Self {
        Self { gain: 1.0 }
    }
}

impl Limiter {
    /// The bytes of the frame `sum` makes; as it is, when it fits.
    pub fn frame(&mut self, Sum(sum): &Sum) -> Vec<u8> {
        let most = f32::from(i16::MAX);
        let peak = sum.iter().map(|s| s.unsigned_abs()).max().unwrap_or(0) as f32;
        let from = self.gain;
        self.gain = (from + RELEASE).min(1.0).min(most / peak.max(1.0));
        let (to, over) = (self.gain, if self.gain < from { ATTACK } else { sum.len() });
        let samples = sum.iter().enumerate().flat_map(|(at, sample)| {
            let gain = from + (to - from) * ((at + 1) as f32 / over as f32).min(1.0);
            // A cast keeps within the bounds: only the attack goes over them.
            ((*sample as f32 * gain) as i16).to_le_bytes()
        });
        samples.collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(value: i16) -> Frame {
        vec![value; FRAME_BYTES / 2]
    }

    /// The samples of what `limiter` makes of `voices`.
    fn mixed(limiter: &mut Limiter, voices: &[Frame]) -> Frame {
        super::frame(&limiter.frame(&Sum::of(voices))).unwrap()
    }

    #[test]
    fn a_voice_waits_for_its_reserve_then_flows() {
        let mut reserve = Reserve::default();
        reserve.push(frame(1));
        reserve.push(frame(2));
        assert_eq!(reserve.take(), None);
        reserve.push(frame(3));
        for value in [1, 2, 3] {
            assert_eq!(reserve.take(), Some(frame(value)));
        }
        assert_eq!(reserve.take(), None);
        reserve.push(frame(4));
        assert_eq!(reserve.take(), None, "it fills again");
    }

    #[test]
    fn a_late_voice_catches_up() {
        let mut reserve = Reserve::default();
        for value in 0..=LATE as i16 {
            reserve.push(frame(1_000 + value));
        }
        let kept = 1_000 + (LATE + 1 - RESERVE) as i16;
        assert_eq!(reserve.take(), Some(frame(kept)));
    }

    #[test]
    fn a_delay_goes_away_in_the_silences() {
        let mut reserve = Reserve::default();
        for _ in 0..LATE {
            reserve.push(frame(1_000));
        }
        for _ in 0..LATE {
            reserve.push(frame(0));
            assert!(reserve.take().is_some());
        }
        assert_eq!(reserve.frames.len(), FULL);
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
    fn voices_add_up_as_they_are_while_they_fit() {
        let mut limiter = Limiter::default();
        assert_eq!(mixed(&mut limiter, &[]), frame(0));
        assert_eq!(mixed(&mut limiter, &[frame(i16::MAX)]), frame(i16::MAX));
        assert_eq!(mixed(&mut limiter, &[frame(5), frame(-7)]), frame(-2));
        let sum = Sum::of(&[frame(5), frame(-7)]);
        let others = sum.without(&frame(5)).with(&frame(100));
        assert_eq!(super::frame(&limiter.frame(&others)), Some(frame(93)));
    }

    /// Two loud voices keep their shape: brought down, not cut.
    #[test]
    fn voices_too_loud_together_are_not_cut() {
        let wave = |at: usize| (at as f32 * std::f32::consts::TAU / 120.0).sin();
        let loud: Frame = (0..960).map(|at| (wave(at) * 30_000.0) as i16).collect();
        let mut limiter = Limiter::default();
        let first = mixed(&mut limiter, &[loud.clone(), loud.clone()]);
        let next = mixed(&mut limiter, &[loud.clone(), loud.clone()]);
        for (at, heard) in first
            .iter()
            .enumerate()
            .skip(ATTACK)
            .chain(next.iter().enumerate())
        {
            let wanted = wave(at) * f32::from(i16::MAX);
            assert!((f32::from(*heard) - wanted).abs() < 60.0, "{at}: {heard}");
        }
        // Back to itself once one is silent, little by little.
        let after = mixed(&mut limiter, std::slice::from_ref(&loud));
        assert!(after[30].abs() < 20_000);
        for _ in 0..25 {
            mixed(&mut limiter, std::slice::from_ref(&loud));
        }
        assert_eq!(mixed(&mut limiter, std::slice::from_ref(&loud)), loud);
    }

    #[test]
    fn only_20_ms_are_a_frame() {
        assert_eq!(
            super::frame(&[1, 0].repeat(FRAME_BYTES / 2)),
            Some(frame(1))
        );
        assert_eq!(super::frame(&[]), None);
        assert_eq!(super::frame(&[0; FRAME_BYTES + 2]), None);
    }
}
