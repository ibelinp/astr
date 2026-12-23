//! astr-rx: decode ASTR from a WAV file, or live from raw audio on standard input.
use astr::{report::{self, kind_name, quantity, Body, Names, Report}, wav, Config, Receiver, Spot};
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
  --explain HEX     say what a payload of 32 hexadecimal digits means, and stop
To report live decodes to a server (see REPORTING.md), give all four:
  --report URL --callsign CALL --grid LOCATOR --dial HZ";

fn hex(p: &[u8; 16]) -> String { p.iter().map(|b| format!("{b:02x}")).collect() }
/// A JSON string. Text packets may hold quotes and backslashes.
fn quote(s: &str) -> String { format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\"")) }

/// The payload's fields, each with a comma in front.
fn fields(r: &Report, names: &Names) -> String {
    let mut o = format!(",\"callsign\":\"{}\",\"node\":{},\"type\":\"{}\",\"uplink\":{},\"rx_window\":{}", names.of(r.call), r.node, kind_name(r.kind), r.uplink, r.rx_window);
    match &r.body {
        Body::Position(p) => {
            o += &format!(",\"temperature_c\":{},\"battery_v\":{:.3},\"solar_v\":{:.1},\"gps\":{},\"group\":{}", p.temperature_c, p.battery_v, p.solar_v, p.gps, p.group);
            if p.gps > 0 { o += &format!(",\"lat\":{:.5},\"lon\":{:.5},\"grid\":\"{}\",\"altitude_m\":{},\"speed_kmh\":{},\"climb_ms\":{:.1}", p.lat, p.lon, p.grid(), p.altitude_m, p.speed_kmh, p.climb_ms) }
        }
        Body::Text(t) => o += &format!(",\"text\":{}", quote(t)),
        Body::Sensor { page, readings } => {
            let list: Vec<_> = readings.iter().map(|r| { let q = quantity(r.quantity);
                format!("{{\"place\":{},\"quantity\":\"{}\",\"value\":{:.*},\"unit\":\"{}\"}}", r.place, q.name, q.decimals, r.value, q.unit) }).collect();
            o += &format!(",\"page\":{page},\"readings\":[{}]", list.join(","));
        }
        Body::Name { node_kind, .. } => o += &format!(",\"node_type\":\"{}\"", kind_name(*node_kind)),
        Body::Raw(v) => o += &format!(",\"bits\":\"{v:023x}\""),
    }
    o
}

/// `unix`: when the burst started, if known.
fn line(s: &Spot, json: bool, unix: Option<f64>, names: &mut Names) -> String {
    let r = report::unpack(&s.payload);
    if let Some(r) = &r { names.learn(r) }
    if json {
        let mut o = format!("{{\"time_s\":{:.2},", s.time_s);
        if let Some(t) = unix { o += &format!("\"unix\":{t:.1},") }
        o += &format!("\"freq_hz\":{:.1},\"drift_hz_s\":{:.3},\"snr_db\":{:.1},\"repeats\":{},\"payload\":\"{}\"", s.freq_hz, s.drift_hz_s, s.snr_db, s.repeats, hex(&s.payload));
        return o + &r.map_or(String::new(), |r| fields(&r, names)) + "}";
    }
    let head = format!("{:8.1} s {:7.1} Hz {:6.1} dB x{} ", s.time_s, s.freq_hz, s.snr_db, s.repeats);
    head + &r.map_or(hex(&s.payload), |r| format!("{}-{} {r}", names.of(r.call), r.node))
}

fn run() -> Result<(), String> {
    let (mut cfg, mut json, mut rate, mut file) = (Config::default(), false, 12000u32, None);
    let (mut url, mut callsign, mut grid, mut dial) = (None, String::new(), String::new(), 0f64);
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
                let r = report::unpack(&u128::from_str_radix(&v, 16).map_err(|e| e.to_string())?.to_be_bytes()).ok_or("not an ASTR payload")?;
                println!("{}-{} {r}", r.call, r.node);
                return Ok(());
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
    let file = file.ok_or(USAGE)?;
    #[cfg(feature = "report")]
    let reporter = match url {
        Some(_) if file != "-" => return Err("--report needs live audio: a file does not say when it was recorded".into()),
        Some(u) => Some(net::Reporter::start(net::Station::new(&u, &callsign, &grid, dial)?)),
        None => None,
    };
    #[cfg(not(feature = "report"))]
    if url.is_some() || !callsign.is_empty() || !grid.is_empty() || dial != 0.0 { return Err("this build cannot send reports".into()) }
    let mut names = Names::default();
    // `zero`: Unix time of the first sample, if known
    let mut show = |v: Vec<Spot>, zero: Option<f64>| -> Result<(), String> {
        let mut out = std::io::stdout().lock();
        for s in v {
            let unix = zero.map(|z| z + s.time_s);
            #[cfg(feature = "report")]
            if let (Some(r), Some(time)) = (&reporter, unix) {
                r.packet(net::Packet { time, freq_hz: dial + s.freq_hz as f64, snr_db: s.snr_db, drift_hz_s: s.drift_hz_s, copies: s.repeats.next_power_of_two(), payload: s.payload });
            }
            writeln!(out, "{}", line(&s, json, unix, &mut names)).map_err(|e| e.to_string())?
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
