//! PMR meeluisteren in de browser: 8 kHz PCM16 via WebAudio achter elkaar afspelen.
//! De AudioContext (`window.ppAudio`) maakt index.html bij een klik aan (anders blokkeert de browser geluid).

#[cfg(target_arch = "wasm32")]
pub struct Player {
    next: f64,
}

#[cfg(target_arch = "wasm32")]
impl Player {
    pub fn new() -> Self {
        Player { next: 0.0 }
    }

    fn ctx() -> Option<web_sys::AudioContext> {
        use wasm_bindgen::JsCast;
        let w = web_sys::window()?;
        js_sys::Reflect::get(&w, &"ppAudio".into()).ok()?.dyn_into::<web_sys::AudioContext>().ok()
    }

    pub fn ready(&self) -> bool {
        Self::ctx().is_some()
    }

    /// Eén blok PCM (8 kHz) inplannen; loopt de buffer te ver achter, dan opnieuw beginnen.
    pub fn play(&mut self, pcm: &[i16], volume: f32) {
        let Some(ctx) = Self::ctx() else { return };
        if pcm.is_empty() {
            return;
        }
        let mut data: Vec<f32> = pcm.iter().map(|s| *s as f32 / 32768.0 * volume).collect();
        let Ok(buf) = ctx.create_buffer(1, data.len() as u32, 8000.0) else { return };
        let _ = buf.copy_to_channel(&mut data, 0);
        let Ok(src) = ctx.create_buffer_source() else { return };
        src.set_buffer(Some(&buf));
        let _ = src.connect_with_audio_node(&ctx.destination());
        let now = ctx.current_time();
        if self.next < now || self.next > now + 1.0 {
            self.next = now + 0.15; // kleine buffer tegen haperen
        }
        let _ = src.start_with_when(self.next);
        self.next += data.len() as f64 / 8000.0;
    }
}

/// Native: geen geluid (alleen de webapp speelt af).
#[cfg(not(target_arch = "wasm32"))]
pub struct Player;

#[cfg(not(target_arch = "wasm32"))]
impl Player {
    pub fn new() -> Self {
        Player
    }
    pub fn ready(&self) -> bool {
        false
    }
    pub fn play(&mut self, _pcm: &[i16], _volume: f32) {}
}
