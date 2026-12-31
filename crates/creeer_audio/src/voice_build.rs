use super::*;

/// The filters a spec wants at `rate`, built fresh (also `set_rate`'s retune path).
pub(crate) struct Built {
    pub(crate) contact: Biquad,
    pub(crate) radiate: Biquad,
    pub(crate) noise: Biquad,
    pub(crate) roar: Biquad,
    pub(crate) noisy: f32,
    pub(crate) roar_noisy: f32,
    pub(crate) gust_k: f32,
    pub(crate) gust_norm: f32,
}

pub(crate) fn build_filters(spec: &VoiceSpec, rate: f32) -> Built {
    let contact = Biquad::lowpass(
        1.0 / (std::f32::consts::PI * spec.click.contact.max(1e-6)),
        0.707,
        rate,
    );
    let mut radiate = if spec.click.baffled {
        Biquad::highpass1(spec.click.corner, rate)
    } else {
        Biquad::highpass(spec.click.corner, 0.707, rate)
    };
    let mut noise = Biquad::lowpass(1000.0, 0.707, rate);
    let mut roar_filt = Biquad::lowpass(1.0, 0.707, rate); // default; a fire sets its own
    let mut noisy = 1.0;
    let mut roar_noisy = 1.0;
    let mut gust_k = 0.0;
    let mut gust_norm = 0.0;
    match spec.excite {
        Excite::Rub { corner, .. } => {
            noise = Biquad::lowpass(corner, 0.707, rate);
            noisy = unit_noise(corner, rate);
        }
        Excite::Wind { speed, .. } => {
            let corner = 200.0 + 40.0 * speed;
            noise = Biquad::lowpass(corner, 0.707, rate);
            noisy = unit_noise(corner, rate);
            radiate = Biquad::highpass(40.0, 0.707, rate);
            // A true 0.08 Hz gust corner (the audio corner floor of 1 Hz would make it
            // flutter, not gust), normalised to unit variance (m14).
            gust_k = 1.0 - (-2.0 * std::f32::consts::PI * 0.08 / rate).exp();
            gust_norm = if gust_k > 0.0 && gust_k.is_finite() {
                (3.0 * (2.0 - gust_k) / gust_k).sqrt()
            } else {
                0.0
            };
        }
        Excite::Sever { corner, .. } => {
            noise = Biquad::lowpass(corner, 0.707, rate);
            noisy = unit_noise(corner, rate);
        }
        Excite::Fire { hiss, roar, .. } => {
            noise = Biquad::lowpass(hiss, 0.707, rate);
            noisy = unit_noise(hiss, rate);
            roar_filt = Biquad::lowpass(roar, 0.707, rate);
            roar_noisy = unit_noise(roar, rate);
        }
        _ => {}
    }
    Built {
        contact,
        radiate,
        noise,
        roar: roar_filt,
        noisy,
        roar_noisy,
        gust_k,
        gust_norm,
    }
}

/// Brings noise LP'd at `corner` Hz to unit RMS (bandwidth 1.11·corner of half rate).
pub(crate) fn unit_noise(corner: f32, rate: f32) -> f32 {
    let rate = sane_rate(rate);
    let corner = if corner.is_finite() {
        corner.max(0.0)
    } else {
        0.0
    };
    let kept = (2.22 * corner.min(0.45 * rate) / rate).min(1.0);
    if kept > 0.0 && kept.is_finite() {
        3f32.sqrt() / kept.sqrt()
    } else {
        1.0
    }
}

/// A per-second ease as a per-sample coefficient: `1 − exp(−per_second/rate)`. The
/// continuous levels used to ease by 0.002 (rub/creak) and 0.0005 (wind) *per sample* —
/// at 48 kHz those are 96/s and 24/s, the values kept here so 48 kHz behaviour is
/// unchanged while 8 kHz fades take the same seconds (m17).
pub(crate) fn ease_coeff(per_second: f32, rate: f32) -> f32 {
    1.0 - (-per_second / sane_rate(rate)).exp()
}
