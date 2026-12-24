//! astr-rx: decode ASTR from a WAV file, or live from raw audio on standard input.
use astr::{formats::Formats, report::{self, kind_name, quantity, Body, LongTexts, Names, Report}, wav, Config, Receiver, Spot};
use std::io::{Read, Write};
#[cfg(feature = "report")]
mod net;

const USAGE: &str = "astr-rx [options] file.wav
astr-rx [options] -            raw 16-bit little-endian mono audio on standard input, decoded live
  --rate HZ         sample rate of raw audio (default 12000)
  --json            one JSON object per line
  --low HZ --high HZ   part of the audio band to search (default 200 to 2900)
  --candidates N    places tried per 10 s (default 80; fewer is faster)
  --threads N       processor threads (default all)
  --repeats N       add up to 1, 2 or 4 bursts (default 4)
  --formats DIR     read custom packets with the format files in this folder (see formats/README.md)
  --explain HEX     say what a payload of 32 hexadecimal digits means, and stop
To report live decodes to a server (see REPORTING.md), give all four:
  --report URL --callsign CALL --grid LOCATOR --dial HZ";

fn hex(p: &[u8; 16]) -> String { p.iter().map(|b| format!("{b:02x}")).collect() }
/// A JSON string. Text packets may hold quotes and backslashes.
fn quote(s: &str) -> String { format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\"")) }

/// What is remembered from one packet to the next.
#[derive(Default)]
struct Known { names: Names, texts: LongTexts, formats: Formats }

/// The payload's fields, each with a comma in front.
fn fields(r: &Report, k: &mut Known, time: f64) -> String {
    let call = k.names.of(r.call);
    let mut o = format!(",\"callsign\":\"{call}\",\"node\":{},\"type\":\"{}\",\"uplink\":{},\"rx_window\":{}", r.node, kind_name(r.kind), r.uplink, r.rx_window);
    match &r.body {
        Body::Position(p) => {
            o += &format!(",\"gps\":{},\"group\":{}", p.gps, p.group);
            if p.gps > 0 { o += &format!(",\"lat\":{:.5},\"lon\":{:.5},\"grid\":\"{}\"", p.lat, p.lon, p.grid()) }
            for (f, v) in p.measured() { o += &format!(",\"{}\":{}", f.key, if f.list.is_empty() { v.trim_start_matches('+').to_string() } else { quote(&v) }) }
        }
        Body::Text(t) => o += &format!(",\"text\":{}", quote(t)),
        Body::Part { part, parts, number, text } => {
            o += &format!(",\"number\":{number},\"part\":{part},\"parts\":{parts},\"text\":{}", quote(text));
            if let Some(t) = k.texts.add(r, time) { o += &format!(",\"so_far\":{}", quote(&t)) }
        }
        Body::Message { to, node, number, text } => {
            if let Some(c) = to { o += &format!(",\"to\":\"{}\",\"to_node\":{node}", k.names.of(*c)) }
            o += &format!(",\"number\":{number},\"text\":{}", quote(text));
        }
        Body::Sensor { page, readings } => {
            let list: Vec<_> = readings.iter().map(|r| { let q = quantity(r.quantity);
                format!("{{\"place\":{},\"quantity\":\"{}\",\"value\":{:.*},\"unit\":\"{}\"}}", r.place, q.name, q.decimals, r.value, q.unit) }).collect();
            o += &format!(",\"page\":{page},\"readings\":[{}]", list.join(","));
        }
        Body::Name { node_kind, .. } => o += &format!(",\"node_type\":\"{}\"", kind_name(*node_kind)),
        Body::Custom { format, bits } => {
            o += &format!(",\"format\":{format},\"bits\":\"{bits:020x}\"");
            if let Some(f) = k.formats.of(&call, *format) {
                let list: Vec<_> = f.read(*bits).iter().map(|v| format!("{{\"name\":{},\"value\":{},\"unit\":{}}}", quote(&v.name), v.text, quote(&v.unit))).collect();
                o += &format!(",\"title\":{},\"readings\":[{}]", quote(&f.name), list.join(","));
            }
        }
        Body::Raw(v) => o += &format!(",\"bits\":\"{v:023x}\""),
    }
    o
}

/// The packet for people, with callsign, and in the words of its format file if there is one.
fn words(r: &Report, k: &Known) -> String {
    let call = k.names.of(r.call);
    match &r.body {
        Body::Custom { format, bits } if k.formats.of(&call, *format).is_some() => format!("{call}-{} {}", r.node, k.formats.of(&call, *format).expect("just seen").words(*bits)),
        _ => format!("{call}-{} {r}", r.node),
    }
}

/// `unix`: when the burst started, if known.
fn line(s: &Spot, json: bool, unix: Option<f64>, k: &mut Known) -> String {
    let r = report::unpack(&s.payload);
    if let Some(r) = &r { k.names.learn(r) }
    if json {
        let mut o = format!("{{\"time_s\":{:.2},", s.time_s);
        if let Some(t) = unix { o += &format!("\"unix\":{t:.1},") }
        o += &format!("\"freq_hz\":{:.1},\"drift_hz_s\":{:.3},\"snr_db\":{:.1},\"repeats\":{},\"payload\":\"{}\"", s.freq_hz, s.drift_hz_s, s.snr_db, s.repeats, hex(&s.payload));
        return o + &r.map_or(String::new(), |r| fields(&r, k, unix.unwrap_or(s.time_s))) + "}";
    }
    let head = format!("{:8.1} s {:7.1} Hz {:6.1} dB x{} ", s.time_s, s.freq_hz, s.snr_db, s.repeats);
    head + &r.map_or(hex(&s.payload), |r| words(&r, k))
}

fn run() -> Result<(), String> {
    let (mut cfg, mut json, mut rate, mut file) = (Config::default(), false, 12000u32, None);
    let (mut url, mut callsign, mut grid, mut dial) = (None, String::new(), String::new(), 0f64);
    let (mut known, mut explain) = (Known::default(), None);
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        match a.as_str() {
            "--report" | "--callsign" | "--grid" | "--dial" => {
                let v = args.next().ok_or(format!("{a} needs a value"))?;
                match a.as_str() { "--report" => url = Some(v), "--callsign" => callsign = v, "--grid" => grid = v, _ => dial = v.parse().map_err(|_| "--dial needs a number")? }
                continue;
            }
            "--explain" => {
                let v = args.next().filter(|v| v.len() == 32 && v.bytes().all(|b| b.is_ascii_hexdigit())).ok_or("--explain needs 32 hexadecimal digits")?;
                explain = Some(u128::from_str_radix(&v, 16).map_err(|e| e.to_string())?);
                continue;
            }
            "--formats" => { 
                let folder = args.next().filter(|f| std::path::Path::new(f).is_dir()).ok_or("--formats needs a folder")?;
                let (f, wrong) = Formats::load(std::path::Path::new(&folder));
                if !wrong.is_empty() { return Err(wrong.join("\n")) }
                known.formats = f;
                continue;
            }
            _ => {}
        }
        let mut num = || args.next().and_then(|v| v.parse::<f32>().ok()).filter(|v| *v >= 0.0).ok_or(format!("{a} needs a number"));
        match a.as_str() {
            "--json" => json = true,
            "--rate" => rate = num()? as u32,
            "--low" => cfg.low_hz = num()?,
            "--high" => cfg.high_hz = num()?,
            "--candidates" => cfg.candidates = num()? as usize,
            "--threads" => cfg.threads = (num()? as usize).max(1),
            "--repeats" => cfg.max_repeats = match num()? as usize { n @ (1 | 2 | 4) => n, _ => return Err("--repeats is 1, 2 or 4".into()) },
            "-h" | "--help" => { println!("{USAGE}"); return Ok(()) }
            s if s.starts_with("--") => return Err(format!("unknown option {s}\n{USAGE}")),
            _ => file = Some(a),
        }
    }
    if let Some(v) = explain {
        println!("{}", words(&report::unpack(&v.to_be_bytes()).ok_or("not an ASTR payload")?, &known));
        return Ok(());
    }
    let file = file.ok_or(USAGE)?;
    #[cfg(feature = "report")]
    let reporter = match url {
        Some(_) if file != "-" => return Err("--report needs live audio: a file does not say when it was recorded".into()),
        Some(u) => Some(net::Reporter::start(net::Station::new(&u, &callsign, &grid, dial)?)),
        None => None,
    };
    #[cfg(not(feature = "report"))]
    if url.is_some() || !callsign.is_empty() || !grid.is_empty() || dial != 0.0 { return Err("this build cannot send reports".into()) }
    // `zero`: Unix time of the first sample, if known
    let mut show = |v: Vec<Spot>, zero: Option<f64>| -> Result<(), String> {
        let mut out = std::io::stdout().lock();
        for s in v {
            let unix = zero.map(|z| z + s.time_s);
            #[cfg(feature = "report")]
            if let (Some(r), Some(time)) = (&reporter, unix) {
                r.packet(net::Packet { time, freq_hz: dial + s.freq_hz as f64, snr_db: s.snr_db, drift_hz_s: s.drift_hz_s, copies: s.repeats.next_power_of_two(), payload: s.payload });
            }
            writeln!(out, "{}", line(&s, json, unix, &mut known)).map_err(|e| e.to_string())?
        }
        out.flush().map_err(|e| e.to_string())
    };
    if file == "-" {
        let mut rx = Receiver::new(rate, cfg)?;
        // Taken afresh with every piece of audio, because a sound card's clock drifts away from real time over days.
        let (mut samples, mut zero) = (0u64, None);
        let (mut buf, mut have) = (vec![0u8; rate as usize], 0);
        loop {
            let n = std::io::stdin().lock().read(&mut buf[have..]).map_err(|e| e.to_string())?;
            if n == 0 { break }
            have += n;
            let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).ok().map(|d| d.as_secs_f64());
            let whole = have & !1;
            let a: Vec<f32> = buf[..whole].chunks_exact(2).map(|b| i16::from_le_bytes([b[0], b[1]]) as f32 / 32768.0).collect();
            buf.copy_within(whole..have, 0);
            have -= whole;
            samples += a.len() as u64;
            zero = now.map(|t| t - samples as f64 / rate as f64);
            show(rx.push(&a), zero)?;
        }
        show(rx.finish(), zero)
    } else {
        let (rate, audio) = wav::read(&std::fs::read(&file).map_err(|e| format!("{file}: {e}"))?)?;
        let mut rx = Receiver::new(rate, cfg)?;
        for part in audio.chunks(rate as usize * 10) { show(rx.push(part), None)? }
        show(rx.finish(), None)
    }
}

fn main() { if let Err(e) = run() { eprintln!("{e}"); std::process::exit(2) } }
