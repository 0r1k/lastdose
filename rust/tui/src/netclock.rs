//! Trusted time taken from the network instead of the system clock, so
//! changing the computer's date cannot fake progress.
//!
//! After a sync the clock advances on a clock that wall-clock changes do not
//! affect. On Linux it also counts the time the machine was suspended. Resyncs
//! fix drift, and lost sleep on other systems.

use std::net::{ToSocketAddrs, UdpSocket};
use std::sync::mpsc::{RecvTimeoutError, channel};
use std::sync::{Arc, LazyLock, Mutex};
use std::thread;
use std::time::{Duration, Instant, SystemTime};

use jiff::{SignedDuration, Timestamp};

/// One network time reading.
#[derive(Clone)]
pub struct Sample {
    /// Network time at the instant `local` was taken.
    pub net: Timestamp,
    pub local: Instant,
    /// False for second-resolution sources such as HTTP Date.
    pub precise: bool,
}

/// Fetches one sample.
pub type Source = Arc<dyn Fn() -> Result<Sample, String> + Send + Sync>;

type Elapsed = Box<dyn Fn() -> Duration + Send + Sync>;

/// Name resolution has no timeout of its own, so a sync stops waiting here.
const SYNC_TIMEOUT: Duration = Duration::from_secs(10);

struct Synced {
    base: Timestamp, // network time at the sync
    ticks: Duration, // elapsed() at the sync
    local: Moment,
    offset: SignedDuration,
}

/// The monotonic and the wall clock read together.
#[derive(Clone, Copy)]
struct Moment {
    mono: Instant,
    wall: SystemTime,
}

impl Moment {
    fn now() -> Self {
        Self { mono: Instant::now(), wall: SystemTime::now() }
    }

    /// How far the wall clock moved from the monotonic one since `self`.
    fn wall_jump(&self, to: &Moment) -> f64 {
        let wall = match to.wall.duration_since(self.wall) {
            Ok(d) => d.as_secs_f64(),
            Err(e) => -e.duration().as_secs_f64(),
        };
        (wall - (to.mono - self.mono).as_secs_f64()).abs()
    }
}

/// Safe to share between threads.
pub struct Clock {
    sources: Vec<Source>,
    elapsed: Elapsed,
    synced: Mutex<Option<Synced>>,
}

/// Public NTP servers, with HTTPS Date headers as a fallback for networks that
/// block UDP port 123.
pub fn default_sources() -> Vec<Source> {
    vec![
        ntp("time.cloudflare.com:123"),
        ntp("time.google.com:123"),
        ntp("pool.ntp.org:123"),
        http_date("https://www.cloudflare.com"),
        http_date("https://www.google.com"),
    ]
}

impl Clock {
    pub fn new(sources: Vec<Source>) -> Self {
        Self { sources, elapsed: Box::new(elapsed), synced: Mutex::new(None) }
    }

    /// Trusted time, or `None` if the clock has never synced.
    pub fn now(&self) -> Option<Timestamp> {
        let synced = self.synced.lock().unwrap();
        let s = synced.as_ref()?;
        let passed = (self.elapsed)().saturating_sub(s.ticks);
        s.base.checked_add(passed).ok()
    }

    /// Network time minus the system clock at the last sync.
    pub fn offset(&self) -> Option<SignedDuration> {
        self.synced.lock().unwrap().as_ref().map(|s| s.offset)
    }

    /// Whether the wall clock and the monotonic clock diverged since the last
    /// sync: the system time was changed or the machine slept.
    pub fn needs_resync(&self) -> bool {
        match self.synced.lock().unwrap().as_ref() {
            Some(s) => s.local.wall_jump(&Moment::now()) > 2.0,
            None => true,
        }
    }

    /// Queries all sources at once and adopts the median of the precise samples
    /// (or of all samples if no precise source answered).
    pub fn sync(&self) -> Result<(), String> {
        let (start, start_ticks) = (Moment::now(), (self.elapsed)());
        let (tx, rx) = channel();
        for source in &self.sources {
            let (source, tx) = (source.clone(), tx.clone());
            thread::spawn(move || tx.send(source()));
        }
        drop(tx);

        let (mut precise, mut coarse, mut errs) = (vec![], vec![], vec![]);
        loop {
            match rx.recv_timeout(SYNC_TIMEOUT.saturating_sub(start.mono.elapsed())) {
                Ok(Ok(s)) if s.precise => precise.push(s),
                Ok(Ok(s)) => coarse.push(s),
                Ok(Err(e)) => errs.push(e),
                Err(RecvTimeoutError::Disconnected) => break,
                Err(RecvTimeoutError::Timeout) => {
                    errs.push("timed out".into());
                    break;
                }
            }
        }
        let samples = if precise.is_empty() { coarse } else { precise };
        if samples.is_empty() {
            return Err(format!("no time server reachable ({})", errs.join("; ")));
        }

        let (local, ticks) = (Moment::now(), (self.elapsed)());
        let slept = ticks.saturating_sub(start_ticks).abs_diff(local.mono - start.mono);
        if slept > Duration::from_secs(1) || start.wall_jump(&local) > 2.0 {
            // An answer from before the sleep would put the clock behind.
            return Err("the machine slept or its clock was changed during the sync".into());
        }
        // Project every sample onto one local instant before comparing them.
        let mut times: Vec<Timestamp> = samples
            .iter()
            .filter_map(|s| s.net.checked_add(local.mono.saturating_duration_since(s.local)).ok())
            .collect();
        times.sort();
        let base = *times.get(times.len() / 2).ok_or("time out of range")?;
        let wall = Timestamp::try_from(local.wall).map_err(|e| e.to_string())?;
        *self.synced.lock().unwrap() =
            Some(Synced { base, ticks, local, offset: base.duration_since(wall) });
        Ok(())
    }
}

/// Anchors [`elapsed`] where only the monotonic clock is available.
static PROCESS_START: LazyLock<Instant> = LazyLock::new(Instant::now);

/// Reads a clock that keeps running while the machine sleeps and that changing
/// the system date does not affect. Only differences are meaningful.
#[cfg(target_os = "linux")]
fn elapsed() -> Duration {
    let mut ts = libc::timespec { tv_sec: 0, tv_nsec: 0 };
    // SAFETY: ts is a valid timespec for the call to fill in.
    if unsafe { libc::clock_gettime(libc::CLOCK_BOOTTIME, &mut ts) } != 0 {
        return PROCESS_START.elapsed();
    }
    Duration::new(ts.tv_sec as u64, ts.tv_nsec as u32)
}

/// Falls back to the monotonic clock. It may stop during sleep; the resync
/// after waking up corrects that.
#[cfg(not(target_os = "linux"))]
fn elapsed() -> Duration {
    PROCESS_START.elapsed()
}

/// Queries an SNTP server (RFC 4330) at `host:port`.
pub fn ntp(addr: &str) -> Source {
    let addr = addr.to_string();
    Arc::new(move || query_ntp(&addr).map_err(|e| format!("{addr}: {e}")))
}

fn query_ntp(addr: &str) -> Result<Sample, String> {
    let text = |e: std::io::Error| e.to_string();
    let mut last = "no address".to_string();
    let mut socket = None;
    for a in addr.to_socket_addrs().map_err(text)? {
        let any = if a.is_ipv4() { "0.0.0.0:0" } else { "[::]:0" };
        match UdpSocket::bind(any).and_then(|s| s.connect(a).map(|()| s)) {
            Ok(s) => {
                socket = Some(s);
                break;
            }
            Err(e) => last = e.to_string(),
        }
    }
    let socket = socket.ok_or(last)?;
    socket.set_read_timeout(Some(Duration::from_secs(3))).map_err(text)?;

    let mut req = [0u8; 48];
    req[0] = 0x23; // LI=0, version 4, mode 3 (client)
    let t1 = Instant::now();
    socket.send(&req).map_err(text)?;
    let mut resp = [0u8; 48];
    let n = socket.recv(&mut resp).map_err(text)?;
    let t4 = Instant::now();
    if n < 48 || resp[0] & 0x07 != 4 || !(1..=15).contains(&resp[1]) {
        return Err("bad NTP response".into());
    }
    let received = ntp_time(&resp[32..40]).ok_or("empty NTP timestamp")?;
    let sent = ntp_time(&resp[40..48]).ok_or("empty NTP timestamp")?;
    // Network delay excluding server processing; half of it is the trip back.
    let serving = Duration::try_from(sent.duration_since(received)).unwrap_or_default();
    let delay = (t4 - t1).saturating_sub(serving);
    let net = sent.checked_add(delay / 2).map_err(|e| e.to_string())?;
    Ok(Sample { net, local: t4, precise: true })
}

/// Seconds between 1900-01-01 and 1970-01-01.
const NTP_EPOCH_OFFSET: i64 = 2_208_988_800;

fn ntp_time(b: &[u8]) -> Option<Timestamp> {
    let sec = i64::from(u32::from_be_bytes(b[0..4].try_into().ok()?));
    let frac = u64::from(u32::from_be_bytes(b[4..8].try_into().ok()?));
    if sec == 0 && frac == 0 {
        return None;
    }
    // The 32-bit counter wraps in 2036; times before 1970 are from the next era.
    let era = if sec < NTP_EPOCH_OFFSET { 1 << 32 } else { 0 };
    Timestamp::new(sec + era - NTP_EPOCH_OFFSET, ((frac * 1_000_000_000) >> 32) as i32).ok()
}

/// Reads the Date header of an HTTPS response (1 second resolution).
pub fn http_date(url: &str) -> Source {
    let url = url.to_string();
    Arc::new(move || {
        let config = ureq::Agent::config_builder()
            .timeout_global(Some(Duration::from_secs(5)))
            .http_status_as_error(false)
            .build();
        let t1 = Instant::now();
        let resp = config.new_agent().head(&url).call().map_err(|e| format!("{url}: {e}"))?;
        let t4 = Instant::now();
        let date = resp
            .headers()
            .get("date")
            .and_then(|d| parse_http_date(d.to_str().ok()?))
            .ok_or_else(|| format!("{url}: no usable Date header"))?;
        // The header is truncated to whole seconds: add half a second plus half
        // the round trip as the best estimate.
        let net = date
            .checked_add(Duration::from_millis(500) + (t4 - t1) / 2)
            .map_err(|e| e.to_string())?;
        Ok(Sample { net, local: t4, precise: false })
    })
}

fn parse_http_date(s: &str) -> Option<Timestamp> {
    jiff::fmt::rfc2822::parse(s).ok().map(|z| z.timestamp())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};

    fn fixed(net: Timestamp, precise: bool) -> Source {
        Arc::new(move || Ok(Sample { net, local: Instant::now(), precise }))
    }

    fn failing() -> Source {
        Arc::new(|| Err("down".into()))
    }

    fn ts(s: &str) -> Timestamp {
        s.parse().unwrap()
    }

    #[test]
    fn now_follows_network_not_system() {
        let net = ts("2041-05-06T07:08:09Z");
        let c = Clock::new(vec![fixed(net, true)]);
        assert!(c.now().is_none(), "unsynced clock must not report time");
        c.sync().unwrap();
        let ahead = c.now().unwrap().duration_since(net);
        assert!(!ahead.is_negative() && ahead < SignedDuration::from_secs(1));
        assert!(c.offset().unwrap() > SignedDuration::from_hours(24 * 365));
        assert!(!c.needs_resync());
    }

    #[test]
    fn median_and_precise_preferred() {
        let base = ts("2030-01-01T00:00:00Z");
        let at = |secs| base + SignedDuration::from_secs(secs);
        let c = Clock::new(vec![
            fixed(base, true),
            fixed(at(3600), true), // a liar
            fixed(at(2), true),
            fixed(at(-48 * 3600), false), // coarse, ignored
            failing(),
        ]);
        c.sync().unwrap();
        let d = c.now().unwrap().duration_since(base).as_secs();
        assert_eq!(d, 2);
    }

    #[test]
    fn all_sources_fail() {
        let c = Clock::new(vec![failing(), failing()]);
        assert!(c.sync().is_err());
        assert!(c.now().is_none());
    }

    /// Sleep stops the monotonic clock but not elapsed, so the time asleep
    /// counts right after waking up, before any network is available.
    #[test]
    fn sleep_counts_without_network() {
        const HOUR: u64 = 3600;
        let net = ts("2030-01-01T00:00:00Z");
        let slept = Arc::new(AtomicU64::new(0));
        let mode = Arc::new(AtomicU64::new(0)); // 0 answers, 1 offline, 2 sleeps first
        let (s, m) = (slept.clone(), mode.clone());
        let mut c = Clock::new(vec![Arc::new(move || match m.load(Ordering::SeqCst) {
            0 => fixed(net, true)(),
            1 => Err("down".into()),
            _ => {
                s.fetch_add(HOUR, Ordering::SeqCst);
                fixed(net, true)()
            }
        })]);
        let s = slept.clone();
        c.elapsed =
            Box::new(move || PROCESS_START.elapsed() + Duration::from_secs(s.load(Ordering::SeqCst)));
        c.sync().unwrap();

        slept.store(8 * HOUR, Ordering::SeqCst);
        mode.store(1, Ordering::SeqCst);
        assert!(c.sync().is_err());
        assert_eq!(c.now().unwrap().duration_since(net).as_hours(), 8);

        // An answer fetched before falling asleep is stale and must be rejected.
        mode.store(2, Ordering::SeqCst);
        assert!(c.sync().is_err(), "a sync interrupted by sleep must fail");
        assert_eq!(c.now().unwrap().duration_since(net).as_hours(), 9);
    }

    #[test]
    fn ntp_against_local_server() {
        let server = UdpSocket::bind("127.0.0.1:0").unwrap();
        let addr = server.local_addr().unwrap().to_string();
        let time = ts("2029-02-03T04:05:06.5Z");
        thread::spawn(move || {
            let mut buf = [0u8; 48];
            let (_, peer) = server.recv_from(&mut buf).unwrap();
            let mut resp = [0u8; 48];
            resp[0] = 0x24; // version 4, mode 4 (server)
            resp[1] = 2; // stratum
            for at in [32, 40] {
                let sec = (time.as_second() + NTP_EPOCH_OFFSET) as u32;
                resp[at..at + 4].copy_from_slice(&sec.to_be_bytes());
                resp[at + 4..at + 8].copy_from_slice(&(1u32 << 31).to_be_bytes());
            }
            server.send_to(&resp, peer).unwrap();
        });
        let d = ntp(&addr)().unwrap().net.duration_since(time);
        assert!(!d.is_negative() && d < SignedDuration::from_millis(100), "{d}");
    }

    #[test]
    fn date_formats() {
        let want = Some(ts("2026-12-25T02:14:59Z"));
        assert_eq!(parse_http_date("Fri, 25 Dec 2026 02:14:59 GMT"), want);
        // One second after the 2036 wrap of the NTP counter.
        let after_wrap = ntp_time(&[0, 0, 0, 1, 0, 0, 0, 0]);
        assert_eq!(after_wrap, Some(ts("2036-02-07T06:28:17Z")));
    }
}
