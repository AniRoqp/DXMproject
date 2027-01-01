//! Where Roblox's servers are, how far away that is from this PC, and which one to join.
//!
//! Roblox doesn't say how good your own connection to a server will be. What can be known for
//! certain is which data centre a server runs in, and how long this PC takes to reach that data
//! centre. Both are measured or asked for here; nothing is guessed from a map.
//!
//! The data centre numbers come from RoSeal (<https://github.com/RoSeal-Extension/Data>),
//! GPL-3.0 like this program.

use std::collections::{HashMap, HashSet};
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::net::{SocketAddr, TcpStream, ToSocketAddrs};
use std::time::{Duration, Instant};

use serde_json::{json, Value};

use crate::api::{par_map, post_csrf_as};
use crate::types::ServerItem;

pub struct Site {
    pub city: &'static str,
    pub country: &'static str,
    /// A machine in the same data centre that answers; the game servers themselves do not.
    host: &'static str,
    centers: &'static [u32],
    /// Third number of its 128.116.x.y addresses, as named by Roblox's own hosts.
    nets: &'static [u8],
}

const fn site(city: &'static str, country: &'static str, host: &'static str, nets: &'static [u8], centers: &'static [u32]) -> Site {
    Site { city, country, host, centers, nets }
}

#[rustfmt::skip]
pub static SITES: [Site; 22] = [
    site("Singapore", "SG", "sin4-128-116-50-3", &[46, 50, 54, 97], &[295, 372, 416, 417, 430, 440, 441, 455, 456, 462, 465, 513, 514, 515, 516, 517, 25527, 25528, 25529, 25817, 25931, 25939, 26030, 26032, 26033, 26034, 26035, 26036, 26037, 26125]),
    site("Tokyo", "JP", "nrt2-128-116-120-3", &[55, 120], &[337, 377, 425, 25506, 25507, 25508, 25509, 25510, 25543, 25544, 25545, 25546, 26127]),
    site("Osaka", "JP", "lms-aws-ap-northeast-3", &[], &[25825, 25826, 25827, 25828, 25829, 25830, 25832, 25833, 25834, 25835, 25837, 25838, 25839, 25840, 25841, 25842, 25843, 25844, 25845, 25846, 25850, 26129]),
    site("Mumbai", "IN", "bom2-128-116-47-3", &[47, 104], &[359, 518, 519, 520, 521, 522, 533, 534, 25535, 25536, 25537, 25813, 26123]),
    site("Sydney", "AU", "syd1-128-116-51-3", &[51], &[369, 450, 471, 25798, 25804]),
    site("Frankfurt", "DE", "fra2-128-116-5-3", &[5, 44], &[352, 378, 457, 458, 512, 25492, 25494, 25495, 25496, 25497, 25502, 25538, 25853, 26097]),
    site("London", "GB", "lhr4-128-116-31-3", &[31], &[302, 449]),
    site("Paris", "FR", "cdg2-128-116-13-3", &[13], &[437, 448, 26059, 26060, 26061, 26062, 26063, 26064]),
    site("Amsterdam", "NL", "ams2-128-116-21-3", &[21], &[388, 524]),
    site("Dublin", "IE", "", &[], &[25775, 25776, 25777, 25778, 25779, 25781, 25782, 25783, 25784, 26095]),
    site("Ashburn", "US", "iad4-128-116-102-3", &[53, 56, 102], &[299, 363, 366, 386, 390, 401, 418, 426, 427, 428, 438, 439, 442, 473, 474, 475, 476, 477, 478, 479, 480, 481, 482, 485, 486, 488, 489, 491, 503, 504, 505, 506, 507, 508, 509, 510, 511, 523, 525, 526, 527, 528, 530, 531, 532, 535, 536, 537, 25512, 25513, 25514, 25515, 25516, 25862, 26040, 26041, 26057, 26142]),
    site("New York", "US", "lga4-128-116-30-3", &[30, 32], &[387]),
    site("Miami", "US", "mia4-128-116-45-3", &[45, 127], &[332, 374, 432, 433, 434]),
    site("Atlanta", "US", "atl4-128-116-2-3", &[2, 22], &[26021]),
    site("Chicago", "US", "ord2-128-116-48-3", &[48], &[306, 335, 463, 464, 468, 26048, 26049, 26050, 26051, 26052, 26053, 26164]),
    site("Dallas", "US", "dfw2-128-116-95-3", &[14, 95], &[375, 25851]),
    site("Columbus", "US", "lms-aws-us-east-2", &[], &[498, 499, 500, 501, 502, 25517, 25518, 25519, 25520, 25521, 26077, 26079]),
    site("Los Angeles", "US", "lax4-128-116-63-3", &[1, 63, 116], &[365, 370, 380, 383, 397, 403, 404, 405, 412, 413, 414, 415, 429, 435, 436, 447, 490, 26143, 26144, 26149]),
    site("San Jose", "US", "lms-aws-us-west-1", &[], &[25785, 25787, 25788, 25789, 25790, 25791, 25792, 25793, 25795, 25811, 25818, 25819, 25820, 25821, 25822, 25823, 25861, 26074, 26075, 26083]),
    site("Seattle", "US", "sea1-128-116-115-3", &[115], &[431, 460, 487, 529, 25808]),
    site("Boardman", "US", "lms-aws-us-west-2", &[], &[493, 494, 495, 496, 497, 25522, 25523, 25524, 25525, 25526, 25805, 25806]),
    site("São Paulo", "BR", "gru1-128-116-86-3", &[86], &[25774, 25796, 25799, 25809, 25810]),
];

impl Site {
    pub fn label(&self) -> String {
        format!("{}, {}", self.city, self.country)
    }
}

pub fn site_of_center(id: u64) -> Option<usize> {
    let id = u32::try_from(id).ok()?;
    SITES.iter().position(|s| s.centers.contains(&id))
}

pub fn site_of_address(ip: &str) -> Option<usize> {
    let net = ip.strip_prefix("128.116.")?.split('.').next()?.parse().ok()?;
    SITES.iter().position(|s| s.nets.contains(&net))
}

/// Round trips to one data centre, in milliseconds.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Ping {
    pub typical: f32,
    pub best: f32,
    pub worst: f32,
    /// How many of the tries got no answer, out of `tries`.
    pub lost: u8,
    pub tries: u8,
}

impl Ping {
    fn from(times: &[Option<f32>]) -> Option<Self> {
        let mut got: Vec<f32> = times.iter().flatten().copied().collect();
        got.sort_by(f32::total_cmp);
        Some(Self {
            typical: *got.get(got.len() / 2)?,
            best: *got.first()?,
            worst: *got.last()?,
            lost: (times.len() - got.len()) as u8,
            tries: times.len() as u8,
        })
    }
}

/// Opening a connection takes exactly one round trip, and needs no special rights.
fn round_trip(to: &SocketAddr, limit: Duration) -> Option<f32> {
    let start = Instant::now();
    TcpStream::connect_timeout(to, limit).ok()?;
    Some(start.elapsed().as_secs_f32() * 1000.0)
}

fn address(site: usize) -> Option<SocketAddr> {
    let host = SITES.get(site)?.host;
    if host.is_empty() {
        return None;
    }
    (format!("{host}.roblox.com"), 443).to_socket_addrs().ok()?.find(SocketAddr::is_ipv4)
}

pub fn measure(site: usize, tries: usize) -> Option<Ping> {
    let to = address(site)?;
    let times: Vec<_> = (0..tries).map(|_| round_trip(&to, Duration::from_millis(700))).collect();
    Ping::from(&times)
}

pub type Pings = Vec<Option<Ping>>;

/// Measures every data centre and tells each result as soon as it is known. Several at a time:
/// most of the work is waiting, and one that doesn't answer shouldn't hold up the others.
pub fn measure_all(tell: impl Fn(usize, Option<Ping>) + Sync) -> Pings {
    let all: Vec<usize> = (0..SITES.len()).collect();
    par_map(&all, 11, |i| {
        let ping = measure(*i, 5);
        tell(*i, ping);
        ping
    })
}

#[derive(Clone, PartialEq, Debug)]
pub enum Whereabouts {
    Site(usize),
    /// A data centre this version doesn't know.
    Elsewhere(u64),
    Full,
    Closed,
}

#[derive(Debug)]
pub enum LocateError {
    /// Roblox wants fewer questions.
    TooFast,
    Other(String),
}

/// Asks Roblox where a server is, the way its own client does before joining.
///
/// The answer also carries the keys for joining, so it is never written anywhere.
pub fn locate(place: u64, job: &str, cookie: &str) -> Result<Whereabouts, LocateError> {
    let body = json!({ "placeId": place, "gameId": job, "isTeleport": false, "gameJoinAttemptId": new_id() });
    let url = "https://gamejoin.roblox.com/v1/join-game-instance";
    let resp = post_csrf_as(url, body, cookie, "Roblox/WinInet").map_err(|e| match e {
        (429, _) => LocateError::TooFast,
        (_, text) => LocateError::Other(text),
    })?;
    let v: Value = resp.into_json().map_err(|e| LocateError::Other(e.to_string()))?;
    read_whereabouts(&v).ok_or_else(|| LocateError::Other("Roblox did not say where it is.".to_owned()))
}

fn read_whereabouts(v: &Value) -> Option<Whereabouts> {
    let script = &v["joinScript"];
    if script.is_object() {
        let center = script["DataCenterId"].as_u64().filter(|id| *id > 0);
        let address = script["UdmuxEndpoints"][0]["Address"].as_str().or_else(|| script["MachineAddress"].as_str());
        let known = center.and_then(site_of_center).or_else(|| address.and_then(site_of_address));
        return known.map(Whereabouts::Site).or_else(|| center.map(Whereabouts::Elsewhere));
    }
    match v["status"].as_u64()? {
        6 | 22 => Some(Whereabouts::Full),
        3 | 5 | 11 | 12 => Some(Whereabouts::Closed),
        _ => None,
    }
}

/// A random id in the usual 8-4-4-4-12 shape.
fn new_id() -> String {
    use std::hash::{BuildHasher, Hasher};
    let part = || std::collections::hash_map::RandomState::new().build_hasher().finish();
    let (a, b) = (part(), part());
    format!("{:08x}-{:04x}-4{:03x}-a{:03x}-{:012x}", a >> 32, a >> 16 & 0xffff, a & 0xfff, b >> 52, b & 0xffff_ffff_ffff)
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SortBy {
    Nearest,
    ServerPing,
    Emptiest,
    Fullest,
    Fps,
}

impl SortBy {
    pub const ALL: [(Self, &'static str); 5] = [
        (Self::Nearest, "Nearest to you"),
        (Self::ServerPing, "Lowest server ping"),
        (Self::Emptiest, "Fewest players"),
        (Self::Fullest, "Most players"),
        (Self::Fps, "Best FPS"),
    ];
}

/// Everything about servers that can be set.
#[derive(Clone, PartialEq, Debug)]
pub struct ServerConfig {
    pub sort: SortBy,
    pub hide_full: bool,
    /// Ask where servers are as soon as the list opens.
    pub auto_locate: bool,
    /// How many servers to ask about at most.
    pub scan: u32,
    /// Play goes to the nearest server instead of letting Roblox choose.
    pub play_nearest: bool,
    /// Among equally near servers, take the one with fewer people.
    pub prefer_quiet: bool,
    /// Skip servers that run below this many frames a second. 0 is off.
    pub min_fps: u32,
}

impl Default for ServerConfig {
    fn default() -> Self {
        Self {
            sort: SortBy::Nearest,
            hide_full: true,
            auto_locate: true,
            scan: 25,
            play_nearest: false,
            prefer_quiet: false,
            min_fps: 40,
        }
    }
}

impl ServerConfig {
    pub fn to_json(&self) -> Value {
        let sort = SortBy::ALL.iter().position(|s| s.0 == self.sort);
        json!({
            "sort": sort, "hide_full": self.hide_full, "auto_locate": self.auto_locate, "scan": self.scan,
            "play_nearest": self.play_nearest, "prefer_quiet": self.prefer_quiet, "min_fps": self.min_fps,
        })
    }

    pub fn from_json(v: &Value) -> Self {
        let d = Self::default();
        let on = |key: &str, other| v[key].as_bool().unwrap_or(other);
        let number = |key: &str, other: u32, max: u32| v[key].as_u64().map_or(other, |n| n.min(u64::from(max)) as u32);
        Self {
            sort: v["sort"].as_u64().and_then(|i| SortBy::ALL.get(i as usize)).map_or(d.sort, |s| s.0),
            hide_full: on("hide_full", d.hide_full),
            auto_locate: on("auto_locate", d.auto_locate),
            scan: number("scan", d.scan, 100).max(5),
            play_nearest: on("play_nearest", d.play_nearest),
            prefer_quiet: on("prefer_quiet", d.prefer_quiet),
            min_fps: number("min_fps", d.min_fps, 60),
        }
    }
}

/// What has been learned this session. Servers don't move, so answers are kept.
#[derive(Default)]
pub struct Atlas {
    pub pings: Pings,
    pub measuring: bool,
    pub places: HashMap<String, Whereabouts>,
    /// Ids still to be asked about, newest request only.
    pub asking: HashSet<String>,
    pub note: Option<String>,
}

impl Atlas {
    pub fn ping_to(&self, site: usize) -> Option<Ping> {
        self.pings.get(site).copied().flatten()
    }

    pub fn site(&self, job: &str) -> Option<usize> {
        match self.places.get(job)? {
            Whereabouts::Site(s) => Some(*s),
            _ => None,
        }
    }

    /// Data centres by distance, those that answered first.
    pub fn nearest(&self) -> Vec<(usize, Ping)> {
        let mut found: Vec<_> = self.pings.iter().enumerate().filter_map(|(i, p)| Some((i, (*p)?))).collect();
        found.sort_by(|a, b| a.1.typical.total_cmp(&b.1.typical));
        found
    }

    fn distance(&self, job: &str) -> f32 {
        self.site(job).and_then(|s| self.ping_to(s)).map_or(f32::INFINITY, |p| p.typical)
    }

    pub fn sort(&self, list: &mut [&ServerItem], by: SortBy) {
        list.sort_by(|a, b| match by {
            SortBy::Nearest => self.distance(&a.id).total_cmp(&self.distance(&b.id)),
            SortBy::ServerPing => a.ping.unwrap_or(u64::MAX).cmp(&b.ping.unwrap_or(u64::MAX)),
            SortBy::Emptiest => a.playing.cmp(&b.playing),
            SortBy::Fullest => b.playing.cmp(&a.playing),
            SortBy::Fps => b.fps.unwrap_or(0.0).total_cmp(&a.fps.unwrap_or(0.0)),
        });
    }

    /// The best server to join among those whose place is known: open, running well, and near.
    /// Differences under 8 ms can't be felt, so within those the crowd decides.
    pub fn best<'a>(&self, list: impl IntoIterator<Item = &'a ServerItem>, c: &ServerConfig) -> Option<&'a ServerItem> {
        let fine = |s: &&ServerItem| {
            let full = self.places.get(&s.id) == Some(&Whereabouts::Full) || s.playing >= s.max_players;
            !full && s.fps.is_none_or(|f| f >= f64::from(c.min_fps)) && self.distance(&s.id).is_finite()
        };
        let crowd = |s: &ServerItem| if c.prefer_quiet { s.playing as i64 } else { -(s.playing as i64) };
        list.into_iter().filter(fine).min_by_key(|s| ((self.distance(&s.id) / 8.0) as i64, crowd(s)))
    }
}

/// Asks about `jobs` one after the other until told to stop. Returns a reason when it gave up early.
pub fn locate_each(
    place: u64,
    jobs: &[String],
    cookie: &str,
    mut tell: impl FnMut(&str, Whereabouts) -> bool,
) -> Option<String> {
    let mut slow = Duration::from_millis(180);
    let mut refused = 0;
    for job in jobs {
        loop {
            match locate(place, job, cookie) {
                Ok(w) => {
                    if !tell(job, w) {
                        return None;
                    }
                    break;
                }
                Err(LocateError::TooFast) => {
                    refused += 1;
                    if refused > 3 {
                        return Some("Roblox asked for a pause. Try again in a minute.".to_owned());
                    }
                    slow *= 2;
                    std::thread::sleep(Duration::from_millis(1500) * refused);
                }
                Err(LocateError::Other(e)) => return Some(e),
            }
        }
        std::thread::sleep(slow);
    }
    None
}

/// The server Roblox is connected to right now, read from the log it writes itself.
#[derive(Default)]
pub struct LogWatch {
    file: Option<(std::path::PathBuf, u64)>,
    pub address: Option<String>,
}

impl LogWatch {
    /// Reads what was added to the newest log since the last call.
    pub fn refresh(&mut self, dir: &std::path::Path) {
        let newest = std::fs::read_dir(dir)
            .into_iter()
            .flatten()
            .flatten()
            .filter(|e| e.file_name().to_string_lossy().contains("_Player_"))
            .filter_map(|e| Some((e.metadata().ok()?.modified().ok()?, e.path())))
            .max();
        let Some((_, path)) = newest else { return };
        let from = match &self.file {
            Some((p, at)) if *p == path => *at,
            _ => {
                self.address = None;
                0
            }
        };
        let Ok(mut f) = File::open(&path) else { return };
        let size = f.metadata().map_or(0, |m| m.len());
        if size < from || f.seek(SeekFrom::Start(from)).is_err() {
            self.file = None;
            return;
        }
        let mut added = Vec::new();
        // A line still being written is left for the next time.
        if f.take(32 << 20).read_to_end(&mut added).is_err() {
            return;
        }
        let whole = added.iter().rposition(|b| *b == b'\n').map_or(0, |i| i + 1);
        self.read(&String::from_utf8_lossy(&added[..whole]));
        self.file = Some((path, from + whole as u64));
    }

    fn read(&mut self, text: &str) {
        for l in text.lines() {
            if let Some((_, rest)) = l.split_once("UDMUX Address = ") {
                let ip: String = rest.chars().take_while(|c| c.is_ascii_digit() || *c == '.').collect();
                self.address = Some(ip).filter(|ip| !ip.is_empty());
            } else if l.contains("Time to disconnect replication data") || l.contains("Client:Disconnect") {
                self.address = None;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn server(id: &str, playing: u64, fps: f64) -> ServerItem {
        ServerItem { id: id.to_owned(), playing, max_players: 30, ping: Some(100), fps: Some(fps) }
    }

    fn atlas(pings: &[(usize, f32)], places: &[(&str, usize)]) -> Atlas {
        let mut a = Atlas { pings: vec![None; SITES.len()], ..Default::default() };
        for (i, ms) in pings {
            a.pings[*i] = Ping::from(&[Some(*ms)]);
        }
        a.places = places.iter().map(|(id, s)| ((*id).to_owned(), Whereabouts::Site(*s))).collect();
        a
    }

    #[test]
    fn no_data_centre_is_listed_twice() {
        let mut ids = HashSet::new();
        let mut nets = HashSet::new();
        for s in &SITES {
            assert!(s.centers.iter().all(|c| ids.insert(c)), "{}", s.city);
            assert!(s.nets.iter().all(|n| nets.insert(n)), "{}", s.city);
        }
        assert_eq!(SITES[site_of_center(295).unwrap()].city, "Singapore");
        assert_eq!(SITES[site_of_address("128.116.86.33").unwrap()].city, "São Paulo");
        assert_eq!(site_of_address("10.0.0.1"), None);
        assert_eq!(site_of_center(1), None);
    }

    #[test]
    fn join_answers_are_understood() {
        let by = |v: Value| read_whereabouts(&v);
        assert_eq!(by(json!({ "status": 2, "joinScript": { "DataCenterId": 337 } })), Some(Whereabouts::Site(1)));
        let relay = json!({ "status": 2, "joinScript": { "UdmuxEndpoints": [{ "Address": "128.116.5.33" }], "MachineAddress": "10.1.2.3" } });
        assert_eq!(by(relay), Some(Whereabouts::Site(5)));
        assert_eq!(by(json!({ "status": 2, "joinScript": { "DataCenterId": 99999 } })), Some(Whereabouts::Elsewhere(99999)));
        assert_eq!(by(json!({ "status": 22, "joinScript": null })), Some(Whereabouts::Full));
        assert_eq!(by(json!({ "status": 12 })), Some(Whereabouts::Closed));
        assert_eq!(by(json!({ "status": 0 })), None);
        assert_eq!(by(json!({})), None);
    }

    #[test]
    fn the_best_server_is_near_open_and_smooth() {
        let a = atlas(&[(0, 38.0), (1, 104.0), (3, 41.0)], &[("far", 1), ("near", 0), ("full", 0), ("slow", 0), ("near2", 3)]);
        let list = [server("far", 5, 60.0), server("near", 10, 60.0), server("full", 30, 60.0), server("slow", 9, 12.0), server("near2", 20, 60.0), server("unknown", 1, 60.0)];
        let c = ServerConfig::default();
        assert_eq!(a.best(&list, &c).unwrap().id, "near", "38 and 41 ms fall in different 8 ms steps");
        let a = atlas(&[(0, 41.0), (3, 46.0)], &[("near", 0), ("near2", 3)]);
        assert_eq!(a.best(&list, &c).unwrap().id, "near2", "as near, and livelier");
        assert_eq!(a.best(&list, &ServerConfig { prefer_quiet: true, ..c.clone() }).unwrap().id, "near");
        assert!(atlas(&[], &[]).best(&list, &c).is_none(), "never guesses");
    }

    #[test]
    fn unknown_servers_sort_last() {
        let a = atlas(&[(0, 38.0), (1, 104.0)], &[("b", 0), ("c", 1)]);
        let (x, y, z) = (server("a", 1, 60.0), server("b", 2, 60.0), server("c", 3, 60.0));
        let mut list = vec![&x, &z, &y];
        a.sort(&mut list, SortBy::Nearest);
        assert_eq!(list.iter().map(|s| s.id.as_str()).collect::<Vec<_>>(), ["b", "c", "a"]);
        a.sort(&mut list, SortBy::Fullest);
        assert_eq!(list[0].id, "c");
    }

    #[test]
    fn pings_ignore_lost_tries_but_count_them() {
        let p = Ping::from(&[Some(40.0), None, Some(38.0), Some(90.0), None]).unwrap();
        assert_eq!((p.typical, p.best, p.worst, p.lost, p.tries), (40.0, 38.0, 90.0, 2, 5));
        assert_eq!(Ping::from(&[None, None]), None);
    }

    #[test]
    fn settings_survive_saving_and_bad_files() {
        let c = ServerConfig { sort: SortBy::Fps, scan: 60, play_nearest: true, min_fps: 0, ..Default::default() };
        assert_eq!(ServerConfig::from_json(&c.to_json()), c);
        assert_eq!(ServerConfig::from_json(&json!({ "scan": 9999, "sort": 77 })).scan, 100);
        assert_eq!(ServerConfig::from_json(&Value::Null), ServerConfig::default());
    }

    #[test]
    fn ids_look_like_ids() {
        let (a, b) = (new_id(), new_id());
        assert_ne!(a, b);
        assert_eq!(a.split('-').map(str::len).collect::<Vec<_>>(), [8, 4, 4, 4, 12]);
    }

    #[test]
    fn the_log_says_where_roblox_is_connected() {
        let dir = std::env::temp_dir().join(format!("dxm-log-{}", new_id()));
        std::fs::create_dir(&dir).unwrap();
        let log = dir.join("0.700_Player_ABC_last.log");
        let line = "2027-01-01T00:00:00Z,1.0,abc,6 [FLog::Network] UDMUX Address = 128.116.50.33, Port = 5 | RCC Server Address = 10.0.0.1, Port = 5\r\n";
        std::fs::write(&log, format!("start\r\n{line}2027 half a li")).unwrap();
        let mut w = LogWatch::default();
        w.refresh(&dir);
        assert_eq!(w.address.as_deref(), Some("128.116.50.33"));
        use std::io::Write;
        let mut f = std::fs::OpenOptions::new().append(true).open(&log).unwrap();
        write!(f, "ne\r\n[FLog::Network] Time to disconnect replication data: 1\r\n").unwrap();
        w.refresh(&dir);
        assert_eq!(w.address, None);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
