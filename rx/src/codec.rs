//! Packets to tones and soft metrics back to packets: LDPC (38,19) over GF(256) with CRC-24.
use crate::tables::*;

pub const TONES: usize = 100;
pub const WORD: usize = 38;
const Q: usize = 256;

fn gf_mul(mut a: u8, mut b: u8) -> u8 {
    let mut r = 0;
    while b != 0 {
        if b & 1 != 0 { r ^= a }
        a = (a << 1) ^ if a & 0x80 != 0 { 0x1d } else { 0 };
        b >>= 1;
    }
    r
}

pub fn crc24(p: &[u8]) -> u32 {
    let mut r = 0xB704CEu32;
    for &v in p {
        r ^= (v as u32) << 16;
        for _ in 0..8 { r = (r << 1) ^ if r & 0x800000 != 0 { 0x1864CFB } else { 0 } }
    }
    r & 0xFFFFFF
}

/// Positions of the 76 data tones, in order.
pub fn data_pos() -> impl Iterator<Item = usize> { (8..46).chain(54..92) }

/// Mixes the payload with a fixed pattern, so that one full of zeros does not become one long tone. Doing it twice undoes it.
fn whiten(p: &[u8; 16]) -> [u8; 16] { std::array::from_fn(|i| p[i] ^ WHITE[i]) }

pub fn encode(payload: &[u8; 16]) -> [u8; TONES] {
    let white = whiten(payload);
    let c = crc24(&white);
    let mut info = [0u8; 19];
    info[..16].copy_from_slice(&white);
    info[16..].copy_from_slice(&[(c >> 16) as u8, (c >> 8) as u8, c as u8]);
    let mut w = [0u8; WORD];
    for i in 0..19 { w[INFO_POS[i]] = info[i] }
    for r in 0..19 { w[PARITY_POS[r]] = (0..19).fold(0, |s, i| s ^ gf_mul(G[19 * r + i], info[i])) }
    let mut t = [0u8; TONES];
    for (i, &p) in SYNC_POS.iter().enumerate() { t[p] = SYNC_TONE[i] as u8 }
    for (d, p) in data_pos().enumerate() { t[p] = if d & 1 == 0 { w[d / 2] >> 4 } else { w[d / 2] & 15 } }
    t
}

pub type Vecq = [f32; Q];

/// What a payload may look like before anything is received: how probable each value of each of its 16 bytes is.
#[derive(Clone)]
pub struct Guess(Box<[Vecq; 16]>);
impl Default for Guess { fn default() -> Self { Self::new() } }
impl Guess {
    pub fn new() -> Self { Guess(Box::new([[1.0; Q]; 16])) }
    /// A field of `bits` bits starting at bit `at` has these values with these weights. The part `rest` goes to all values alike, for surprises.
    pub fn field(&mut self, at: usize, bits: usize, values: &[(u32, f32)], rest: f32) {
        let sum = values.iter().map(|v| v.1).sum::<f32>().max(1e-30);
        for byte in at / 8..=(at + bits - 1) / 8 {
            let (a, b) = (at.max(byte * 8), (at + bits).min(byte * 8 + 8));             // the bits of the field in this byte
            let (n, low, right) = (1usize << (b - a), at + bits - b, byte * 8 + 8 - b);
            let mut part = vec![0f32; n];
            for &(v, w) in values { part[(v >> low) as usize & (n - 1)] += w / sum }
            for (x, p) in self.0[byte].iter_mut().enumerate() { *p *= (1.0 - rest) * part[x >> right & (n - 1)] + rest / n as f32 }
        }
    }
    /// To be called when all fields are in.
    pub fn done(mut self) -> Self {
        for (i, p) in self.0.iter_mut().enumerate() { let q = *p; for x in 0..Q { p[x] = q[x ^ WHITE[i] as usize] } normalize(p) }
        self
    }
    /// How much the received tones speak for it, as ln(probability / chance). `p` is what `chances` gives.
    pub fn evidence(&self, p: &[Vecq; 16]) -> f32 { self.0.iter().zip(p).map(|(g, p)| (Q as f32 * g.iter().zip(p).map(|(a, b)| a * b).sum::<f32>()).max(1e-20).ln()).sum() }
    /// Adds it to what was received.
    pub fn join(&self, llr: &mut [Vecq]) { for (i, g) in self.0.iter().enumerate() { for (v, p) in llr[INFO_POS[i]].iter_mut().zip(g) { *v += p.max(1e-30).ln() } } }
}
/// Probabilities of the values of each payload byte, from the tones alone.
pub fn chances(llr: &[Vecq]) -> [Vecq; 16] {
    std::array::from_fn(|i| { let l = &llr[INFO_POS[i]]; let m = l.iter().cloned().fold(f32::MIN, f32::max); let mut p: Vecq = std::array::from_fn(|x| (l[x] - m).exp()); normalize(&mut p); p })
}

/// Walsh-Hadamard transform, in place.
fn wht(x: &mut Vecq) {
    let mut h = 1;
    while h < Q {
        for block in x.chunks_exact_mut(2 * h) {
            let (a, b) = block.split_at_mut(h);
            for (u, v) in a.iter_mut().zip(b) { let (p, q) = (*u, *v); *u = p + q; *v = p - q }
        }
        h *= 2;
    }
}

fn normalize(x: &mut Vecq) {
    let s: f32 = x.iter().sum();
    let k = 1.0 / s.max(1e-30);
    for v in x.iter_mut() { *v *= k }
}

pub struct Decoder {
    perm: Vec<[u8; Q]>,           // per edge: symbol value times the edge coefficient
    checks: Vec<Vec<usize>>,      // edges of each check
    vars: Vec<Vec<usize>>,        // edges of each code symbol
    mul: Vec<[u8; Q]>,            // products in GF(256)
    rows: [[u8; WORD]; 19],       // the code words of the 19 unit messages
}

impl Default for Decoder { fn default() -> Self { Self::new() } }

impl Decoder {
    pub fn new() -> Self {
        let perm = EDGE_COEF.iter().map(|&h| std::array::from_fn(|x| gf_mul(h, x as u8))).collect();
        let (mut checks, mut vars) = (vec![vec![]; WORD - 19], vec![vec![]; WORD]);
        for e in 0..EDGE_VAR.len() { checks[EDGE_CHK[e]].push(e); vars[EDGE_VAR[e]].push(e) }
        let mul = (0..Q).map(|a| std::array::from_fn(|b| gf_mul(a as u8, b as u8))).collect();
        let mut rows = [[0u8; WORD]; 19];
        for (i, row) in rows.iter_mut().enumerate() { row[INFO_POS[i]] = 1; for r in 0..19 { row[PARITY_POS[r]] = G[19 * r + i] } }
        Decoder { perm, checks, vars, mul, rows }
    }

    /// Log-likelihoods (any constant offset per symbol) to a payload that passes parity and CRC.
    pub fn decode(&self, llr: &[Vecq], max_iter: usize) -> Option<[u8; 16]> { self.decode_or(llr, max_iter, &mut vec![]) }
    /// The same. If it fails, `last` gets what it thinks of every symbol in the end.
    pub fn decode_or(&self, llr: &[Vecq], max_iter: usize, last: &mut Vec<Vecq>) -> Option<[u8; 16]> {
        debug_assert_eq!(llr.len(), WORD);
        let ch: Vec<Vecq> = llr.iter().map(|l| {
            let m = l.iter().cloned().fold(f32::MIN, f32::max);
            let mut p: Vecq = std::array::from_fn(|i| (l[i] - m).exp().max(1e-20));
            normalize(&mut p);
            p
        }).collect();
        let ne = EDGE_VAR.len();
        let mut msg: Vec<Vecq> = (0..ne).map(|e| ch[EDGE_VAR[e]]).collect();   // symbol to check
        let mut back = vec![[0f32; Q]; ne];                                    // check to symbol
        for _ in 0..max_iter {
            for es in &self.checks {
                let mut w = [[0f32; Q]; 4];
                for (k, &e) in es.iter().enumerate() {
                    for x in 0..Q { w[k][self.perm[e][x] as usize] = msg[e][x] }
                    wht(&mut w[k]);
                }
                for (k, &e) in es.iter().enumerate() {
                    let mut o = [1f32; Q];
                    for (j, wj) in w.iter().enumerate().take(es.len()) { if j != k { for (a, b) in o.iter_mut().zip(wj) { *a *= b } } }
                    wht(&mut o);
                    for x in 0..Q { back[e][x] = (o[self.perm[e][x] as usize] / Q as f32).max(1e-9) }
                }
            }
            let mut word = [0u8; WORD];
            last.clear();
            for (v, es) in self.vars.iter().enumerate() {
                let mut post = ch[v];
                for &e in es { for (a, b) in post.iter_mut().zip(&back[e]) { *a *= b } normalize(&mut post) }
                word[v] = (0..Q).max_by(|&a, &b| post[a].total_cmp(&post[b])).unwrap() as u8;
                last.push(post);
                for &e in es {
                    let mut m = ch[v];
                    for &f in es { if f != e { for (a, b) in m.iter_mut().zip(&back[f]) { *a *= b } } }
                    normalize(&mut m);
                    msg[e] = m;
                }
            }
            if self.checks.iter().all(|es| es.iter().fold(0, |s, &e| s ^ self.perm[e][word[EDGE_VAR[e]] as usize]) == 0) {
                let info: [u8; 19] = std::array::from_fn(|i| word[INFO_POS[i]]);
                let p: [u8; 16] = info[..16].try_into().unwrap();
                let c = (info[16] as u32) << 16 | (info[17] as u32) << 8 | info[18] as u32;
                return (crc24(&p) == c).then(|| whiten(&p));
            }
        }
        None
    }

    /// Second try, for a word that `decode` could not find: believe the 19 most certain symbols that settle all others, change up to three of them,
    /// and see which code word fits best. `worth`: ln of how much more probable each value of each symbol is than chance, all that is known included.
    /// It has to be `margin` better than chance in total, against all 2^128 payloads. Only the best word of all counts, and only if its CRC is
    /// right: so many are tried that sooner or later a wrong one would pass the CRC.
    pub fn dig(&self, worth: &[Vecq], trust: &[Vecq], margin: f32) -> Option<([u8; 16], f32)> {
        let mut order: Vec<usize> = (0..WORD).collect();
        let top: Vec<f32> = trust.iter().map(|t| t.iter().cloned().fold(0.0, f32::max)).collect();
        order.sort_by(|&a, &b| top[b].total_cmp(&top[a]));
        // turn the generator so that the most certain symbols are the message
        let (mut g, mut base) = (self.rows, vec![]);
        for v in order {
            let k = base.len();
            if k == 19 { break }
            let Some(p) = (k..19).find(|&r| g[r][v] != 0) else { continue };
            g.swap(k, p);
            let inv = (1..Q).find(|&x| self.mul[x][g[k][v] as usize] == 1).unwrap();
            for x in &mut g[k] { *x = self.mul[inv][*x as usize] }
            let row = g[k];
            for (r, other) in g.iter_mut().enumerate() { let f = other[v] as usize; if r != k && f != 0 { for (o, x) in other.iter_mut().zip(&row) { *o ^= self.mul[f][*x as usize] } } }
            base.push(v);
        }
        const ALT: usize = 12;
        let best: Vec<[u8; ALT + 1]> = base.iter().map(|&v| { let mut x: Vec<u8> = (0..=255).collect(); x.sort_by(|&a, &b| trust[v][b as usize].total_cmp(&trust[v][a as usize])); std::array::from_fn(|i| x[i]) }).collect();
        let mut word = [0u8; WORD];
        for (k, b) in best.iter().enumerate() { for (w, x) in word.iter_mut().zip(&g[k]) { *w ^= self.mul[b[0] as usize][*x as usize] } }
        let change = |w: &[u8; WORD], k: usize, a: usize| -> [u8; WORD] { let m = &self.mul[(best[k][0] ^ best[k][a]) as usize]; std::array::from_fn(|i| w[i] ^ m[g[k][i] as usize]) };
        let (mut found, mut top): (Option<([u8; 16], f32)>, f32) = (None, margin);
        let mut look = |w: &[u8; WORD]| {
            let e: f32 = w.iter().zip(worth).map(|(&x, l)| l[x as usize]).sum();
            if e < top { return }
            (top, found) = (e, None);                       // better than all before: they were wrong, CRC or not
            let info: [u8; 19] = std::array::from_fn(|i| w[INFO_POS[i]]);
            let p: [u8; 16] = info[..16].try_into().unwrap();
            if crc24(&p) == (info[16] as u32) << 16 | (info[17] as u32) << 8 | info[18] as u32 { found = Some((whiten(&p), e)) }
        };
        look(&word);
        for i in 0..19 { for a in 1..=ALT {
            let w = change(&word, i, a);
            look(&w);
            if a > 6 { continue }
            for j in 0..i { for b in 1..=6 {
                let w = change(&w, j, b);
                look(&w);
                if a > 3 || b > 3 { continue }
                for k in 0..j { for c in 1..=3 { look(&change(&w, k, c)) } }
            } }
        } }
        found
    }
}

/// What the tones and a guess say together, for `dig`. Without a guess all payloads are alike.
pub fn worth(llr: &[Vecq], guess: Option<&Guess>) -> Vec<Vecq> {
    let mut o: Vec<Vecq> = llr.iter().map(|l| { let m = l.iter().cloned().fold(f32::MIN, f32::max); let mut p: Vecq = std::array::from_fn(|x| (l[x] - m).exp()); normalize(&mut p); p.map(|v| (v * Q as f32).max(1e-20).ln()) }).collect();
    for i in 0..16 { for x in 0..Q { o[INFO_POS[i]][x] += guess.map_or(1.0 / Q as f32, |g| g.0[i][x]).max(1e-30).ln() } }
    o
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn matches_reference_and_decodes() {
        let text = include_str!("../../vectors/frames.txt");
        let (dec, mut n) = (Decoder::new(), 0);
        for l in text.lines().filter(|l| !l.starts_with('#')) {
            let p: [u8; 16] = std::array::from_fn(|i| u8::from_str_radix(&l[2 * i..2 * i + 2], 16).unwrap());
            let t = encode(&p);
            assert_eq!(t.iter().map(|v| format!("{v:x}")).collect::<String>(), l[33..].trim());
            let d: Vec<u8> = data_pos().map(|i| t[i]).collect();
            // right symbols likely, five of them erased
            let llr: Vec<Vecq> = (0..WORD).map(|s| std::array::from_fn(|x| if s % 8 != 3 && x == (d[2 * s] * 16 + d[2 * s + 1]) as usize { 9.0 } else { 0.0 })).collect();
            assert_eq!(dec.decode(&llr, 30), Some(p));
            n += 1;
        }
        assert_eq!(n, 32);
    }

    fn random(seed: &mut u32) -> f32 { *seed ^= *seed << 13; *seed ^= *seed >> 17; *seed ^= *seed << 5; (*seed >> 8) as f32 / 16777216.0 + 1e-9 }
    /// Tone pairs in plain noise as the receiver would see them: `e` is the energy of a pair over the noise density, 0 for noise alone.
    fn received(p: &[u8; 16], e: f32, seed: &mut u32) -> Vec<Vecq> {
        let t = encode(p);
        let d: Vec<u8> = data_pos().map(|i| t[i]).collect();
        (0..WORD).map(|s| {
            let right = (d[2 * s] * 16 + d[2 * s + 1]) as usize;
            std::array::from_fn(|x| {
                let (r, a) = ((-random(seed).ln()).sqrt(), std::f32::consts::TAU * random(seed));
                let (re, im) = (r * a.cos() + if x == right { e.sqrt() } else { 0.0 }, r * a.sin());
                (re * re + im * im) * 0.9
            })
        }).collect()
    }
    #[test]
    fn second_try_and_guesses_find_more_and_nothing_wrong() {
        let (dec, mut seed, mut n) = (Decoder::new(), 12345, [0; 3]);
        for k in 0..60u32 {
            let p: [u8; 16] = std::array::from_fn(|i| if i < 5 { 7 * i as u8 } else { (random(&mut seed) * 256.0) as u8 ^ k as u8 });
            let mut g = Guess::new();
            for i in 0..4 { g.field(8 * i, 8, &[(p[i] as u32, 1.0)], 0.0) }
            g.field(32, 6, &[(p[4] as u32 >> 2, 1.0)], 0.0);
            let g = g.done();
            let l = received(&p, 5.6, &mut seed);
            let mut last = vec![];
            let first = dec.decode_or(&l, 20, &mut last);
            let second = first.or_else(|| dec.dig(&worth(&l, None), &last, 20.0).map(|f| f.0));
            let known = second.or_else(|| { let mut m = l.clone(); g.join(&mut m); dec.decode_or(&m, 20, &mut last).or_else(|| dec.dig(&worth(&l, Some(&g)), &last, 20.0).map(|f| f.0)) });
            for (n, f) in n.iter_mut().zip([first, second, known]) { if let Some(f) = f { assert_eq!(f, p); *n += 1 } }
        }
        println!("{n:?} of 60");
        assert!(n[1] > n[0] && n[2] > n[1], "{n:?}");
    }
    #[test]
    fn noise_gives_nothing() {
        let (dec, mut seed) = (Decoder::new(), 777);
        for _ in 0..200 {
            let l = received(&[0; 16], 0.0, &mut seed);
            let mut last = vec![];
            assert_eq!(dec.decode_or(&l, 20, &mut last), None);
            assert_eq!(dec.dig(&worth(&l, None), &last, 20.0).map(|f| f.0), None);
        }
    }
    #[test]
    fn fields_of_a_guess_land_on_the_right_bits() {
        // 20 bits from bit 38, across four bytes: near a value beats far from it
        let v = 0xABCDEu32;
        let p = |x: u32| ((x as u128) << 70).to_be_bytes();
        let mut g = Guess::new();
        g.field(38, 20, &[(v, 1.0)], 0.0);
        let g = g.done();
        let chance = |p: [u8; 16]| -> f32 { (0..16).map(|i| g.0[i][(p[i] ^ WHITE[i]) as usize]).product::<f32>() };
        assert!((chance(p(v)).log2() + 108.0).abs() < 0.01);
        for b in 0..20 { assert_eq!(chance(p(v ^ 1 << b)), 0.0) }
    }
}
