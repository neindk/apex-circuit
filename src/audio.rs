//! All sound in the game is synthesised at startup and stored as in-memory WAVs:
//! an original synthwave loop, an engine loop and a set of UI/gameplay effects.

use std::f32::consts::TAU;
use std::sync::Arc;

use bevy::audio::{AudioSource, Volume};
use bevy::prelude::*;

use crate::car::Car;
use crate::race::{GameState, Paused, RacePhase, RaceState, SfxEvent};
use crate::util::Rng32;

const SFX_RATE: u32 = 44_100;
const MUSIC_RATE: u32 = 22_050;

#[derive(Resource)]
pub struct GameAudio {
    pub countdown: Handle<AudioSource>,
    pub go: Handle<AudioSource>,
    pub lap: Handle<AudioSource>,
    pub final_lap: Handle<AudioSource>,
    pub finish: Handle<AudioSource>,
    pub win: Handle<AudioSource>,
    pub boost: Handle<AudioSource>,
    pub pad: Handle<AudioSource>,
    pub crash: Handle<AudioSource>,
    pub click: Handle<AudioSource>,
    pub back: Handle<AudioSource>,
}

#[derive(Resource, Default)]
pub struct AudioMuted(pub bool);

#[derive(Component)]
pub struct MusicAudio;

#[derive(Component)]
pub struct EngineAudio;

// ---------------------------------------------------------------------------
// WAV encoding and synthesis helpers
// ---------------------------------------------------------------------------

fn encode_wav(samples: &[f32], sample_rate: u32) -> Vec<u8> {
    let data_len = (samples.len() * 2) as u32;
    let mut out = Vec::with_capacity(44 + data_len as usize);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(36 + data_len).to_le_bytes());
    out.extend_from_slice(b"WAVE");
    out.extend_from_slice(b"fmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes()); // PCM
    out.extend_from_slice(&1u16.to_le_bytes()); // mono
    out.extend_from_slice(&sample_rate.to_le_bytes());
    out.extend_from_slice(&(sample_rate * 2).to_le_bytes());
    out.extend_from_slice(&2u16.to_le_bytes());
    out.extend_from_slice(&16u16.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&data_len.to_le_bytes());
    for &s in samples {
        let v = (s.clamp(-1.0, 1.0) * 32767.0) as i16;
        out.extend_from_slice(&v.to_le_bytes());
    }
    out
}

fn audio_source(samples: &[f32], sample_rate: u32) -> AudioSource {
    AudioSource {
        bytes: Arc::from(encode_wav(samples, sample_rate)),
    }
}

#[inline]
fn midi(note: f32) -> f32 {
    440.0 * 2.0f32.powf((note - 69.0) / 12.0)
}

/// Naive sawtooth from a phase in turns (0..1).
#[inline]
fn saw(phase: f32) -> f32 {
    2.0 * (phase - phase.floor()) - 1.0
}

fn envelope(t: f32, dur: f32, attack: f32, release: f32) -> f32 {
    if t < 0.0 || t > dur {
        return 0.0;
    }
    let a = if attack > 0.0 {
        (t / attack).min(1.0)
    } else {
        1.0
    };
    let r = if release > 0.0 {
        ((dur - t) / release).clamp(0.0, 1.0)
    } else {
        1.0
    };
    a * r
}

fn tone(freq: f32, dur: f32, amplitude: f32, attack: f32, decay: f32, release: f32) -> Vec<f32> {
    let len = (dur * SFX_RATE as f32) as usize;
    let mut out = Vec::with_capacity(len);
    for i in 0..len {
        let t = i as f32 / SFX_RATE as f32;
        let phase = freq * t;
        let raw = (phase * TAU).sin() + 0.25 * (phase * 2.0 * TAU).sin();
        let mut env = envelope(t, dur, attack, release);
        if decay > 0.0 {
            env *= (-t * decay).exp();
        }
        out.push(raw * env * amplitude);
    }
    out
}

fn sequence(notes: &[(f32, f32)], amplitude: f32) -> Vec<f32> {
    let total: f32 = notes.iter().map(|(_, d)| *d).sum();
    let mut out = vec![0.0f32; (total * SFX_RATE as f32) as usize];
    let mut cursor = 0usize;
    for &(freq, dur) in notes {
        let note = tone(freq, dur, amplitude, 0.006, 5.5, 0.04);
        for (i, s) in note.iter().enumerate() {
            if cursor + i < out.len() {
                out[cursor + i] += s;
            }
        }
        cursor += (dur * SFX_RATE as f32) as usize;
    }
    out
}

fn normalize(samples: &mut [f32], peak: f32) {
    let max = samples
        .iter()
        .fold(0.0f32, |m, s| if s.abs() > m { s.abs() } else { m });
    if max > 0.0001 {
        let k = peak / max;
        for s in samples.iter_mut() {
            *s *= k;
        }
    }
}

fn make_beep(freq: f32, dur: f32, amp: f32) -> Vec<f32> {
    tone(freq, dur, amp, 0.004, 3.0, 0.03)
}

fn make_boost_whoosh() -> Vec<f32> {
    let dur = 0.55f32;
    let len = (dur * SFX_RATE as f32) as usize;
    let mut out = Vec::with_capacity(len);
    let mut rng = Rng32::new(0xB0057);
    let mut lp = 0.0f32;
    let mut phase = 0.0f32;
    for i in 0..len {
        let t = i as f32 / SFX_RATE as f32;
        let k = t / dur;
        let noise = rng.range(-1.0, 1.0);
        lp += (noise - lp) * 0.18;
        let hp = noise - lp;
        let sweep_freq = 180.0 + 900.0 * k + 80.0 * (t * 28.0).sin();
        phase += sweep_freq / SFX_RATE as f32;
        let sweep = (phase * TAU).sin() + 0.3 * saw(phase * 2.0);
        let env = (k * 18.0).min(1.0) * (1.0 - k).powf(1.4);
        out.push((hp * 0.55 + sweep * 0.55) * env);
    }
    normalize(&mut out, 0.72);
    out
}

fn make_pad_chime() -> Vec<f32> {
    let notes = [
        (midi(81.0), 0.075),
        (midi(88.0), 0.075),
        (midi(93.0), 0.10),
        (midi(96.0), 0.14),
    ];
    sequence(&notes, 0.6)
}

fn make_crash() -> Vec<f32> {
    let dur = 0.42f32;
    let len = (dur * SFX_RATE as f32) as usize;
    let mut out = Vec::with_capacity(len);
    let mut rng = Rng32::new(0xC4A5);
    let mut lp = 0.0f32;
    let mut phase = 0.0f32;
    for i in 0..len {
        let t = i as f32 / SFX_RATE as f32;
        let noise = rng.range(-1.0, 1.0);
        lp += (noise - lp) * 0.22;
        let hp = noise - lp;
        let f = 135.0 * (-t * 16.0).exp() + 42.0;
        phase += f / SFX_RATE as f32;
        let thump = (phase * TAU).sin();
        let env = (-t * 9.0).exp();
        out.push((thump * 0.9 + hp * 0.35 * (-t * 16.0).exp()) * env);
    }
    normalize(&mut out, 0.85);
    out
}

fn make_click(freq: f32, dur: f32) -> Vec<f32> {
    tone(freq, dur, 0.55, 0.002, 20.0, 0.015)
}

/// A seamless one-second engine loop: integer-Hz harmonics with a gritty edge.
fn make_engine_loop() -> Vec<f32> {
    let len = MUSIC_RATE as usize;
    let mut out = Vec::with_capacity(len);
    for i in 0..len {
        let t = i as f32 / MUSIC_RATE as f32;
        let mut x = 0.0;
        for (mult, amp) in [
            (1.0, 1.0),
            (2.0, 0.55),
            (3.0, 0.4),
            (4.0, 0.22),
            (6.0, 0.13),
            (8.0, 0.07),
        ] {
            let phase = 52.0 * mult * t;
            x += amp * saw(phase);
        }
        x += 0.35 * (26.0 * t * TAU).sin();
        out.push((x * 0.42).tanh() * 0.8);
    }
    out
}

/// Original synthwave loop: 8 bars at 112 BPM, A minor (Am - F - C - G).
fn make_music_loop() -> Vec<f32> {
    let bpm = 112.0f32;
    let beat = 60.0 / bpm;
    let bars = 8usize;
    let total_beats = (bars * 4) as f32;
    let len = (total_beats * beat * MUSIC_RATE as f32).round() as usize;
    let mut buf = vec![0.0f32; len];
    let mut rng = Rng32::new(0x51A7_0AA1);

    let add = |buf: &mut [f32], start_beat: f32, samples: &[f32], gain: f32| {
        let start = (start_beat * beat * MUSIC_RATE as f32).round() as isize;
        let n = buf.len() as isize;
        for (i, &s) in samples.iter().enumerate() {
            let idx = (start + i as isize).rem_euclid(n) as usize;
            buf[idx] += s * gain;
        }
    };

    let chords: [([f32; 3], f32); 4] = [
        ([57.0, 60.0, 64.0], 33.0), // Am
        ([53.0, 57.0, 60.0], 29.0), // F
        ([60.0, 64.0, 67.0], 36.0), // C
        ([55.0, 59.0, 62.0], 31.0), // G
    ];

    // Pre-render one-shot drum sounds.
    let kick = {
        let dur = 0.28f32;
        let n = (dur * MUSIC_RATE as f32) as usize;
        let mut v = Vec::with_capacity(n);
        for i in 0..n {
            let t = i as f32 / MUSIC_RATE as f32;
            let f = 132.0 * (-t * 32.0).exp() + 43.0;
            let env = (-t * 12.0).exp() * (t * 900.0).min(1.0);
            v.push((f * t * TAU).sin() * env);
        }
        v
    };
    let snare = {
        let dur = 0.19f32;
        let n = (dur * MUSIC_RATE as f32) as usize;
        let mut v = Vec::with_capacity(n);
        let mut lp = 0.0f32;
        for i in 0..n {
            let t = i as f32 / MUSIC_RATE as f32;
            let noise = rng.range(-1.0, 1.0);
            lp += (noise - lp) * 0.3;
            let hp = noise - lp;
            let env = (-t * 24.0).exp();
            let tone = (190.0 * t * TAU).sin() * (-t * 30.0).exp() * 0.5;
            v.push((hp * 0.8 + tone) * env);
        }
        v
    };
    let hat = {
        let dur = 0.055f32;
        let n = (dur * MUSIC_RATE as f32) as usize;
        let mut v = Vec::with_capacity(n);
        let mut prev = 0.0f32;
        for i in 0..n {
            let t = i as f32 / MUSIC_RATE as f32;
            let noise = rng.range(-1.0, 1.0);
            let hp = noise - prev;
            prev = noise;
            v.push(hp * (-t * 70.0).exp());
        }
        v
    };

    // Drums.
    for b in 0..(bars * 4) {
        let beat_pos = b as f32;
        add(&mut buf, beat_pos, &kick, 0.62);
        if b % 4 == 1 || b % 4 == 3 {
            add(&mut buf, beat_pos, &snare, 0.26);
        }
        add(&mut buf, beat_pos + 0.5, &hat, 0.10);
        if b % 2 == 1 {
            add(&mut buf, beat_pos + 0.75, &hat, 0.055);
        }
    }

    // Chord pads, bass and arpeggio.
    for bar_pair in 0..4usize {
        let (chord, bass_root) = chords[bar_pair];
        let start_beat = (bar_pair * 8) as f32;
        let chord_dur = 8.0 * beat;

        // Pad: soft saw/sine blend with slow attack and release, wrapped per chord.
        let pad_len = (chord_dur * MUSIC_RATE as f32) as usize;
        let mut pad = vec![0.0f32; pad_len];
        for (ni, note) in chord.iter().enumerate() {
            let f = midi(*note);
            for (i, s) in pad.iter_mut().enumerate() {
                let t = i as f32 / MUSIC_RATE as f32;
                let detune = 1.0 + (ni as f32 - 1.0) * 0.0025;
                let phase = f * detune * t;
                let raw = (phase * TAU).sin() * 0.7 + saw(phase) * 0.18;
                *s += raw;
            }
        }
        for (i, s) in pad.iter_mut().enumerate() {
            let t = i as f32 / MUSIC_RATE as f32;
            *s *= envelope(t, chord_dur, 0.5, 0.7) * 0.085;
        }
        add(&mut buf, start_beat, &pad, 1.0);

        // Bass: eighth-note pulse with an octave pop.
        let pattern = [0.0f32, 0.0, 12.0, 0.0, 0.0, 0.0, 12.0, 0.0];
        for bar in 0..2usize {
            for step in 0..8usize {
                let note = bass_root + pattern[step];
                let f = midi(note);
                let dur = beat * 0.5;
                let n = (dur * MUSIC_RATE as f32) as usize;
                let mut v = Vec::with_capacity(n);
                for i in 0..n {
                    let t = i as f32 / MUSIC_RATE as f32;
                    let phase = f * t;
                    let raw = saw(phase) * 0.55 + (phase * TAU).sin() * 0.6;
                    let env = (t * 500.0).min(1.0) * (-t * 6.0).exp() * envelope(t, dur, 0.0, 0.02);
                    v.push(raw * env);
                }
                let at = start_beat + (bar * 4) as f32 + step as f32 * 0.5;
                add(&mut buf, at, &v, 0.30);
            }
        }

        // Arpeggio: sixteenth-note plucks climbing through the chord.
        let arp_notes = [
            chord[0] + 12.0,
            chord[1] + 12.0,
            chord[2] + 12.0,
            chord[1] + 12.0,
            chord[0] + 24.0,
            chord[2] + 12.0,
            chord[1] + 12.0,
            chord[2] + 12.0,
        ];
        for step in 0..32usize {
            let note = arp_notes[step % arp_notes.len()];
            let f = midi(note);
            let dur = beat * 0.25;
            let n = ((dur + 0.12) * MUSIC_RATE as f32) as usize;
            let mut v = Vec::with_capacity(n);
            for i in 0..n {
                let t = i as f32 / MUSIC_RATE as f32;
                let phase = f * t;
                let raw = (phase * TAU).sin() * 0.65 + saw(phase * 1.003) * 0.22;
                v.push(raw * (-t * 15.0).exp() * (t * 700.0).min(1.0));
            }
            let at = start_beat + step as f32 * 0.25;
            add(&mut buf, at, &v, 0.15);
        }
    }

    // Glue and soft-clip the mix.
    for s in buf.iter_mut() {
        *s = (*s * 1.05).tanh() * 0.82;
    }
    buf
}

// ---------------------------------------------------------------------------
// Setup and runtime systems
// ---------------------------------------------------------------------------

pub fn setup_audio(mut commands: Commands, mut sources: ResMut<Assets<AudioSource>>) {
    let mut add = |samples: Vec<f32>, rate: u32| sources.add(audio_source(&samples, rate));

    let countdown = add(make_beep(660.0, 0.15, 0.5), SFX_RATE);
    let go = add(make_beep(990.0, 0.5, 0.55), SFX_RATE);
    let lap = add(
        sequence(&[(midi(81.0), 0.11), (midi(88.0), 0.22)], 0.5),
        SFX_RATE,
    );
    let final_lap = add(
        sequence(
            &[(midi(76.0), 0.1), (midi(81.0), 0.1), (midi(88.0), 0.28)],
            0.5,
        ),
        SFX_RATE,
    );
    let finish = add(
        sequence(
            &[
                (midi(72.0), 0.13),
                (midi(76.0), 0.13),
                (midi(79.0), 0.13),
                (midi(84.0), 0.3),
            ],
            0.5,
        ),
        SFX_RATE,
    );
    let win = add(
        sequence(
            &[
                (midi(72.0), 0.12),
                (midi(76.0), 0.12),
                (midi(79.0), 0.12),
                (midi(84.0), 0.16),
                (midi(79.0), 0.1),
                (midi(84.0), 0.16),
                (midi(88.0), 0.45),
            ],
            0.52,
        ),
        SFX_RATE,
    );
    let boost = add(make_boost_whoosh(), SFX_RATE);
    let pad = add(make_pad_chime(), SFX_RATE);
    let crash = add(make_crash(), SFX_RATE);
    let click = add(make_click(1150.0, 0.055), SFX_RATE);
    let back = add(make_click(520.0, 0.085), SFX_RATE);

    let music_handle = sources.add(audio_source(&make_music_loop(), MUSIC_RATE));
    let engine_handle = sources.add(audio_source(&make_engine_loop(), MUSIC_RATE));

    commands.insert_resource(GameAudio {
        countdown,
        go,
        lap,
        final_lap,
        finish,
        win,
        boost,
        pad,
        crash,
        click,
        back,
    });

    commands.spawn((
        AudioPlayer::new(music_handle),
        PlaybackSettings::LOOP.with_volume(Volume::Linear(0.0)),
        MusicAudio,
    ));
    commands.spawn((
        AudioPlayer::new(engine_handle),
        PlaybackSettings::LOOP.with_volume(Volume::Linear(0.0)),
        EngineAudio,
    ));
}

pub fn play_sfx(
    mut commands: Commands,
    mut events: MessageReader<SfxEvent>,
    audio: Res<GameAudio>,
    muted: Res<AudioMuted>,
) {
    for event in events.read() {
        if muted.0 {
            continue;
        }
        let (handle, volume) = match event {
            SfxEvent::Countdown => (audio.countdown.clone(), 0.55),
            SfxEvent::Go => (audio.go.clone(), 0.6),
            SfxEvent::Lap => (audio.lap.clone(), 0.5),
            SfxEvent::FinalLap => (audio.final_lap.clone(), 0.55),
            SfxEvent::Finish => (audio.finish.clone(), 0.6),
            SfxEvent::Win => (audio.win.clone(), 0.65),
            SfxEvent::Boost => (audio.boost.clone(), 0.42),
            SfxEvent::BoostPad => (audio.pad.clone(), 0.5),
            SfxEvent::Crash => (audio.crash.clone(), 0.5),
            SfxEvent::UiClick => (audio.click.clone(), 0.35),
            SfxEvent::UiBack => (audio.back.clone(), 0.35),
        };
        commands.spawn((
            AudioPlayer::new(handle),
            PlaybackSettings::DESPAWN.with_volume(Volume::Linear(volume)),
        ));
    }
}

#[allow(clippy::too_many_arguments)]
pub fn update_audio(
    keys: Res<ButtonInput<KeyCode>>,
    state: Res<State<GameState>>,
    race: Res<RaceState>,
    paused: Res<Paused>,
    mut muted: ResMut<AudioMuted>,
    cars: Query<&Car>,
    mut music: Query<&mut AudioSink, (With<MusicAudio>, Without<EngineAudio>)>,
    mut engine: Query<&mut AudioSink, (With<EngineAudio>, Without<MusicAudio>)>,
    mut sfx: MessageWriter<SfxEvent>,
) {
    if keys.just_pressed(KeyCode::KeyM) {
        muted.0 = !muted.0;
        if !muted.0 {
            sfx.write(SfxEvent::UiClick);
        }
    }

    let music_target = if muted.0 {
        0.0
    } else {
        match state.get() {
            GameState::Menu => 0.55,
            GameState::Racing => match race.phase {
                RacePhase::Finished => 0.42,
                _ => 0.28,
            },
        }
    };
    for mut sink in &mut music {
        sink.set_volume(Volume::Linear(music_target));
    }

    let mut engine_speed = 0.62f32;
    let mut engine_volume = 0.0f32;

    if *state.get() == GameState::Racing && !muted.0 {
        if let Some(car) = cars.iter().find(|c| c.is_player) {
            let speed_ratio = (car.speed.max(0.0) / 66.0).clamp(0.0, 1.35);
            match race.phase {
                RacePhase::Countdown => {
                    let rev = if keys.pressed(KeyCode::KeyW) || keys.pressed(KeyCode::ArrowUp) {
                        0.9 + 0.4 * ((race.countdown * 5.0).sin().abs())
                    } else {
                        0.0
                    };
                    engine_speed = 0.62 + rev;
                    engine_volume = 0.09 + rev * 0.04;
                }
                RacePhase::Racing => {
                    if !paused.0 {
                        engine_speed =
                            0.62 + speed_ratio * 1.55 + if car.boosting { 0.22 } else { 0.0 };
                        engine_volume = 0.055
                            + speed_ratio.min(1.0) * 0.15
                            + if car.boosting { 0.055 } else { 0.0 };
                    }
                }
                RacePhase::Finished => {
                    engine_speed = 0.62;
                    engine_volume = 0.06;
                }
            }
        }
    }

    for mut sink in &mut engine {
        sink.set_speed(engine_speed);
        sink.set_volume(Volume::Linear(engine_volume));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn music_loop_is_generated() {
        let music = make_music_loop();
        assert!(music.len() > MUSIC_RATE as usize * 15);
        assert!(music.iter().all(|s| s.is_finite()));
        let wav = encode_wav(&music, MUSIC_RATE);
        assert_eq!(&wav[0..4], b"RIFF");
        assert_eq!(wav.len(), 44 + music.len() * 2);
    }

    #[test]
    fn engine_loop_is_generated() {
        let engine = make_engine_loop();
        assert_eq!(engine.len(), MUSIC_RATE as usize);
        assert!(engine.iter().all(|s| s.is_finite()));
    }
}
