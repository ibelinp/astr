//! The 128 payload bits as telemetry. Laid out in SPEC.md, section 6. The bits are described once, here: the receiver's hints for weak packets use the same tables.
use std::{collections::HashMap, fmt};

#[derive(Clone, Debug, PartialEq)]
pub struct Report {
    pub uplink: bool, pub rx_window: bool, pub kind: u8, pub call: Call, pub node: u8,
    pub body: Body,
}
#[derive(Clone, Debug, PartialEq)]
pub enum Body {
    /// All types that begin with a position, also those this program does not know yet.
    Position(Position),
    Text(String),
    /// One piece of a longer text, with 13 characters unless it is the last. `part` counts from 1. See `LongTexts`.
    Part { part: u8, parts: u8, number: u8, text: String },
    /// `to` is None for everybody.
    Message { to: Option<Call>, node: u8, number: u8, text: String },
    Sensor { page: u8, readings: Vec<Reading> },
    /// The callsign in full, and what the node is (a type).
    Name { callsign: String, node_kind: u8 },
    /// 80 bits with a meaning that the owner of the callsign has given this format number. See `formats`.
    Custom { format: u16, bits: u128 },
    /// The 90 bits of a type that has no layout.
    Raw(u128),
}
#[derive(Clone, Debug, PartialEq)]
pub struct Position {
    pub lat: f64, pub lon: f64,
    /// 0: there is no position, `lat` and `lon` mean nothing.
    pub gps: u8, pub group: u8,
    /// Those the type has, in the order of the packet.
    pub values: Vec<Value>,
}
impl Position {
    /// The 6-character Maidenhead square this position is in.
    pub fn grid(&self) -> String {
        let (x, y) = (((self.lon + 180.0) * 12.0).clamp(0.0, 4319.0) as u32, ((self.lat + 90.0) * 24.0).clamp(0.0, 4319.0) as u32);
        [b'A' + (x / 240) as u8, b'A' + (y / 240) as u8, b'0' + (x / 24 % 10) as u8, b'0' + (y / 24 % 10) as u8, b'a' + (x % 24) as u8, b'a' + (y % 24) as u8].map(char::from).iter().collect()
    }
    /// A number by its key, such as "altitude_m". None if the type does not have it or it was not measured.
    pub fn get(&self, key: &str) -> Option<f64> { self.values.iter().find(|v| v.field.key == key)?.value() }
    /// Everything that was measured: the field and its value as text.
    pub fn measured(&self) -> impl Iterator<Item = (&'static Field, String)> + '_ { self.values.iter().filter_map(|v| Some((v.field, v.text()?))) }
}

/// A field of a position packet: value = lo + step * number. The highest number it can hold says that there is no reading.
#[derive(Debug, PartialEq)]
pub struct Field {
    /// Name with unit, for programs.
    pub key: &'static str,
    pub name: &'static str, pub unit: &'static str, pub bits: usize, pub lo: f64, pub step: f64, pub decimals: usize,
    /// If not empty, the number is a place in this list.
    pub list: &'static [&'static str],
    /// How far the next packet may be from this one, in steps: at once, and more for each hour. 0 and 0 for what hardly ever changes. Only a hint for weak packets.
    pub(crate) wander: (f64, f64),
}
impl Field {
    /// The number for "not measured".
    pub fn none(&self) -> u32 { (1 << self.bits) - 1 }
    /// Directions go round: after the highest comes the lowest.
    pub(crate) fn round(&self) -> bool { self.key == "course_deg" }
}
#[derive(Clone, Debug, PartialEq)]
pub struct Value { pub field: &'static Field, pub number: u32 }
impl Value {
    pub fn value(&self) -> Option<f64> { (self.number != self.field.none()).then(|| self.field.lo + self.field.step * self.number as f64) }
    /// Without the unit. A place in a list that is newer than this program is shown as its number.
    pub fn text(&self) -> Option<String> {
        let (f, v) = (self.field, self.value()?);
        Some(if !f.list.is_empty() { f.list.get(self.number as usize).map_or(format!("number {}", self.number), |s| s.to_string()) }
             else if f.key == "climb_ms" { format!("{v:+.*}", f.decimals) } else { format!("{v:.*}", f.decimals) })
    }
}

#[allow(clippy::too_many_arguments)]
const fn f(key: &'static str, name: &'static str, unit: &'static str, bits: usize, lo: f64, step: f64, decimals: usize, wander: (f64, f64)) -> Field { Field { key, name, unit, bits, lo, step, decimals, list: &[], wander } }
const fn list(key: &'static str, name: &'static str, bits: usize, list: &'static [&'static str]) -> Field { Field { key, name, unit: "", bits, lo: 0.0, step: 1.0, decimals: 0, list, wander: (0.0, 0.0) } }
/// Every type with a position begins with the same 46 bits: latitude, longitude, GPS and group. These follow.
/// Changing a line changes the meaning of packets already sent, and so does the order of a list.
const BALLOON: [Field; 6] = [f("altitude_m", "altitude", "m", 12, 0.0, 10.0, 0, (10.0, 150.0)), f("speed_kmh", "speed", "km/h", 7, 0.0, 4.0, 0, (2.0, 10.0)), f("climb_ms", "climb", "m/s", 5, -8.0, 0.5, 1, (2.0, 0.0)),
    f("temperature_c", "temperature", "C", 7, -90.0, 1.0, 0, (2.0, 6.0)), f("battery_v", "battery", "V", 7, 2.0, 0.025, 3, (2.0, 8.0)), f("solar_v", "solar", "V", 6, 0.0, 0.1, 1, (4.0, 20.0))];
const BUOY: [Field; 6] = [f("water_c", "water", "C", 10, -5.0, 0.05, 2, (3.0, 5.0)), f("wave_m", "waves", "m", 8, 0.0, 0.1, 1, (2.0, 4.0)), f("wave_s", "wave period", "s", 5, 0.0, 1.0, 0, (1.5, 1.0)),
    f("speed_kmh", "speed", "km/h", 6, 0.0, 0.1, 1, (4.0, 6.0)), f("course_deg", "course", "deg", 6, 0.0, 360.0 / 63.0, 0, (5.0, 10.0)), f("battery_v", "battery", "V", 6, 2.0, 0.05, 2, (1.0, 2.0))];
const BEACON: [Field; 6] = [f("altitude_m", "altitude", "m", 10, 0.0, 5.0, 0, (2.0, 0.0)), list("what", "what", 5, &["home", "mountain", "repeater", "weather", "lighthouse", "school", "club", "test"]), f("power_dbm", "power", "dBm", 6, -10.0, 1.0, 0, (0.0, 0.0)),
    list("antenna", "antenna", 4, &["wire", "dipole", "vertical", "loop", "beam", "whip"]), f("temperature_c", "temperature", "C", 7, -90.0, 1.0, 0, (2.0, 6.0)), f("battery_v", "battery", "V", 7, 2.0, 0.025, 3, (2.0, 8.0))];
const MOVING: [Field; 5] = [f("altitude_m", "altitude", "m", 10, 0.0, 5.0, 0, (6.0, 60.0)), f("speed_kmh", "speed", "km/h", 8, 0.0, 1.0, 0, (20.0, 40.0)), f("course_deg", "course", "deg", 6, 0.0, 360.0 / 63.0, 0, (8.0, 60.0)),
    list("what", "what", 5, &["walker", "bicycle", "motorcycle", "car", "truck", "boat", "ship", "train", "animal"]), f("battery_v", "battery", "V", 6, 2.0, 0.05, 2, (1.0, 4.0))];
const AIRCRAFT: [Field; 6] = [f("altitude_m", "altitude", "m", 12, 0.0, 10.0, 0, (30.0, 300.0)), f("speed_kmh", "speed", "km/h", 8, 0.0, 4.0, 0, (8.0, 40.0)), f("course_deg", "course", "deg", 7, 0.0, 360.0 / 127.0, 0, (8.0, 60.0)), f("climb_ms", "climb", "m/s", 7, -31.5, 0.5, 1, (5.0, 0.0)),
    list("what", "what", 4, &["airplane", "glider", "helicopter", "drone", "airship", "paraglider", "ultralight"]), f("battery_v", "battery", "V", 6, 2.0, 0.05, 2, (1.0, 4.0))];
/// What follows the position in this type. None if the type has no position. Types 12 and 13 will have one, and nobody knows yet what else.
pub fn position_fields(kind: u8) -> Option<&'static [Field]> {
    Some(match kind { 0 => &BALLOON, 1 => &BUOY, 2 => &BEACON, 8 => &MOVING, 11 => &AIRCRAFT, 12 | 13 => &[], _ => return None })
}

/// `place` is 1 to 5.
#[derive(Clone, Debug, PartialEq)]
pub struct Reading { pub place: u8, pub quantity: u8, pub value: f64 }

/// Types 12 to 14 are free.
pub const KINDS: [&str; 16] = ["balloon", "buoy", "beacon", "text", "sensor", "command", "name", "custom", "moving", "message", "long text", "aircraft", "other", "other", "other", "extension"];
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

/// Puts long texts together from their parts, in any order.
#[derive(Default)]
pub struct LongTexts(HashMap<(Call, u8), (u8, f64, Vec<Option<String>>)>);
impl LongTexts {
    /// The text as far as it is known, with "..." where something is missing. None if this is no part of one. `time` in seconds.
    pub fn add(&mut self, r: &Report, time: f64) -> Option<String> {
        let Body::Part { part, parts, number, text } = &r.body else { return None };
        let (i, n) = (*part as usize - 1, *parts as usize);
        let t = self.0.entry((r.call, r.node)).or_insert_with(|| (*number, time, vec![None; n]));
        // The numbers come round again: another length or other words, or an hour without any part, and it is a new text.
        if t.0 != *number || t.2.len() != n || (time - t.1).abs() > 3600.0 || t.2[i].as_ref().is_some_and(|x| x != text) { *t = (*number, time, vec![None; n]) }
        t.1 = time;
        t.2[i] = Some(text.clone());
        let mut out = String::new();
        for p in &t.2 { match p { Some(p) => out += p, None if out.ends_with("...") => {} None => out += "..." } }
        Some(out.trim_end().to_string())
    }
}

/// None if the bits cannot come from an ASTR node.
pub fn unpack(p: &[u8; 16]) -> Option<Report> {
    let v = u128::from_be_bytes(*p);
    let mut left = 128;
    let mut take = |n: u32| { left -= n; ((v >> left) & ((1u128 << n) - 1)) as u32 };
    let (up, win, kind, call, node) = (take(1), take(1), take(4) as u8, Call::from_number(take(28))?, take(4) as u8);
    let letters = |take: &mut dyn FnMut(u32) -> u32, n: usize| (0..n).map(|_| (32 + take(6) as u8) as char).collect::<String>();
    let body = match (kind, position_fields(kind)) {
        (_, Some(fields)) => {
            let (lat, lon, gps, group) = (take(20), take(21), take(2) as u8, take(3) as u8);
            Body::Position(Position {
                lat: (lat as f64 + 0.5) * 180.0 / (1u32 << 20) as f64 - 90.0, lon: (lon as f64 + 0.5) * 360.0 / (1u32 << 21) as f64 - 180.0, gps, group,
                values: fields.iter().map(|field| Value { field, number: take(field.bits as u32) }).collect(),
            })
        }
        (3, _) => Body::Text(letters(&mut take, 15).trim_end().to_string()),
        (4, _) => {
            let page = take(5) as u8;
            let readings = (1..=5).filter_map(|place| {
                let (n, raw) = (take(6) as u8, take(11));
                let q = quantity(n);
                (n > 0).then(|| Reading { place, quantity: n, value: q.lo + q.step * raw as f64 })
            }).collect();
            Body::Sensor { page, readings }
        }
        (6, _) => {
            let (mut n, what) = ((take(31) as u64) << 32 | take(32) as u64, take(4) as u8);
            let mut c = [0u8; 12];
            for k in c.iter_mut().rev() { *k = match (n % 38) as u8 { 0 => b' ', d @ 1..=10 => b'0' + d - 1, 37 => b'/', d => b'A' + d - 11 }; n /= 38 }
            let callsign = String::from_utf8_lossy(&c).trim_end().to_string();
            // the name must belong to the number in front of it
            if callsign.contains(' ') || (call.callsign().as_deref() != Some(&callsign) && Call::code_of(&callsign) != call) { return None }
            Body::Name { callsign, node_kind: what }
        }
        (7, _) => Body::Custom { format: take(10) as u16, bits: v & ((1 << 80) - 1) },
        (9, _) => {
            let (to, node, number) = (take(28), take(4) as u8, take(4) as u8);
            Body::Message { to: if to == 0 { None } else { Some(Call::from_number(to)?) }, node, number, text: letters(&mut take, 9).trim_end().to_string() }
        }
        (10, _) => {
            let (part, last, number, text) = (take(3) as u8, take(3) as u8, take(4) as u8, letters(&mut take, 13));
            if part > last { return None }
            Body::Part { part: part + 1, parts: last + 1, number, text: if part == last { text.trim_end().to_string() } else { text } }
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
                if p.gps == 0 { write!(f, " no position")? } else { write!(f, " {:.4},{:.4}", p.lat, p.lon)? }
                for (field, v) in p.measured() {
                    if field.key == "what" { write!(f, ", {v}")? } else { write!(f, ", {} {v}{}{}", field.name, if field.unit.is_empty() { "" } else { " " }, field.unit)? }
                }
                Ok(())
            }
            Body::Text(t) => write!(f, " {t}"),
            Body::Part { part, parts, number, text } => write!(f, " {number}, part {part} of {parts}: {}", text.trim_end()),
            Body::Message { to, node, number, text } => match to { Some(c) => write!(f, " {number} to {c}-{node}: {text}"), None => write!(f, " {number} to all: {text}") },
            Body::Custom { format, bits } => write!(f, " format {format}: {bits:020x}"),
            Body::Sensor { page, readings } => {
                write!(f, " page {page}")?;
                for r in readings {
                    let q = quantity(r.quantity);
                    write!(f, "; {} {} {:.*}{}{}", r.place, q.name, q.decimals, r.value, if q.unit.is_empty() { "" } else { " " }, q.unit)?;
                }
                Ok(())
            }
            Body::Name { callsign, node_kind } => write!(f, " {callsign}, {}", kind_name(*node_kind)),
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
        let at = |lat, lon| Position { lat, lon, gps: 3, group: 0, values: vec![] }.grid();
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
    /// Header of N4IP-0 with this type, then the body's 90 bits.
    fn packet(kind: u8, body: u128) -> Option<Report> { unpack(&((kind as u128) << 122 | 0x001198b3c0 << 88 | body & ((1 << 90) - 1)).to_be_bytes()) }

    #[test]
    fn every_position_packet_fits_and_can_say_nothing() {
        for kind in 0..16 {
            let Some(fields) = position_fields(kind) else { continue };
            assert!(fields.iter().map(|f| f.bits).sum::<usize>() <= 44, "type {kind}");
            for x in fields { assert!(x.list.len() < x.none() as usize) }
            let Body::Position(p) = packet(kind, !0).unwrap().body else { panic!() };
            assert_eq!((p.measured().count(), p.gps), (0, 3), "type {kind}");
            assert_eq!(p.get("altitude_m"), None);
        }
    }

    #[test]
    fn an_old_receiver_maps_new_types() {
        let Body::Position(p) = packet(12, (690_000 << 70) | (575_000 << 49) | 2 << 47 | 12345).unwrap().body else { panic!() };
        assert!((p.lat - 28.446).abs() < 0.01 && (p.lon + 81.29).abs() < 0.01 && p.gps == 2, "{p:?}");
        assert_eq!(packet(15, 7).unwrap().body, Body::Raw(7));
    }

    #[test]
    fn long_texts() {
        let part = |i: u128, last: u128, number: u128, text: &str| { let t = text.bytes().chain(std::iter::repeat(b' ')).take(13).fold(0u128, |v, c| v << 6 | (c - 32) as u128); packet(10, i << 87 | last << 84 | number << 80 | t << 2) };
        let (a, b, c) = (part(0, 2, 5, "HELLO, WORLD ").unwrap(), part(1, 2, 5, "THIS IS A LON").unwrap(), part(2, 2, 5, "G TEXT").unwrap());
        let mut t = LongTexts::default();
        assert_eq!(t.add(&c, 0.0).unwrap(), "...G TEXT");
        assert_eq!(t.add(&a, 30.0).unwrap(), "HELLO, WORLD ...G TEXT");
        assert_eq!(t.add(&b, 60.0).unwrap(), "HELLO, WORLD THIS IS A LONG TEXT");
        assert_eq!(t.add(&b, 90.0).unwrap(), "HELLO, WORLD THIS IS A LONG TEXT");
        assert_eq!(t.add(&part(1, 2, 5, "OTHER WORDS").unwrap(), 120.0).unwrap(), "...OTHER WORDS  ...");
        assert_eq!(t.add(&part(0, 0, 6, "SHORT").unwrap(), 150.0).unwrap(), "SHORT");
        assert!(part(3, 2, 0, "X").is_none() && t.add(&packet(3, 0).unwrap(), 0.0).is_none());
    }
}
