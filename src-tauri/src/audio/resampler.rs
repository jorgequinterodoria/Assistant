//! Resampleo a **16 kHz mono f32 PCM**, el formato que consume Whisper.
//!
//! Implementación sin dependencias externas: filtro pasa-bajos biquad (RBJ,
//! Butterworth Q=0.707) para evitar aliasing al decimar + interpolación lineal
//! para el cambio de frecuencia. La calidad es más que suficiente para ASR.

/// Filtro biquad de segundo orden (Direct Form I).
#[derive(Clone, Copy)]
struct Biquad {
    b0: f32,
    b1: f32,
    b2: f32,
    a1: f32,
    a2: f32,
    x1: f32,
    x2: f32,
    y1: f32,
    y2: f32,
}

impl Biquad {
    fn lowpass(cutoff_hz: f32, sample_rate: f32) -> Self {
        let w0 = 2.0 * std::f32::consts::PI * cutoff_hz / sample_rate;
        let cos_w0 = w0.cos();
        let sin_w0 = w0.sin();
        let q = std::f32::consts::FRAC_1_SQRT_2;
        let alpha = sin_w0 / (2.0 * q);

        let b0 = (1.0 - cos_w0) / 2.0;
        let b1 = 1.0 - cos_w0;
        let b2 = (1.0 - cos_w0) / 2.0;
        let a0 = 1.0 + alpha;
        let a1 = -2.0 * cos_w0;
        let a2 = 1.0 - alpha;

        Self {
            b0: b0 / a0,
            b1: b1 / a0,
            b2: b2 / a0,
            a1: a1 / a0,
            a2: a2 / a0,
            x1: 0.0,
            x2: 0.0,
            y1: 0.0,
            y2: 0.0,
        }
    }

    #[inline]
    fn process(&mut self, x: f32) -> f32 {
        let y = self.b0 * x + self.b1 * self.x1 + self.b2 * self.x2
            - self.a1 * self.y1
            - self.a2 * self.y2;
        self.x2 = self.x1;
        self.x1 = x;
        self.y2 = self.y1;
        self.y1 = y;
        y
    }

}

pub const TARGET_SAMPLE_RATE: u32 = 16_000;

pub struct Resampler {
    in_rate: u32,
    step: f64,
    filter: Biquad,
    /// Última muestra de salida del chunk anterior (para continuidad).
    prev: f32,
    /// Posición fraccional pendiente en coordenadas del buffer extendido.
    pos: f64,
}

impl Resampler {
    pub fn new(in_rate: u32) -> Self {
        let cutoff = (in_rate as f32 / 2.0 * 0.9).min(7_600.0);
        Self {
            in_rate,
            step: in_rate as f64 / TARGET_SAMPLE_RATE as f64,
            filter: Biquad::lowpass(cutoff, in_rate as f32),
            prev: 0.0,
            pos: 1.0,
        }
    }

    /// Convierte un bloque interleaved multicanal en muestras mono a 16 kHz.
    pub fn process(&mut self, interleaved: &[f32], channels: u16) -> Vec<f32> {
        let mono = downmix(interleaved, channels);
        if self.in_rate == TARGET_SAMPLE_RATE {
            return mono;
        }

        let filtered: Vec<f32> = mono.iter().map(|&x| self.filter.process(x)).collect();
        let n = filtered.len();
        if n == 0 {
            return Vec::new();
        }

        let expected = (n as f64 / self.step).ceil() as usize + 2;
        let mut out = Vec::with_capacity(expected);
        let mut pos = self.pos;

        while pos < n as f64 {
            let i = pos.floor() as usize;
            let frac = (pos - i as f64) as f32;
            let left = if i == 0 { self.prev } else { filtered[i - 1] };
            let right = filtered[i];
            out.push(left + (right - left) * frac);
            pos += self.step;
        }

        // Desplaza la posición al nuevo origen (el nuevo `prev`).
        self.pos = pos - n as f64;
        if self.pos < 0.0 {
            self.pos = 0.0;
        }
        self.prev = filtered[n - 1];
        out
    }

}

fn downmix(interleaved: &[f32], channels: u16) -> Vec<f32> {
    let ch = channels.max(1) as usize;
    if ch == 1 {
        return interleaved.to_vec();
    }
    let frames = interleaved.len() / ch;
    let mut out = Vec::with_capacity(frames);
    let inv = 1.0 / ch as f32;
    for f in 0..frames {
        let base = f * ch;
        let sum: f32 = interleaved[base..base + ch].iter().sum();
        out.push(sum * inv);
    }
    out
}
