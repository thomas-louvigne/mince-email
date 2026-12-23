//! A short sound of two notes, made by the browser: a link followed is heard.

use leptos::prelude::set_timeout;
use web_sys::{AudioContext, OscillatorType};

/// The two notes (A5, E6), each fading out.
pub fn play() {
    let Ok(audio) = AudioContext::new() else { return };
    let now = audio.current_time();
    for (i, pitch) in [880.0_f32, 1318.5].into_iter().enumerate() {
        let (Ok(note), Ok(volume)) = (audio.create_oscillator(), audio.create_gain()) else { return };
        note.set_type(OscillatorType::Sine);
        note.frequency().set_value(pitch);
        let start = now + i as f64 * 0.09;
        let gain = volume.gain();
        let _ = gain.set_value_at_time(0.0, start);
        let _ = gain.linear_ramp_to_value_at_time(0.18, start + 0.015);
        let _ = gain.exponential_ramp_to_value_at_time(0.0001, start + 0.35);
        let _ = note.connect_with_audio_node(&volume).and_then(|_| volume.connect_with_audio_node(&audio.destination()));
        let _ = note.start_with_when(start).and_then(|_| note.stop_with_when(start + 0.4));
    }
    // Its sounds are over: what plays them is let go
    set_timeout(move || { let _ = audio.close(); }, std::time::Duration::from_secs(1));
}
