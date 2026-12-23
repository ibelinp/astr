//! Just enough WAV reading: PCM 16/24/32 bit and 32-bit float, first channel only.
pub fn read(b: &[u8]) -> Result<(u32, Vec<f32>), String> {
    let u16at = |i: usize| b.get(i..i + 2).map(|s| u16::from_le_bytes(s.try_into().unwrap()) as usize).ok_or("file is cut short");
    let u32at = |i: usize| b.get(i..i + 4).map(|s| u32::from_le_bytes(s.try_into().unwrap()) as usize).ok_or("file is cut short");
    if b.len() < 12 || &b[..4] != b"RIFF" || &b[8..12] != b"WAVE" { return Err("not a WAV file".into()) }
    let (mut i, mut fmt) = (12, None);
    while i + 8 <= b.len() {
        let (id, n) = (&b[i..i + 4], u32at(i + 4)?);
        let body = i + 8;
        if id == b"fmt " {
            let mut tag = u16at(body)?;
            if tag == 0xFFFE { tag = u16at(body + 24)? }
            fmt = Some((tag, u16at(body + 2)?, u32at(body + 4)? as u32, u16at(body + 14)?));
        } else if id == b"data" {
            let (tag, ch, rate, bits) = fmt.ok_or("no format before the data")?;
            let data = &b[body..body.saturating_add(n).min(b.len())];
            let size = bits / 8;
            if ch == 0 || size == 0 { return Err("bad format".into()) }
            let get: fn(&[u8]) -> f32 = match (tag, bits) {
                (1, 16) => |s| i16::from_le_bytes([s[0], s[1]]) as f32 / 32768.0,
                (1, 24) => |s| (i32::from_le_bytes([0, s[0], s[1], s[2]]) >> 8) as f32 / 8388608.0,
                (1, 32) => |s| i32::from_le_bytes([s[0], s[1], s[2], s[3]]) as f32 / 2147483648.0,
                (3, 32) => |s| f32::from_le_bytes([s[0], s[1], s[2], s[3]]),
                _ => return Err(format!("unsupported WAV format {tag}, {bits} bits")),
            };
            return Ok((rate, data.chunks_exact(size * ch).map(|f| get(&f[..size])).collect()));
        }
        i = body.saturating_add(n).saturating_add(n & 1);
    }
    Err("no audio in the file".into())
}
