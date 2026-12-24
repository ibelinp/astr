//! Continuous receiver: finds bursts at any time and audio frequency, adds repeats, decodes, subtracts, looks again.
use crate::codec::{chances, data_pos, encode, worth, Decoder, Guess, TONES, WORD};
use crate::report::{position_fields, unpack, Body};
use crate::tables::{SYNC_POS, SYNC_TONE};
use rustfft::{num_complex::Complex32 as C, Fft, FftPlanner};
use std::{f32::consts::{LN_2, TAU}, sync::{atomic::{AtomicUsize, Ordering}, Arc, Mutex}};

const RATE: usize = 3200;               // internal complex rate, covering 0 to 3200 Hz of audio
const N: usize = 640;                   // samples per tone
const HOP: usize = 160;                 // search step, 50 ms
const NFFT: usize = 2560;               // 1.25 Hz per bin
const TONE_BINS: usize = 4;
const BURST: usize = TONES * N;
const OTHERS: f32 = 1e-5;               // tightest value that costs weak signals almost nothing (1e-3 loses some in fading)
const ITERATIONS: usize = 20;            // nearly every packet that decodes does so within 17
const SURE: f32 = 20.0;                 // the second decoder needs evidence of e^20 to 1 against chance
const CHANGE: [f32; 2] = [25.0, 5.0];   // symbols in which the amplitude and phase change: steady and fading. Not critical.
const ROUNDS: usize = 6;                // of following the phase and decoding again
const STEP: usize = 10;                 // fine time step, 1/64 tone

#[derive(Clone, Debug)]
pub struct Config {
    pub low_hz: f32, pub high_hz: f32,  // where tone 0 may be, and the top of the highest tone
    pub candidates: usize,              // tried per 10 s of audio, for single bursts; three quarters as many for each repeat count
    pub threads: usize,
    pub max_repeats: usize,             // 1, 2 or 4
    pub interval_s: usize,              // how often new audio is processed
    pub guesses: usize,                 // packets heard before whose node is tried for one too weak to decode alone, 0 for none
}
impl Default for Config {
    fn default() -> Self {
        let threads = std::thread::available_parallelism().map_or(1, |n| n.get());
        Config { low_hz: 200.0, high_hz: 2900.0, candidates: 80, threads, max_repeats: 4, interval_s: 10, guesses: 2 }
    }
}

#[derive(Clone, Debug)]
pub struct Spot {
    pub payload: [u8; 16],
    pub time_s: f64,                    // start of the (first) burst, seconds since the first sample
    pub freq_hz: f32,                   // tone 0 at the start
    pub drift_hz_s: f32,
    pub snr_db: f32,                    // in 2500 Hz, averaged over the bursts used
    pub repeats: usize,                 // how many bursts were added to decode it, 1 to 4
}

#[derive(Clone, Copy)]
struct Fix { start: usize, frac: f32, freq: f32, drift: f32 }

struct Known { payload: [u8; 16], start: i64, fix: Fix, repeats: usize }

pub struct Receiver {
    cfg: Config, rate: usize, audio: Vec<f32>, first_s: usize, done_s: usize, known: Vec<Known>, heard: Vec<([u8; 16], i64)>, guesses: Vec<Guess>,
    decoder: Decoder, stft: Arc<dyn Fft<f32>>, symbol: Arc<dyn Fft<f32>>, planner: FftPlanner<f32>,
}

fn rot(phase: f32) -> C { C::from_polar(1.0, phase) }
fn turns(t: f64) -> C { C::from_polar(1.0, (t.fract() * std::f64::consts::TAU) as f32) }
fn median(v: &mut [f32]) -> f32 { let m = v.len() / 2; *v.select_nth_unstable_by(m, |a, b| a.total_cmp(b)).1 }

/// One processing window: complex samples plus everything measured on them.
struct Window { x: Vec<C>, weight: Vec<f32>, power: Vec<f32>, hops: usize, floor: Vec<f32> }

impl Receiver {
    pub fn new(rate: u32, cfg: Config) -> Result<Self, String> {
        if !(6000..=768000).contains(&rate) { return Err(format!("sample rate {rate} is outside 6000 to 768000 Hz")) }
        let mut planner = FftPlanner::new();
        Ok(Receiver { rate: rate as usize, audio: vec![], first_s: 0, done_s: 0, known: vec![], heard: vec![], guesses: vec![], decoder: Decoder::new(),
            stft: planner.plan_fft_forward(NFFT), symbol: planner.plan_fft_forward(N), planner, cfg })
    }

    /// Adds audio (any amount, any level). Returns what was decoded, usually within about 10 s of the end of a burst.
    pub fn push(&mut self, audio: &[f32]) -> Vec<Spot> {
        let mut out = vec![];
        let chunk = self.cfg.interval_s.max(1) * self.rate;
        for part in audio.chunks(chunk) {
            self.audio.extend(part.iter().map(|v| if v.is_finite() { *v } else { 0.0 }));
            while (self.first_s * self.rate + self.audio.len()) / self.rate >= self.done_s + self.cfg.interval_s.max(1) {
                out.extend(self.process(self.done_s + self.cfg.interval_s.max(1)));
            }
        }
        out
    }

    /// Decodes what is left at the end of a recording.
    pub fn finish(&mut self) -> Vec<Spot> {
        let n = self.audio.len().div_ceil(self.rate);
        self.audio.resize(n * self.rate, 0.0);
        let end = self.first_s + n;
        if end > self.done_s { self.process(end) } else { vec![] }
    }

    fn process(&mut self, end_s: usize) -> Vec<Spot> {
        let fresh = end_s - self.done_s;
        let from_s = end_s.saturating_sub(20 * self.cfg.max_repeats + fresh + 1).max(self.first_s);
        self.audio.drain(..(from_s - self.first_s) * self.rate);
        self.first_s = from_s;
        self.done_s = end_s;
        let secs = end_s - from_s;
        if secs < 20 { return vec![] }
        let base = (from_s * RATE) as i64;
        let mut w = self.window(secs);
        self.known.retain(|k| k.start + ((k.repeats * BURST) as i64) > base);
        for k in &self.known {
            for r in 0..k.repeats {
                let st = k.start + (r * BURST) as i64 - base;
                if st >= 0 && st as usize + BURST <= w.x.len() { subtract(&mut w.x, &encode(&k.payload), at(k.fix, st as usize, r)) }
            }
        }
        self.measure(&mut w, 0, usize::MAX);
        let mut out: Vec<Spot> = vec![];
        self.guesses = if self.cfg.guesses == 0 { vec![] } else { self.heard.iter().flat_map(|(p, t)| guesses(p, (base - t).max(0) as f64 / RATE as f64 + 60.0)).collect() };
        for repeats in [1, 2, 4].into_iter().filter(|&r| r <= self.cfg.max_repeats && 20 * r <= secs) {
            let last = w.x.len() - repeats * BURST;
            let first = last.saturating_sub(fresh * RATE + RATE / 4);
            let mut touched: Option<Vec<(usize, usize, f32)>> = None;      // after the first pass: only look where something was removed
            for _pass in 0..3 {
                let k = if repeats == 1 { self.cfg.candidates } else { self.cfg.candidates * 3 / 4 } * fresh.max(5) / 10;
                let cands = self.search(&w, first, last, repeats, k, touched.as_deref());
                let found = self.decode_all(&w, &cands, repeats);
                if found.is_empty() { break }
                let mut t = vec![];
                for (payload, fix, snr) in found {
                    let (fix, snr, repeats) = self.trim(&w, &payload, fix, snr, repeats);
                    let start = base + fix.start as i64;
                    let same = |p: &[u8; 16], s: i64, reps: usize| *p == payload && start >= s - N as i64 && start < s + (reps * BURST) as i64 - (BURST / 2) as i64;
                    let repeated = self.known.iter().any(|k| same(&k.payload, k.start, k.repeats));
                    for r in 0..repeats {
                        subtract(&mut w.x, &encode(&payload), at(fix, fix.start + r * BURST, r));
                        t.push((fix.start + r * BURST, fix.start + (r + 1) * BURST, fix.freq));
                    }
                    if repeated { continue }
                    self.heard.retain(|h| !same_node(&h.0, &payload));
                    self.heard.push((payload, start));
                    if self.heard.len() > 200 { self.heard.remove(0); }
                    self.known.push(Known { payload, start, fix, repeats });
                    out.push(Spot { payload, time_s: start as f64 / RATE as f64 + fix.frac as f64 / (64 * 5) as f64, freq_hz: fix.freq, drift_hz_s: fix.drift, snr_db: snr, repeats });
                }
                for &(a, b, _) in &t { self.measure(&mut w, a, b) }
                touched = Some(t);
            }
        }
        out.sort_by(|a, b| a.time_s.total_cmp(&b.time_s));
        out
    }

    /// Audio to complex samples, with steady carriers removed and static turned down.
    fn window(&mut self, secs: usize) -> Window {
        let n = secs * self.rate;
        // Everything here is measured against the noise, so a perfectly clean recording gets a trace of it, 45 dB below the audio.
        let trace = (self.audio[..n].iter().map(|&v| v as f64 * v as f64).sum::<f64>() / n as f64 * 10f64.powf(-4.5) * 3.0).sqrt() as f32;
        let mut seed = 0x9E37_79B9u32;
        let mut a: Vec<C> = self.audio[..n].iter().map(|&v| {
            seed ^= seed << 13; seed ^= seed >> 17; seed ^= seed << 5;
            C::new(v + trace * (seed as f32 / 2f32.powi(31) - 1.0), 0.0)
        }).collect();
        self.planner.plan_fft_forward(n).process(&mut a);
        let m = secs * RATE;
        let top = (m.min(n / 2)) as f32;
        let mut s = vec![C::default(); m];
        for k in 1..top as usize { s[k] = a[k] / (n as f32).sqrt() }
        // steady carriers: lines far above the median within 5 Hz either side
        let p: Vec<f32> = s.iter().map(|v| v.norm_sqr()).collect();
        let (half, q) = (5 * secs, (5 * secs / 24).max(1));
        let mut med = vec![0f32; m];
        let mut tmp = vec![];
        for i in (0..m).step_by(q) {
            tmp.clear();
            tmp.extend_from_slice(&p[i.saturating_sub(half)..(i + half).min(m)]);
            let v = median(&mut tmp);
            for x in &mut med[i..(i + q).min(m)] { *x = v }
        }
        let bad: Vec<bool> = (0..m).map(|i| p[i] > 12.0 / LN_2 * med[i]).collect();
        // Repeats of a burst also make narrow lines, so a carrier must be there most of the time: in the middle one-second
        // spectrum it stands above its surroundings, and is close to its own average. A burst's tone is on in only about a quarter of the seconds.
        let mut y = s.clone();
        self.planner.plan_fft_inverse(m).process(&mut y);
        let one = self.planner.plan_fft_forward(RATE);
        for sec in y.chunks_mut(RATE) {
            for (i, v) in sec.iter_mut().enumerate() { *v *= 0.5 - 0.5 * (TAU * i as f32 / RATE as f32).cos() }
            one.process(sec);
        }
        let usual: Vec<f32> = (0..RATE).map(|b| median(&mut (0..secs).map(|k| y[k * RATE + b].norm_sqr()).collect::<Vec<_>>())).collect();
        let mean: Vec<f32> = (0..RATE).map(|b| (0..secs).map(|k| y[k * RATE + b].norm_sqr()).sum::<f32>() / secs as f32).collect();
        let steady: Vec<bool> = (0..RATE).map(|b| usual[b] > 0.3 * mean[b] && usual[b] > 1.8 * median(&mut usual[b.saturating_sub(20)..(b + 21).min(RATE)].to_vec())).collect();
        let bad: Vec<bool> = (0..m).map(|i| bad[i] && { let b = (i + secs / 2) / secs; steady[b.saturating_sub(1)..(b + 2).min(RATE)].iter().any(|&v| v) }).collect();
        for i in 0..m {
            if bad[i.saturating_sub(2)..(i + 3).min(m)].iter().any(|&b| b) && p[i] > med[i] { s[i] *= (med[i] / p[i]).sqrt() }
        }
        self.planner.plan_fft_inverse(m).process(&mut s);
        // static: where short-time power (about 10 ms) jumps above its median, weight by the inverse
        const W: usize = 32;
        let pw: Vec<f32> = s.iter().map(|v| v.norm_sqr()).collect();
        let mut local = vec![0f32; m];
        let mut sum: f64 = pw[..W].iter().map(|&v| v as f64).sum();
        for (i, l) in local.iter_mut().enumerate() {
            if i > W / 2 && i + W / 2 < m { sum += pw[i + W / 2 - 1] as f64 - pw[i - W / 2 - 1] as f64 }
            *l = (sum / W as f64) as f32;
        }
        let mid = median(&mut local.iter().step_by(16).cloned().collect::<Vec<_>>()).max(1e-30);
        let weight: Vec<f32> = local.iter().map(|&l| if l > 2.5 * mid { mid / l } else { 1.0 }).collect();
        for (v, w) in s.iter_mut().zip(&weight) { *v *= *w }
        Window { x: s, weight, power: vec![], hops: 0, floor: vec![] }
    }

    /// Spectrogram of samples a..b (or all of it), and the noise floor on the first call.
    fn measure(&self, w: &mut Window, a: usize, b: usize) {
        let hops = (w.x.len() - N) / HOP + 1;
        if w.power.is_empty() { w.power = vec![0.0; hops * NFFT]; w.hops = hops }
        let (h0, h1) = ((a.saturating_sub(N)) / HOP, b.div_ceil(HOP).min(hops));
        let x = &w.x;
        let rows = &mut w.power[h0 * NFFT..h1 * NFFT];
        let each = (h1 - h0).div_ceil(self.cfg.threads.max(1)).max(1);
        std::thread::scope(|sc| {
            for (i, part) in rows.chunks_mut(each * NFFT).enumerate() {
                sc.spawn(move || {
                    let mut f = vec![C::default(); NFFT];
                    let mut scratch = vec![C::default(); self.stft.get_inplace_scratch_len()];
                    for (j, row) in part.chunks_mut(NFFT).enumerate() {
                        let s = (h0 + i * each + j) * HOP;
                        f[..N].copy_from_slice(&x[s..s + N]);
                        f[N..].fill(C::default());
                        self.stft.process_with_scratch(&mut f, &mut scratch);
                        for (p, v) in row.iter_mut().zip(&f) { *p = v.norm_sqr() / N as f32 }
                    }
                });
            }
        });
        if w.floor.is_empty() {
            const G: usize = 16;                                           // 20 Hz groups
            let mut g: Vec<f32> = (0..NFFT / G).map(|b| {
                let mut v: Vec<f32> = (0..hops).step_by(4).flat_map(|h| (0..G).step_by(4).map(move |i| (h, b * G + i))).map(|(h, i)| w.power[h * NFFT + i]).collect();
                median(&mut v) / LN_2
            }).collect();
            let top = g.iter().cloned().fold(0.0, f32::max).max(1e-30);
            for v in &mut g { *v = v.max(top * 1e-6) }
            w.floor = (0..NFFT).map(|i| g[i / G]).collect();
        }
    }

    /// Best places a burst may start: (start sample, frequency, drift).
    fn search(&self, w: &Window, first: usize, last: usize, repeats: usize, count: usize, only: Option<&[(usize, usize, f32)]>) -> Vec<(usize, f32, f32)> {
        let (h0, h1) = (first.div_ceil(HOP), (last / HOP).min(w.hops - 1 - (repeats * TONES - 1) * N / HOP));
        let hz = RATE as f32 / NFFT as f32;
        let (b0, b1) = ((self.cfg.low_hz / hz) as usize, ((self.cfg.high_hz.min(3150.0) - 80.0) / hz) as usize);
        if h1 < h0 || b1 <= b0 { return vec![] }
        // tone power against the average within 40 Hz, for the rows needed
        const H: usize = 32;
        let ratio: Vec<f32> = {
            let rows = w.hops - h0;
            let mut z = vec![0f32; rows * NFFT];
            for (row, out) in w.power[h0 * NFFT..].chunks(NFFT).zip(z.chunks_mut(NFFT)) {
                let mut sum: f32 = row[..H].iter().sum();
                let mut n = H as f32;
                for i in 0..NFFT {
                    if i + H < NFFT { sum += row[i + H]; n += 1.0 }
                    if i > H { sum -= row[i - H - 1]; n -= 1.0 }
                    out[i] = row[i] / (0.5 * w.floor[i] + (sum / n).max(0.0));
                }
            }
            z
        };
        let nb = b1 - b0;
        let shifts: &[i32] = if repeats == 1 { &[0] } else { &[0, -1, 1] };   // bins of drift per burst
        let each = (h1 - h0 + 1).div_ceil(self.cfg.threads.max(1));
        let mut score = vec![(0f32, 0i8); (h1 - h0 + 1) * nb];
        std::thread::scope(|sc| {
            for (i, part) in score.chunks_mut(each * nb).enumerate() {
                let ratio = &ratio;
                sc.spawn(move || {
                    let mut acc = vec![0f32; nb];
                    for (j, row) in part.chunks_mut(nb).enumerate() {
                        for &sh in shifts {
                            acc.fill(0.0);
                            for r in 0..repeats {
                                for (p, t) in SYNC_POS.iter().zip(&SYNC_TONE) {
                                    let h = i * each + j + (r * TONES + p) * N / HOP;
                                    let b = (b0 + t * TONE_BINS) as i32 + sh * r as i32;
                                    let z = &ratio[h * NFFT + b as usize..][..nb];
                                    for (a, v) in acc.iter_mut().zip(z) { *a += v }
                                }
                            }
                            for (o, &a) in row.iter_mut().zip(&acc) { if a > o.0 { *o = (a, sh as i8) } }
                        }
                    }
                });
            }
        });
        let near = |h: usize, b: usize| only.is_none_or(|v| {
            let (s, f) = ((h0 + h) * HOP, (b0 + b) as f32 * hz);
            v.iter().any(|&(a, e, g)| s < e && s + repeats * BURST > a && (f - g).abs() < 160.0)
        });
        let (mean, dev) = { let n = score.len() as f64; let m = score.iter().map(|s| s.0 as f64).sum::<f64>() / n; (m, (score.iter().map(|s| (s.0 as f64 - m).powi(2)).sum::<f64>() / n).sqrt()) };
        let mut order: Vec<usize> = (0..score.len()).filter(|&i| score[i].0 as f64 > mean + 2.5 * dev).collect();
        order.sort_unstable_by(|&a, &b| score[b].0.total_cmp(&score[a].0));
        let mut taken = vec![false; score.len()];
        let mut out = vec![];
        for i in order {
            if out.len() >= count { break }
            let (h, b) = (i / nb, i % nb);
            if taken[i] || !near(h, b) { continue }
            out.push(((h0 + h) * HOP, (b0 + b) as f32 * hz, score[i].1 as f32 * hz / 20.0));
            for hh in h.saturating_sub(3)..=(h + 3).min(h1 - h0) { taken[hh * nb + b.saturating_sub(2)..=hh * nb + (b + 2).min(nb - 1)].fill(true) }
        }
        out
    }

    fn decode_all(&self, w: &Window, cands: &[(usize, f32, f32)], repeats: usize) -> Vec<([u8; 16], Fix, f32)> {
        let (next, found) = (AtomicUsize::new(0), Mutex::new(Vec::<([u8; 16], Fix, f32)>::new()));
        std::thread::scope(|sc| {
            for _ in 0..self.cfg.threads.clamp(1, cands.len().max(1)) {
                sc.spawn(|| while let Some(&(st, f, d)) = cands.get(next.fetch_add(1, Ordering::Relaxed)) {
                    if let Some(hit) = self.try_one(w, st, f, d, repeats) { found.lock().unwrap().push(hit) }
                });
            }
        });
        let mut v = found.into_inner().unwrap();
        v.sort_by(|a, b| b.2.total_cmp(&a.2));                             // strongest first, one per payload and place
        let mut out: Vec<([u8; 16], Fix, f32)> = vec![];
        for h in v { if !out.iter().any(|o| o.0 == h.0 && o.1.start.abs_diff(h.1.start) < N) { out.push(h) } }
        out
    }

    fn try_one(&self, w: &Window, st: usize, f: f32, d: f32, repeats: usize) -> Option<([u8; 16], Fix, f32)> {
        let fixes = fine(&w.x, st, f, d, repeats);
        for (i, &fix) in fixes.iter().enumerate() {
            // both estimates often agree: no need to try the same place twice
            if i > 0 && fix.start == fixes[0].start && fix.frac == fixes[0].frac && fix.drift == fixes[0].drift && (fix.freq - fixes[0].freq).abs() < 0.08 { continue }
            if fix.start + repeats * BURST > w.x.len() { continue }
            let (coherent, separate, snr, bursts) = self.metrics(w, fix, repeats);
            let hit = [&coherent, &separate].iter().find_map(|m| self.decoder.decode(m, ITERATIONS)).or_else(|| self.follow(&bursts));
            if let Some(p) = hit { return Some((p, fix, snr)) }
        }
        None
    }

    /// For packets too weak for the plain way: follows the amplitude and phase through the bursts, first with the sync tones only, then also with
    /// what the decoder thinks of the other tones, and so on while the evidence grows. Each time as it is, and supposing that the packet comes
    /// from a node heard before.
    fn follow(&self, bursts: &[Burst]) -> Option<[u8; 16]> {
        let mut last = vec![];
        for change in CHANGE {
            let first = track(bursts, None, change);
            let e = evidence(&first);
            // Noise is below this. Far above it is something else: a packet that strong would have been decoded already.
            if !(-15.0..250.0).contains(&e) { continue }
            let p = chances(&first);
            let mut tries: Vec<(f32, Option<&Guess>)> = self.guesses.iter().map(|g| (e + g.evidence(&p), Some(g))).collect();
            tries.sort_by(|a, b| b.0.total_cmp(&a.0));
            tries.truncate(self.cfg.guesses);
            tries.push((e, None));
            // a guess may fit by chance, so it has to be a little better
            for (start, guess) in tries.into_iter().filter(|t| t.0 > if t.1.is_some() { 7.0 } else { 3.0 }) {
                let mut m = first.clone();
                for round in 0..ROUNDS {
                    if round > 0 {
                        m = track(bursts, Some(&last), change);
                        if evidence(&m) + guess.map_or(0.0, |g| g.evidence(&chances(&m))) < start + round as f32 { break }
                    }
                    let all = worth(&m, guess);
                    if let Some(g) = guess { g.join(&mut m) }
                    let hit = self.decoder.decode_or(&m, ITERATIONS, &mut last).or_else(|| self.decoder.dig(&all, &last, SURE).map(|d| d.0));
                    if hit.is_some() { return hit }
                }
            }
        }
        None
    }

    /// Leaves out bursts at the start or end that were not there: a pair can decode from one burst and the noise next to it.
    fn trim(&self, w: &Window, payload: &[u8; 16], fix: Fix, snr: f32, repeats: usize) -> (Fix, f32, usize) {
        let tones = encode(payload);
        let mut f = vec![C::default(); N];
        // how much of the power is on the tone that was sent: 1/16 without a burst, about 1/9 for one at -27 dB
        let there: Vec<bool> = (0..repeats).map(|r| {
            let g = at(fix, fix.start + r * BURST, r);
            tones.iter().enumerate().map(|(s, &t)| {
                mix(&w.x[g.start + s * N..][..N], g, s, 0, &mut f);
                self.symbol.process(&mut f);
                f[t as usize].norm_sqr() / f[..16].iter().map(|v| v.norm_sqr()).sum::<f32>().max(1e-30)
            }).sum::<f32>() > (1.0 / 16.0 + 0.018) * TONES as f32                  // 3 times what chance alone would add
        }).collect();
        let (Some(a), Some(b)) = (there.iter().position(|&t| t), there.iter().rposition(|&t| t)) else { return (fix, snr, repeats) };
        let n = b + 1 - a;
        (at(fix, fix.start + a * BURST, a), snr + 10.0 * (repeats as f32 / n as f32).log10(), n)
    }

    /// Soft values for every pair of tones, once assuming steady phase across the pair and once not.
    #[allow(clippy::type_complexity)]
    fn metrics(&self, w: &Window, fix: Fix, repeats: usize) -> (Vec<[f32; 256]>, Vec<[f32; 256]>, f32, Vec<Burst>) {
        let mut f = vec![C::default(); N];
        let mut scratch = vec![C::default(); self.symbol.get_inplace_scratch_len()];
        let (mut co, mut nc) = (vec![[0f32; 256]; WORD], vec![[0f32; 256]; WORD]);
        let (mut snr, mut bursts) = (0.0, vec![]);
        for r in 0..repeats {
            let g = at(fix, fix.start + r * BURST, r);
            let mut y = [[C::default(); 16]; TONES];
            let (mut nv, mut wm) = ([0f32; TONES], [0f32; TONES]);
            for s in 0..TONES {
                let a = g.start + s * N;
                mix(&w.x[a..a + N], g, s, 0, &mut f);
                self.symbol.process_with_scratch(&mut f, &mut scratch);
                let mut p: [f32; 64] = std::array::from_fn(|i| f[(i + N - 24) % N].norm_sqr() / N as f32);
                let bin = ((g.freq + 40.0) / 1.25) as usize;
                nv[s] = (median(&mut p) / LN_2).max(0.02 * w.floor[bin.min(NFFT - 1)]);
                wm[s] = w.weight[a..a + N].iter().sum::<f32>() / N as f32;
                for k in 0..16 { y[s][k] = f[k] * rot(-TAU * g.frac * k as f32 / 64.0) / (N as f32 * nv[s]).sqrt() }
            }
            let (mut e, mut u) = (0f32, 0f32);
            for (&p, &t) in SYNC_POS.iter().zip(&SYNC_TONE) { e += y[p][t].norm_sqr() - 1.0; u += wm[p] * wm[p] / nv[p] }
            let level = (e / u.max(1e-30)).max(0.0);
            let floor = w.floor[(((g.freq + 40.0) / 1.25) as usize).min(NFFT - 1)];
            snr += level / floor / repeats as f32;
            // never trust a level below Es/N0 of -5 dB: the metric would go flat
            let level = level.max(0.3 * 24.0 / u.max(1e-30));
            // Any tone may belong to somebody else's burst, so no single tone may be near-certain evidence.
            // Without this limit even strong bursts are lost when others overlap them in fading.
            let one = |l: f32| -((-l).exp() + OTHERS).ln();
            let two = |l: f32| -((-l).exp() + OTHERS * OTHERS).ln();
            bursts.push(Burst { y, g: std::array::from_fn(|s| (level / nv[s]).sqrt() * wm[s]) });
            let pos: Vec<usize> = data_pos().collect();
            for v in 0..WORD {
                let (p, q) = (pos[2 * v], pos[2 * v + 1]);
                let (a, b) = ((level / nv[p]).sqrt() * wm[p], (level / nv[q]).sqrt() * wm[q]);
                let (ka, kb, kc) = (1.0 / (1.0 + a * a), 1.0 / (1.0 + b * b), 1.0 / (1.0 + a * a + b * b));
                for i in 0..16 {
                    let (za, ea) = (y[p][i] * a, one((y[p][i] * a).norm_sqr() * ka + ka.ln()));
                    for j in 0..16 {
                        let zb = y[q][j] * b;
                        co[v][16 * i + j] += two((za + zb).norm_sqr() * kc + kc.ln());
                        nc[v][16 * i + j] += ea + one(zb.norm_sqr() * kb + kb.ln());
                    }
                }
            }
        }
        (co, nc, 10.0 * (snr * 5.0 / 2500.0).max(1e-9).log10(), bursts)
    }
}

const NODE: u128 = !0 << 90;            // direction, listening, type, callsign and node: the same in every packet of a kind from one node
fn same_node(a: &[u8; 16], b: &[u8; 16]) -> bool { (u128::from_be_bytes(*a) ^ u128::from_be_bytes(*b)) & NODE == 0 }

/// What the next packet may look like after this one, `age` seconds later: from the same node, and if it is a position, with little changed.
fn guesses(p: &[u8; 16], age: f64) -> Vec<Guess> {
    let v = u128::from_be_bytes(*p);
    let field = |at: usize, bits: usize| (v >> (128 - at - bits)) as u32 & ((1 << bits) - 1);
    let mut node = Guess::new();
    node.field(0, 6, &[(field(0, 6), 1.0)], 0.0);
    node.field(6, 28, &[(field(6, 28), 1.0)], 0.0);
    node.field(34, 4, &[(field(34, 4), 1.0)], 0.0);
    let mut near = node.clone();
    let mut out = vec![node.done()];
    let (hours, kind) = (age / 3600.0, field(2, 4) as u8);
    if kind == 7 { near.field(38, 10, &[(field(38, 10), 1.0)], 0.1); out.push(near.done()); return out }       // most have one format
    let (Some(fields), true) = (position_fields(kind), hours <= 3.0) else { return out };
    // a bell curve around the last value, `dev` steps wide, over the numbers below `all`; `round`: after the highest value comes the lowest
    let mut bell = |at: usize, bits: usize, all: i64, dev: f64, round: bool, rest: f32| {
        let (x, reach) = (field(at, bits) as i64, (3.0 * dev).ceil() as i64);
        let step = (reach / 2000).max(1);
        let list: Vec<(u32, f32)> = (-reach / step..=reach / step).map(|k| k * step).filter(|d| round || (0..all).contains(&(x + d)))
            .map(|d| ((x + d).rem_euclid(all) as u32, (-0.5 * (d as f64 / dev.max(0.1)).powi(2)).exp() as f32)).collect();
        near.field(at, bits, &list, rest);
    };
    let (gps, group) = (field(79, 2), field(81, 3));
    let mut at = 84;
    for f in fields {
        // what was not measured will not be measured next time either
        let none = f.none();
        let (all, dev) = (none as i64, f.wander.0 + f.wander.1 * hours);
        if field(at, f.bits) == none { bell(at, f.bits, all + 1, 0.0, false, 0.05) } else { bell(at, f.bits, all, dev, f.round(), if f.key == "solar_v" { 0.1 } else { 0.05 }) }
        at += f.bits;
    }
    if gps != 0 {
        let speed = unpack(p).and_then(|r| match r.body { Body::Position(q) => q.get("speed_kmh"), _ => None }).unwrap_or(0.0);
        // km at once, and at least so many km in an hour
        let (now, least) = match kind { 0 => (2.0, 40.0), 1 => (0.5, 3.0), 2 => (0.1, 0.0), 8 => (2.0, 60.0), 11 => (5.0, 200.0), _ => (2.0, 100.0) };
        let km = now + speed.max(least) * hours;
        let lat = field(38, 20) as f64 * 180.0 / (1 << 20) as f64;                  // from the pole
        bell(38, 20, 1 << 20, km / 111.0 / 180.0 * (1 << 20) as f64, false, 0.02);
        bell(58, 21, 1 << 21, (km / 111.0 / lat.to_radians().sin().max(0.02) / 360.0 * (1 << 21) as f64).min(3e5), true, 0.02);
    }
    near.field(79, 2, &[(gps, 1.0)], 0.1);
    near.field(81, 3, &[((group + 1) & 7, 2.0), ((group + 2) & 7, 1.0)], 0.4);
    out.push(near.done());
    out
}

/// ln of how much better the pairs fit a signal with unknown data than noise.
fn evidence(m: &[[f32; 256]]) -> f32 {
    m.iter().map(|l| { let x = l.iter().cloned().fold(f32::MIN, f32::max); x + (l.iter().map(|v| (v - x).exp()).sum::<f32>() / 256.0).ln() }).sum()
}

/// The tones of one burst, with noise of power 1, and how strong the signal is in each symbol on average.
struct Burst { y: [[C; 16]; TONES], g: [f32; TONES] }

/// Soft values of all pairs when the amplitude and phase are followed through each burst. `post`: how probable the decoder thinks each value of
/// each pair is; without it only the sync tones are known. `change`: in how many symbols amplitude and phase change.
fn track(bursts: &[Burst], post: Option<&[[f32; 256]]>, change: f32) -> Vec<[f32; 256]> {
    let pos: Vec<usize> = data_pos().collect();
    let mut prob = [[1f32 / 16.0; 16]; TONES];
    for (&p, &t) in SYNC_POS.iter().zip(&SYNC_TONE) { prob[p] = [0.0; 16]; prob[p][t] = 1.0 }
    for (v, q) in post.unwrap_or_default().iter().enumerate() {
        let (p, q2) = (pos[2 * v], pos[2 * v + 1]);
        prob[p] = std::array::from_fn(|i| q[16 * i..16 * i + 16].iter().sum());
        prob[q2] = std::array::from_fn(|j| (0..16).map(|i| q[16 * i + j]).sum());
    }
    let keep = (-1.0 / change).exp();
    let mut out = vec![[0f32; 256]; WORD];
    for u in bursts {
        // each symbol as a measurement z = c * channel + noise of power r, all 16 tones weighted by how probable they are
        let seen: Vec<(C, f32, f32)> = (0..TONES).map(|s| {
            let (w, g) = (&prob[s], u.g[s]);
            let rho = w.iter().map(|p| p * p).sum::<f32>();
            (u.y[s].iter().zip(w).map(|(y, p)| y * p).sum(), g * rho, rho + g * g * rho * (1.0 - rho))
        }).collect();
        // Kalman filter: mean and variance of the channel in each symbol from the symbols before it, and, run backwards, from those after it
        let run = |order: &mut dyn Iterator<Item = usize>| {
            let mut e = [(C::default(), 1f32); TONES];
            let (mut m, mut p) = (C::default(), 1f32);
            for s in order {
                m *= keep;
                p = keep * keep * p + 1.0 - keep * keep;
                e[s] = (m, p);
                let (z, c, r) = seen[s];
                let k = p * c / (c * c * p + r);
                m += (z - m * c) * k;
                p *= 1.0 - k * c;
            }
            e
        };
        let (before, after) = (run(&mut (0..TONES)), run(&mut (0..TONES).rev()));
        for v in 0..WORD {
            let (p, q) = (pos[2 * v], pos[2 * v + 1]);                           // neither of the two has a say in its own channel
            let ((mb, vb), (ma, va)) = (before[p], after[q]);
            let sure = (1.0 / vb + 1.0 / va - 1.0).max(1.0);                    // 1 / variance
            let mean = mb / vb + ma / va;                                       // times `sure`
            let (a, b) = (u.g[p], u.g[q]);
            let (know, blind) = (sure + a * a + b * b, 1.0 + a * a + b * b);
            let (ck, cb) = (-mean.norm_sqr() / sure - (know / sure).ln(), -blind.ln());
            for i in 0..16 {
                for j in 0..16 {
                    let x = u.y[p][i] * a + u.y[q][j] * b;
                    // one time in twenty the phase may be elsewhere
                    let (l, l0) = ((x + mean).norm_sqr() / know + ck, x.norm_sqr() / blind + cb);
                    let top = l.max(l0);
                    let l = top + (0.95 * (l - top).exp() + 0.05 * (l0 - top).exp()).ln();
                    out[v][16 * i + j] -= ((-l).exp() + OTHERS * OTHERS).ln();
                }
            }
        }
    }
    out
}

/// The same signal, `r` bursts later.
fn at(f: Fix, start: usize, r: usize) -> Fix { Fix { start, freq: f.freq + f.drift * 20.0 * r as f32, ..f } }

/// Moves symbol `s` of a burst to zero frequency, plus `tone`. Phase is continuous over the burst.
fn mix(x: &[C], g: Fix, s: usize, tone: usize, out: &mut [C]) {
    let (f, d) = (g.freq as f64, g.drift as f64);
    let t = (s * N) as f64 / RATE as f64;
    let mid = t + x.len() as f64 / 2.0 / RATE as f64;
    let step = turns(-(f + d * mid + 5.0 * tone as f64) / RATE as f64);
    let mut p = turns(-(f * t + d * t * t / 2.0));
    for (o, v) in out.iter_mut().zip(x) { *o = *v * p; p *= step }
}

/// Fine start, frequency and drift from sync tones added in phase, in groups of 4 (fast fading) and of 8 (steady).
fn fine(x: &[C], st: usize, freq: f32, drift: f32, repeats: usize) -> Vec<Fix> {
    const R: usize = 8;                                                    // +-8 steps of 1/64 tone
    let sync: Vec<(usize, usize)> = (0..repeats).flat_map(|r| SYNC_POS.iter().zip(&SYNC_TONE).map(move |(p, t)| (r * TONES + p, *t))).collect();
    let total = 20.0 * repeats as f32;
    let centers: Vec<f32> = match repeats { 1 => vec![0.0], 2 => vec![-0.02, 0.0, 0.02], _ => vec![-0.03, -0.015, 0.0, 0.015, 0.03] };
    let mut best = [(0f32, None::<Fix>); 2];
    for c in centers {
        let d0 = if repeats == 1 { drift } else { c };
        // keep the middle of the group where the search found it
        let f0 = freq + (drift - d0) * (total - 20.0) / 2.0;
        let g = Fix { start: st, frac: 0.0, freq: f0, drift: d0 };
        let steps: Vec<usize> = (0..=2 * R).filter(|k| st + k * STEP >= R * STEP && st + k * STEP + repeats * BURST <= x.len() + R * STEP).collect();
        let mut z = vec![[C::default(); 2 * R + 1]; sync.len()];
        let mut buf = vec![C::default(); N + 2 * R * STEP];
        for (o, &(p, tone)) in z.iter_mut().zip(&sync) {
            let a = (st + p * N) as isize - (R * STEP) as isize;
            let seg: Vec<C> = (0..buf.len() as isize).map(|i| if a + i >= 0 { x.get((a + i) as usize).copied().unwrap_or_default() } else { C::default() }).collect();
            mix_from(&seg, g, p, tone, (R * STEP) as f64, &mut buf);
            let blocks: Vec<C> = buf.chunks(STEP).map(|b| b.iter().sum()).collect();
            let mut s: C = blocks[..N / STEP].iter().sum();
            for k in 0..=2 * R {
                o[k] = s * rot(TAU * 5.0 * tone as f32 * ((k as f32 - R as f32) * STEP as f32) / RATE as f32);
                if k < 2 * R { s += blocks[k + N / STEP] - blocks[k] }
            }
        }
        let tm: Vec<f32> = sync.iter().map(|&(p, _)| (p as f32 + 0.5) / 5.0).collect();
        let end = *tm.last().unwrap();
        let mut rots = vec![];
        for i in -8..=8 {
            for j in -3..=3 {
                let (df, dd) = (i as f32 * 0.075, j as f32 * 0.2 / end);
                rots.push((df, dd, tm.iter().map(|&t| rot(-TAU * (df * t + dd * (t * t - t * end) / 2.0))).collect::<Vec<C>>()));
            }
        }
        for &k in &steps {
            for fr in [-1.0f32 / 3.0, 0.0, 1.0 / 3.0] {
                let y: Vec<C> = z.iter().zip(&sync).map(|(v, s)| v[k] * rot(-TAU * fr * s.1 as f32 / 64.0)).collect();
                for (df, dd, r) in &rots {
                    let (mut e4, mut e8) = (0f32, 0f32);
                    for (yy, rr) in y.chunks(8).zip(r.chunks(8)) {
                        let a: C = yy[..4].iter().zip(rr).map(|(a, b)| a * b).sum();
                        let b: C = yy[4..].iter().zip(&rr[4..]).map(|(a, b)| a * b).sum();
                        e4 += a.norm_sqr() + b.norm_sqr();
                        e8 += (a + b).norm_sqr();
                    }
                    for (b, e) in best.iter_mut().zip([e4, e8]) {
                        if e > b.0 { *b = (e, Some(Fix { start: st + k * STEP - R * STEP, frac: fr, freq: f0 + df - dd * end / 2.0, drift: d0 + dd })) }
                    }
                }
            }
        }
    }
    best.iter().filter_map(|b| b.1).collect()
}

/// `mix` for a segment that begins `early` samples before the symbol.
fn mix_from(x: &[C], g: Fix, s: usize, tone: usize, early: f64, out: &mut [C]) {
    let (f, d) = (g.freq as f64, g.drift as f64);
    let t = (s * N) as f64 / RATE as f64;
    let inst = f + d * (t + 0.1);
    let step = turns(-(inst + 5.0 * tone as f64) / RATE as f64);
    let mut p = turns(-(f * t + d * t * t / 2.0) + (inst + 5.0 * tone as f64) * early / RATE as f64);
    for (o, v) in out.iter_mut().zip(x) { *o = *v * p; p *= step }
}

/// Rebuilds a decoded burst, fits its exact time and frequency on all 100 tones, follows its fading, and removes it.
fn subtract(x: &mut [C], tones: &[u8; TONES], g: Fix) {
    let mut buf = vec![C::default(); N];
    let z: Vec<C> = tones.iter().enumerate().map(|(s, &t)| { let a = g.start + s * N; mix(&x[a..a + N], g, s, t as usize, &mut buf); buf.iter().sum() }).collect();
    let energy = |dl: f32, df: f32| -> f32 {
        (0..TONES).step_by(5).map(|i| (i..i + 5).map(|s| z[s] * rot(-TAU * (dl * tones[s] as f32 / 64.0 + df * (s as f32 + 0.5) / 5.0))).sum::<C>().norm_sqr()).sum()
    };
    let (mut dl, mut df) = (g.frac, 0.0);
    for (sd, sf) in [(0.4, 0.3), (0.1, 0.08), (0.03, 0.02)] {
        let mut b = (-1.0, dl, df);
        for i in -3..=3 { for j in -3..=3 { let (u, v) = (dl + i as f32 * sd, df + j as f32 * sf); let e = energy(u, v); if e > b.0 { b = (e, u, v) } } }
        (dl, df) = (b.1, b.2);
    }
    let g = Fix { freq: g.freq + df, ..g };
    // complex gain in 1/32-tone blocks, smoothed over two tones
    const B: usize = 20;
    let n = BURST / B;
    let mut reference = vec![C::default(); BURST];
    let one = vec![C::new(1.0, 0.0); N];
    for (s, &t) in tones.iter().enumerate() {
        let out = &mut reference[s * N..(s + 1) * N];
        mix(&one, g, s, t as usize, out);
        let k = rot(-TAU * dl * t as f32 / 64.0);
        for v in out { *v *= k }                                           // conjugate of the signal
    }
    let raw: Vec<C> = (0..n).map(|i| (0..B).map(|j| x[g.start + i * B + j] * reference[i * B + j]).sum::<C>() / B as f32).collect();
    let half = N / B;
    let win: Vec<f32> = (0..=2 * half).map(|i| 0.5 - 0.5 * (TAU * i as f32 / (2 * half) as f32).cos()).collect();
    let gain: Vec<C> = (0..n).map(|i| {
        let (mut s, mut k) = (C::default(), 0f32);
        for (j, w) in win.iter().enumerate() { if let Some(v) = (i + j).checked_sub(half).and_then(|q| raw.get(q)) { s += v * w; k += w } }
        s / k
    }).collect();
    for i in 0..BURST {
        let p = (i as f32 + 0.5) / B as f32 - 0.5;
        let a = (p.max(0.0) as usize).min(n - 2);
        let u = (p - a as f32).clamp(0.0, 1.0);
        x[g.start + i] -= (gain[a] * (1.0 - u) + gain[a + 1] * u) * reference[i].conj();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    /// A wrong hint would only make weak packets rarer, which nobody notices. So: a packet with little changed must fit well, and one with any field changed a lot must fit worse.
    #[test]
    fn hints_fit_the_next_packet() {
        let sure = |v: u128| -> [[f32; 256]; 16] { let b = v.to_be_bytes(); std::array::from_fn(|i| { let mut p = [0.0; 256]; p[(b[i] ^ crate::tables::WHITE[i]) as usize] = 1.0; p }) };
        for kind in 0..14u8 {
            let Some(fields) = position_fields(kind) else { continue };
            // a quarter up in every field, 3D fix, group 7
            let mut v = (kind as u128) << 122 | 0x001198b3c0 << 88 | 0xA0000 << 70 | 0x80000 << 49 | 3 << 47 | 7 << 44;
            let (mut at, mut places) = (84, vec![(38, 20), (58, 21)]);
            for f in fields { v |= (f.none() as u128 / 4) << (128 - at - f.bits); places.push((at, f.bits)); at += f.bits }
            let g = guesses(&v.to_be_bytes(), 600.0);
            let next = v & !(7 << 44);                                                                  // after group 7 comes group 0
            let good = g[1].evidence(&sure(next));
            // the node alone is worth 38 bits; position, GPS and group another 25 at least
            println!("type {kind}: node {:.1}, all {good:.1}", g[0].evidence(&sure(next)));
            for (at, _) in places.into_iter().filter(|p| p.1 > 3) {
                let far = next ^ 1 << (128 - at - 1);                                                   // half the range away
                assert!(g[1].evidence(&sure(far)) < good - 0.3, "type {kind}, bit {at}: {} and {good}", g[1].evidence(&sure(far)));
            }
        }
    }
    /// 28 single bursts at -22.5 dB in plain noise. Without following the phase only 6 decode.
    #[test]
    fn weak_bursts_from_sound() {
        const FS: usize = 8000;
        let mut seed = 99u32;
        let mut random = || { seed ^= seed << 13; seed ^= seed >> 17; seed ^= seed << 5; (seed >> 8) as f32 / 16777216.0 + 1e-9 };
        let mut audio: Vec<f32> = (0..50 * FS).map(|_| (-2.0 * random().ln()).sqrt() * (TAU * random()).cos()).collect();
        let level = (2.0 * 10f32.powf(-2.25) * 2500.0 / (FS as f32 / 2.0)).sqrt();
        let mut sent = vec![];
        for k in 0..28usize {
            let p: [u8; 16] = std::array::from_fn(|_| (random() * 256.0) as u8);
            let (start, f, mut phase) = ((1.0 + 24.0 * (k % 2) as f64 + random() as f64 * 3.0) * FS as f64, 330.0 + 160.0 * (k / 2) as f64, 0.0);
            for (s, t) in encode(&p).iter().enumerate() {
                for i in 0..FS / 5 { audio[start as usize + s * FS / 5 + i] += level * (phase as f32).cos(); phase = (phase + std::f64::consts::TAU * (f + 5.0 * *t as f64) / FS as f64) % std::f64::consts::TAU }
            }
            sent.push((p, start / FS as f64));
        }
        let mut rx = Receiver::new(FS as u32, Config::default()).unwrap();
        let mut got = rx.push(&audio);
        got.extend(rx.finish());
        for g in &got {
            let s = sent.iter().find(|s| s.0 == g.payload).expect("never sent");
            assert!((g.time_s - s.1).abs() < 0.05, "{} instead of {}", g.time_s, s.1);
        }
        println!("{} of 28", got.len());
        assert!(got.len() >= 23, "{} of 28", got.len());
    }
}
