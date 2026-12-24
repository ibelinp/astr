//! Files that say what the 80 bits of custom packets mean, one for each callsign and format number. formats/README.md explains them.
use serde_json::Value;
use std::{collections::HashMap, path::Path};

pub struct Format { pub call: String, pub number: u16, pub name: String, pub fields: Vec<Field> }
/// Value = low + step * number.
pub struct Field { pub name: String, pub unit: String, bits: u32, low: f64, step: f64, decimals: usize }
/// One value, ready to show.
#[derive(Debug, PartialEq)]
pub struct Shown { pub name: String, pub text: String, pub unit: String }

/// Digits after the point when this number is written out.
fn decimals(v: f64) -> usize { format!("{v}").split_once('.').map_or(0, |p| p.1.len()) }
/// Names and units end up on screens and in tables: short, on one line, ordinary signs only.
fn plain(v: &Value, longest: usize) -> Option<String> { v.as_str().filter(|s| s.chars().count() <= longest && !s.chars().any(|c| c.is_control() || "<>\"\\".contains(c))).map(|s| s.trim().to_string()) }

impl Format {
    pub fn parse(text: &str) -> Result<Format, String> {
        let v: Value = serde_json::from_str(text).map_err(|e| e.to_string())?;
        let call = v["call"].as_str().map(|c| c.trim().to_ascii_uppercase()).filter(|c| (3..=12).contains(&c.len()) && c.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'/')).ok_or("\"call\" is not a callsign")?;
        let number = v["format"].as_u64().filter(|n| *n < 1024).ok_or("\"format\" is not a number from 0 to 1023")? as u16;
        let name = plain(&v["name"], 40).filter(|n| !n.is_empty()).ok_or("\"name\" is missing, too long or has unusual signs")?;
        let mut fields = vec![];
        for (i, f) in v["fields"].as_array().ok_or("\"fields\" is missing")?.iter().enumerate() {
            let bad = |what: &str| format!("field {}: {what}", i + 1);
            let name = plain(&f["name"], 40).filter(|n| !n.is_empty()).ok_or_else(|| bad("\"name\" is missing, too long or has unusual signs"))?;
            let unit = if f["unit"].is_null() { String::new() } else { plain(&f["unit"], 12).ok_or_else(|| bad("\"unit\" is too long or has unusual signs"))? };
            let bits = f["bits"].as_u64().filter(|b| (1..=32).contains(b)).ok_or_else(|| bad("\"bits\" is not a number from 1 to 32"))? as u32;
            let number = |key: &str, usual: f64| if f[key].is_null() { Ok(usual) } else { f[key].as_f64().filter(|v| v.abs() < 1e12).ok_or_else(|| bad(&format!("\"{key}\" is not a usable number"))) };
            let (low, step) = (number("low", 0.0)?, number("step", 1.0)?);
            if step == 0.0 { return Err(bad("\"step\" is 0")) }
            fields.push(Field { name, unit, bits, low, step, decimals: decimals(low).max(decimals(step)).min(9) });
        }
        let bits: u32 = fields.iter().map(|f| f.bits).sum();
        if bits == 0 || bits > 80 { return Err(format!("the fields have {bits} bits, 1 to 80 will do")) }
        Ok(Format { call, number, name, fields })
    }
    /// The values in the lowest 80 bits, from the first bit on.
    pub fn read(&self, bits: u128) -> Vec<Shown> {
        let mut left = 80;
        self.fields.iter().map(|f| {
            left -= f.bits;
            let n = (bits >> left) as u64 & ((1u64 << f.bits) - 1);
            Shown { name: f.name.clone(), text: format!("{:.*}", f.decimals, f.low + f.step * n as f64), unit: f.unit.clone() }
        }).collect()
    }
    pub fn words(&self, bits: u128) -> String {
        let list: Vec<_> = self.read(bits).into_iter().map(|v| format!("{} {}{}{}", v.name, v.text, if v.unit.is_empty() { "" } else { " " }, v.unit)).collect();
        format!("{}: {}", self.name, list.join(", "))
    }
}

/// All formats that are known, by callsign and number.
#[derive(Default)]
pub struct Formats(HashMap<(String, u16), Format>);
impl Formats {
    /// Every .json file of a folder, and what is wrong with those that cannot be used. A folder that is not there has none.
    pub fn load(folder: &Path) -> (Formats, Vec<String>) {
        let (mut all, mut wrong) = (Formats::default(), vec![]);
        let mut files: Vec<_> = std::fs::read_dir(folder).into_iter().flatten().filter_map(|f| Some(f.ok()?.path())).filter(|p| p.extension().is_some_and(|e| e == "json")).collect();
        files.sort();
        for p in files {
            match std::fs::read_to_string(&p).map_err(|e| e.to_string()).and_then(|t| Format::parse(&t)) {
                Err(e) => wrong.push(format!("{}: {e}", p.display())),
                Ok(f) if all.of(&f.call, f.number).is_some() => wrong.push(format!("{}: {} format {} is in another file already", p.display(), f.call, f.number)),
                Ok(f) => { all.0.insert((f.call.clone(), f.number), f); }
            }
        }
        (all, wrong)
    }
    pub fn of(&self, call: &str, number: u16) -> Option<&Format> { self.0.get(&(call.to_string(), number)) }
    pub fn len(&self) -> usize { self.0.len() }
    pub fn is_empty(&self) -> bool { self.0.is_empty() }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn the_files_that_come_with_it() {
        let (all, wrong) = Formats::load(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../formats"));
        assert!(wrong.is_empty(), "{wrong:?}");
        let f = all.of("N4IP", 1023).unwrap();
        // 256, 256, 600, 1 and 3 in 9, 9, 10, 1 and 5 bits, then nothing
        let bits = 256u128 << 71 | 256 << 62 | 600 << 52 | 1 << 51 | 3 << 46;
        assert_eq!(f.words(bits), "Example: panel left 2.56 V, panel right 2.56 V, charge 100.0 mA, heater 1, restarts 3");
    }
    #[test]
    fn says_what_is_wrong() {
        let bad = |s: &str| Format::parse(s).err().unwrap_or_else(|| panic!("{s}"));
        for (text, says) in [("{", "EOF"), (r#"{"format":1}"#, "call"), (r#"{"call":"N4IP","format":1024}"#, "1023"), (r#"{"call":"N4IP","format":1,"name":"a<b"}"#, "name"), (r#"{"call":"N4IP","format":1,"name":"a","fields":[]}"#, "0 bits"),
            (r#"{"call":"N4IP","format":1,"name":"a","fields":[{"name":"x","bits":33}]}"#, "field 1"), (r#"{"call":"N4IP","format":1,"name":"a","fields":[{"name":"x","bits":3,"step":0}]}"#, "step"),
            (r#"{"call":"N4IP","format":1,"name":"a","fields":[{"name":"x","bits":32},{"name":"y","bits":32},{"name":"z","bits":17}]}"#, "81 bits")] { assert!(bad(text).contains(says), "{}", bad(text)) }
        assert_eq!(Format::parse(r#"{"call":"n4ip","format":1,"name":"a","fields":[{"name":"x","bits":32}]}"#).unwrap().words(u128::MAX), "a: x 4294967295");
    }
}
