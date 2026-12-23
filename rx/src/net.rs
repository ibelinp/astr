//! Sends decoded packets to a server in the background, as described in REPORTING.md.
use std::{collections::VecDeque, sync::mpsc::{self, RecvTimeoutError, Sender}, thread::JoinHandle, time::{Duration, Instant}};

const LISTENING: Duration = Duration::from_secs(300);      // empty report when there is nothing else to say
const QUEUE: usize = 1000;                                 // kept while the network is down; the oldest go first
const BATCH: usize = 100;
const FAREWELL: Duration = Duration::from_secs(10);        // longest wait for the last reports when the program ends

pub struct Station { pub url: String, pub callsign: String, pub grid: String, pub dial_hz: f64 }

pub struct Packet { pub time: f64, pub freq_hz: f64, pub snr_db: f32, pub drift_hz_s: f32, pub copies: usize, pub payload: [u8; 16] }

impl Station {
    /// Checks what the operator typed, so mistakes show at the start and not as refused reports later.
    pub fn new(url: &str, callsign: &str, grid: &str, dial_hz: f64) -> Result<Self, String> {
        if !(url.starts_with("https://") || url.starts_with("http://")) { return Err("--report needs an address starting with https://".into()) }
        let callsign = callsign.to_ascii_uppercase();
        let ok = (3..=12).contains(&callsign.len()) && callsign.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'/' || b == b'-')
            && callsign.bytes().any(|b| b.is_ascii_digit()) && callsign.bytes().any(|b| b.is_ascii_alphabetic());
        if !ok { return Err("--callsign needs your station's callsign".into()) }
        let g = grid.as_bytes();
        let pair = |i: usize, lo: u8, hi: u8| g[i..i + 2].iter().all(|c| (lo..=hi).contains(&c.to_ascii_uppercase()));
        if !(grid.is_ascii() && matches!(g.len(), 4 | 6 | 8) && pair(0, b'A', b'R') && pair(2, b'0', b'9')
            && (g.len() < 6 || pair(4, b'A', b'X')) && (g.len() < 8 || pair(6, b'0', b'9'))) {
            return Err("--grid needs a locator such as EL98 or EL98hr".into());
        }
        if !(1e5..=3e9).contains(&dial_hz) { return Err("--dial needs the radio's dial frequency in Hz, such as 14095600".into()) }
        Ok(Station { url: url.into(), callsign, grid: grid.into(), dial_hz })
    }

    fn body<'a>(&self, packets: impl Iterator<Item = &'a Packet>) -> String {
        let list: Vec<String> = packets.map(|p| format!(
            "{{\"time\":{:.2},\"freq_hz\":{:.1},\"snr_db\":{:.1},\"drift_hz_s\":{:.3},\"copies\":{},\"payload\":\"{}\"}}",
            p.time, p.freq_hz, p.snr_db, p.drift_hz_s, p.copies, p.payload.iter().map(|b| format!("{b:02x}")).collect::<String>())).collect();
        format!("{{\"station\":{{\"callsign\":\"{}\",\"grid\":\"{}\",\"dial_hz\":{},\"software\":\"astr-rx {}\"}},\"packets\":[{}]}}",
            self.callsign, self.grid, self.dial_hz, env!("CARGO_PKG_VERSION"), list.join(","))
    }
}

pub struct Reporter { send: Option<Sender<Packet>>, thread: Option<JoinHandle<()>> }

impl Reporter {
    pub fn start(station: Station) -> Self {
        let (send, get) = mpsc::channel::<Packet>();
        let thread = std::thread::spawn(move || {
            let agent: ureq::Agent = ureq::Agent::config_builder().timeout_global(Some(Duration::from_secs(15))).http_status_as_error(false)
                .user_agent(concat!("astr-rx/", env!("CARGO_PKG_VERSION"))).build().into();
            let mut queue: VecDeque<Packet> = VecDeque::new();
            let mut due = Instant::now();                          // when to send next, even with nothing in the queue
            let mut wait = Duration::from_secs(5);
            let mut end: Option<Instant> = None;
            loop {
                match get.recv_timeout(if end.is_some() { Duration::ZERO } else { due.saturating_duration_since(Instant::now()) }) {
                    Ok(p) => {
                        // a moment for others decoded at the same time, unless a failure set a longer wait
                        if queue.is_empty() { due = due.min(Instant::now() + Duration::from_secs(1)) }
                        queue.push_back(p);
                        if queue.len() > QUEUE { queue.pop_front(); }
                        continue;
                    }
                    Err(RecvTimeoutError::Disconnected) if end.is_none() => { end = Some(Instant::now() + FAREWELL); if queue.is_empty() { return } }
                    Err(_) => {}
                }
                let n = queue.len().min(BATCH);
                let sent = agent.post(&station.url).header("Content-Type", "application/json").send(station.body(queue.iter().take(n)));
                let problem = match sent {
                    Ok(mut r) => {
                        let status = r.status().as_u16();
                        if status == 429 || status >= 500 { Some(format!("server answered {status}")) } else {
                            if status != 200 {
                                let why = r.body_mut().read_to_string().unwrap_or_default();
                                eprintln!("report refused ({status}): {}", why.chars().take(200).collect::<String>());
                            }
                            None
                        }
                    }
                    Err(e) => Some(e.to_string()),
                };
                match problem {
                    None => {
                        queue.drain(..n);
                        wait = Duration::from_secs(5);
                        due = Instant::now() + if queue.is_empty() { LISTENING } else { Duration::ZERO };
                        if end.is_some() && queue.is_empty() { return }
                    }
                    Some(why) => {
                        if end.is_some_and(|e| Instant::now() + Duration::from_secs(2) > e) { eprintln!("{} packets were not reported: {why}", queue.len()); return }
                        eprintln!("could not report ({why}), trying again");
                        if end.is_some() { std::thread::sleep(Duration::from_secs(2)) }
                        due = Instant::now() + wait;
                        wait = (wait * 2).min(LISTENING);
                    }
                }
            }
        });
        Reporter { send: Some(send), thread: Some(thread) }
    }

    pub fn packet(&self, p: Packet) { if let Some(s) = &self.send { let _ = s.send(p); } }
}

impl Drop for Reporter {
    /// Gives the last packets a chance to go out.
    fn drop(&mut self) {
        self.send = None;
        if let Some(t) = self.thread.take() { let _ = t.join(); }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn checks_the_operators_input() {
        let ok = |c: &str, g: &str, d: f64| Station::new("https://example.org/api/v1/reports", c, g, d).is_ok();
        assert!(ok("n4ip", "EL98", 14095600.0) && ok("G4ABC/P", "io91wm", 7e6) && ok("K1ABC-2", "FN42aa11", 7e6));
        assert!(!ok("N4", "EL98", 7e6) && !ok("\"N4IP", "EL98", 7e6) && !ok("HELLO", "EL98", 7e6));
        assert!(!ok("N4IP", "EL9", 7e6) && !ok("N4IP", "ZZ98", 7e6) && !ok("N4IP", "EL98zz", 7e6) && !ok("N4IP", "EL98", 14.0956));
        assert!(!ok("N4IP", "É98", 7e6));
    }
}
