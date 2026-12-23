//! The 128 payload bits as telemetry. Laid out in SPEC.md, section 6.
use std::{collections::HashMap, fmt};

#[derive(Clone, Debug, PartialEq)]
pub struct Report {
    pub uplink: bool, pub rx_window: bool, pub kind: u8, pub call: Call, pub node: u8,
    pub body: Body,
}
#[derive(Clone, Debug, PartialEq)]
pub enum Body {
    /// Balloons, buoys and beacons.
    Position(Position),
    Text(String),
    Sensor { page: u8, readings: Vec<Reading> },
    /// The callsign in full, and what the node is (a type).
    Name { callsign: String, node_kind: u8 },
    /// The 90 bits of a type that has no layout, or one of the owner's own.
    Raw(u128),
}
#[derive(Clone, Debug, PartialEq)]
pub struct Position {
    pub lat: f64, pub lon: f64, pub altitude_m: u32, pub speed_kmh: u32, pub climb_ms: f64,
    pub temperature_c: i32, pub battery_v: f64, pub solar_v: f64, pub gps: u8, pub group: u8,
}
impl Position {
    /// The 6-character Maidenhead square this position is in.
    pub fn grid(&self) -> String {
        let (x, y) = (((self.lon + 180.0) * 12.0).clamp(0.0, 4319.0) as u32, ((self.lat + 90.0) * 24.0).clamp(0.0, 4319.0) as u32);
        [b'A' + (x / 240) as u8, b'A' + (y / 240) as u8, b'0' + (x / 24 % 10) as u8, b'0' + (y / 24 % 10) as u8, b'a' + (x % 24) as u8, b'a' + (y % 24) as u8].map(char::from).iter().collect()
    }
}
/// `place` is 1 to 5.
#[derive(Clone, Debug, PartialEq)]
pub struct Reading { pub place: u8, pub quantity: u8, pub value: f64 }

pub const KINDS: [&str; 8] = ["balloon", "buoy", "beacon", "text", "sensor", "command", "name", "custom"];
pub fn kind_name(kind: u8) -> &'static str { KINDS.get(kind as usize).copied().unwrap_or("other") }

/// What a reading measures: value = lo + step * number, shown with this many decimals.
pub struct Quantity { pub name: &'static str, pub unit: &'static str, pub lo: f64, pub step: f64, pub decimals: usize }
const fn q(name: &'static str, unit: &'static str, lo: f64, step: f64, decimals: usize) -> Quantity { Quantity { name, unit, lo, step, decimals } }
/// Quantities 1 to 34. Changing a line changes the meaning of packets already sent.
const QUANTITIES: [Quantity; 34] = [
    q("voltage", "V", 0.0, 0.01, 2), q("high voltage", "V", 0.0, 0.1, 1), q("current", "A", -1.024, 0.001, 3), q("high current", "A", -102.4, 0.1, 1),
    q("power", "W", 0.0, 0.1, 1), q("small power", "W", 0.0, 0.001, 3), q("temperature", "C", -100.0, 0.1, 1), q("wide temperature", "C", -273.0, 1.0, 0),
    q("humidity", "%", 0.0, 0.1, 1), q("pressure", "hPa", 0.0, 0.6, 1), q("ground pressure", "hPa", 900.0, 0.1, 1), q("wind", "m/s", 0.0, 0.1, 1),
    q("direction", "deg", 0.0, 0.2, 1), q("rain", "mm", 0.0, 0.1, 1), q("sunlight", "W/m2", 0.0, 1.0, 0), q("brightness", "lux", 0.0, 100.0, 0),
    q("uv", "", 0.0, 0.01, 2), q("level", "m", -10.24, 0.01, 2), q("distance", "m", 0.0, 1.0, 0), q("co2", "ppm", 0.0, 5.0, 0), q("dust", "ug/m3", 0.0, 0.5, 1),
    q("radiation", "uSv/h", 0.0, 0.01, 2), q("magnetic", "uT", -102.4, 0.1, 1), q("acceleration", "g", -10.24, 0.01, 2), q("angle", "deg", -204.8, 0.2, 1),
    q("satellites", "", 0.0, 1.0, 0), q("seconds", "s", 0.0, 1.0, 0), q("hours", "h", 0.0, 1.0, 0), q("signal", "dB", -180.0, 0.1, 1), q("percent", "%", 0.0, 0.1, 1),
    q("ph", "", 0.0, 0.01, 2), q("salinity", "g/kg", 0.0, 0.05, 2), q("frequency error", "ppm", -10.24, 0.01, 2), q("count", "", 0.0, 1.0, 0)];
const NUMBERS: [Quantity; 8] = [q("number a", "", 0.0, 1.0, 0), q("number b", "", 0.0, 1.0, 0), q("number c", "", 0.0, 1.0, 0), q("number d", "", 0.0, 1.0, 0),
    q("number e", "", 0.0, 1.0, 0), q("number f", "", 0.0, 1.0, 0), q("number g", "", 0.0, 1.0, 0), q("number h", "", 0.0, 1.0, 0)];
/// A quantity newer than this program. The bare number is all that can be shown.
const UNKNOWN: Quantity = q("unknown", "", 0.0, 1.0, 0);

pub fn quantity(n: u8) -> &'static Quantity {
    match n { 1..=34 => &QUANTITIES[n as usize - 1], 56..=63 => &NUMBERS[n as usize - 56], _ => &UNKNOWN }
}

const STANDARD: u32 = 262_177_560;      // numbers below are callsigns
const CODES: u32 = 1 << 22;             // the ones after that are codes of longer callsigns

/// The 28 callsign bits: either a callsign or a code for one, which only a name packet tells.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Call(u32);
impl Call {
    pub fn from_number(v: u32) -> Option<Call> { (v < STANDARD + CODES).then_some(Call(v)) }
    pub fn number(self) -> u32 { self.0 }
    pub fn callsign(self) -> Option<String> {
        let mut v = self.0;
        if v >= STANDARD { return None }
        let mut c = [b' '; 6];
        for i in (3..6).rev() { let d = (v % 27) as u8; v /= 27; if d > 0 { c[i] = b'A' + d - 1 } }
        c[2] = b'0' + (v % 10) as u8; v /= 10;
        let d = (v % 36) as u8; v /= 36;
        c[1] = if d < 10 { b'0' + d } else { b'A' + d - 10 };
        c[0] = match v as u8 { 0 => b' ', d @ 1..=10 => b'0' + d - 1, d => b'A' + d - 11 };
        Some(String::from_utf8_lossy(&c).trim().to_string())
    }
    /// The code this callsign goes by, if it is not a standard one.
    fn code_of(callsign: &str) -> Call { Call(STANDARD + (crate::codec::crc24(callsign.as_bytes()) & (CODES - 1))) }
}
/// The callsign, or `?` and six hexadecimal digits while it is not known.
impl fmt::Display for Call {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self.callsign() { Some(c) => f.write_str(&c), None => write!(f, "?{:06X}", self.0 - STANDARD) }
    }
}

/// Callsigns learned from name packets.
#[derive(Default)]
pub struct Names(HashMap<Call, String>);
impl Names {
    pub fn learn(&mut self, r: &Report) { if let Body::Name { callsign, .. } = &r.body { self.0.insert(r.call, callsign.clone()); } }
    pub fn of(&self, c: Call) -> String { self.0.get(&c).cloned().unwrap_or_else(|| c.to_string()) }
}

/// None if the bits cannot come from an ASTR node.
pub fn unpack(p: &[u8; 16]) -> Option<Report> {
    let v = u128::from_be_bytes(*p);
    let mut left = 128;
    let mut take = |n: u32| { left -= n; ((v >> left) & ((1u128 << n) - 1)) as u32 };
    let (up, win, kind, call, node) = (take(1), take(1), take(4) as u8, Call::from_number(take(28))?, take(4) as u8);
    let body = match kind {
        0..=2 => {
            let (lat, lon) = (take(20), take(21));
            let (alt, spd, climb, temp, bat, sol, gps, grp) = (take(12), take(7), take(5), take(7), take(7), take(6), take(2), take(3));
            Body::Position(Position {
                lat: (lat as f64 + 0.5) * 180.0 / (1u32 << 20) as f64 - 90.0, lon: (lon as f64 + 0.5) * 360.0 / (1u32 << 21) as f64 - 180.0,
                altitude_m: alt * 10, speed_kmh: spd * 4, climb_ms: climb as f64 * 0.5 - 8.0, temperature_c: temp as i32 - 90,
                battery_v: 2.0 + bat as f64 * 0.025, solar_v: sol as f64 * 0.1, gps: gps as u8, group: grp as u8,
            })
        }
        3 => Body::Text((0..15).map(|_| (32 + take(6) as u8) as char).collect::<String>().trim_end().to_string()),
        4 => {
            let page = take(5) as u8;
            let readings = (1..=5).filter_map(|place| {
                let (n, raw) = (take(6) as u8, take(11));
                let q = quantity(n);
                (n > 0).then(|| Reading { place, quantity: n, value: q.lo + q.step * raw as f64 })
            }).collect();
            Body::Sensor { page, readings }
        }
        6 => {
            let (mut n, what) = ((take(31) as u64) << 32 | take(32) as u64, take(4) as u8);
            let mut c = [0u8; 12];
            for k in c.iter_mut().rev() { *k = match (n % 38) as u8 { 0 => b' ', d @ 1..=10 => b'0' + d - 1, 37 => b'/', d => b'A' + d - 11 }; n /= 38 }
            let callsign = String::from_utf8_lossy(&c).trim_end().to_string();
            // the name must belong to the number in front of it
            if callsign.contains(' ') || (call.callsign().as_deref() != Some(&callsign) && Call::code_of(&callsign) != call) { return None }
            Body::Name { callsign, node_kind: what }
        }
        _ => Body::Raw(v & ((1 << 90) - 1)),
    };
    Some(Report { uplink: up == 1, rx_window: win == 1, kind, call, node, body })
}

/// One line for people, after the callsign. The test vectors use it too.
impl fmt::Display for Report {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "{}", kind_name(self.kind))?;
        match &self.body {
            Body::Position(p) => {
                if p.gps == 0 { write!(f, " no position")? }
                else { write!(f, " {:.4},{:.4} {} m {} km/h {:+.1} m/s", p.lat, p.lon, p.altitude_m, p.speed_kmh, p.climb_ms)? }
                write!(f, " {} C {:.3} V solar {:.1} V", p.temperature_c, p.battery_v, p.solar_v)
            }
            Body::Text(t) => write!(f, " {t}"),
            Body::Sensor { page, readings } => {
                write!(f, " page {page}")?;
                for r in readings {
                    let q = quantity(r.quantity);
                    write!(f, "; {} {} {:.*}{}{}", r.place, q.name, q.decimals, r.value, if q.unit.is_empty() { "" } else { " " }, q.unit)?;
                }
                Ok(())
            }
            Body::Name { callsign, node_kind } => write!(f, " {callsign} is a {}", kind_name(*node_kind)),
            Body::Raw(v) => write!(f, " {v:023x}"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_test_packets() {
        // packed by the C library; the text was checked against SPEC.md by tools/check_spec.py
        let mut n = 0;
        for l in include_str!("../../vectors/packets.txt").lines().filter(|l| !l.starts_with('#')) {
            let (hex, text) = l.split_once(' ').unwrap();
            let r = unpack(&u128::from_str_radix(hex, 16).unwrap().to_be_bytes()).unwrap();
            assert_eq!(format!("{}-{} {r}", r.call, r.node), text);
            n += 1;
        }
        assert!(n >= 50);
    }

    #[test]
    fn grids() {
        let at = |lat, lon| Position { lat, lon, altitude_m: 0, speed_kmh: 0, climb_ms: 0.0, temperature_c: 0, battery_v: 0.0, solar_v: 0.0, gps: 3, group: 0 }.grid();
        assert_eq!([at(41.714775, -72.727260), at(-34.91, -56.21166), at(28.7292, -81.375), at(89.9999, 179.9999), at(-90.0, -180.0)], ["FN31pr", "GF15vc", "EL98hr", "RR99xx", "AA00aa"]);
    }

    #[test]
    fn a_name_packet_names_the_others() {
        let get = |hex: &str| unpack(&u128::from_str_radix(hex, 16).unwrap().to_be_bytes());
        let name = get("1bf221be52beb5246c66a6c800000000").unwrap();          // astr-tx -c PJ4/N4IP-4 -N 1
        let mut names = Names::default();
        assert_eq!(names.of(name.call), name.call.to_string());
        names.learn(&name);
        assert_eq!((names.of(name.call).as_str(), name.node), ("PJ4/N4IP", 4));
        assert!(get("1bf231be52beb5246c66a6c800000000").is_none(), "a name with someone else's code");
    }
}
