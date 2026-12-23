//! Downloads the game's item list and icons from its official data site and keeps them in a
//! cache folder. Everything runs on background threads; results arrive through [`GameData::poll`].

use super::items::ItemDb;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::Duration;

const OFFICIAL: &str = "https://cdn.projectgorgon.com";
const MAX_ITEMS_BYTES: u64 = 100 << 20;
const MAX_ICON_BYTES: u64 = 4 << 20;
const ICON_THREADS: usize = 4;

/// Where to download from and where to keep it.
#[derive(Clone, Debug)]
pub struct Source {
    pub base: String,
    pub dir: PathBuf,
}

impl Source {
    pub fn official(dir: PathBuf) -> Self {
        Self { base: OFFICIAL.into(), dir }
    }
    fn items_file(&self) -> PathBuf {
        self.dir.join("items.json")
    }
    fn version_file(&self) -> PathBuf {
        self.dir.join("version.txt")
    }
    fn icon_file(&self, id: u32) -> PathBuf {
        self.dir.join("icons").join(format!("icon_{id}.png"))
    }
    /// The item list has been downloaded before.
    pub fn is_cached(&self) -> bool {
        self.items_file().is_file()
    }
}

pub enum Event {
    /// An item list is ready: the cached one, then a newer one if there is an update.
    Items(Box<ItemDb>),
    /// Finished; `Err` says why the download or update check failed.
    Done(Result<(), String>),
    Icon(u32, Icon),
}

pub enum Icon {
    Image(egui::ColorImage),
    /// The game has no such icon.
    None,
    /// It couldn't be downloaded; worth trying again later.
    Failed,
}

pub struct GameData {
    ctx: egui::Context,
    source: Source,
    tx: Sender<Event>,
    rx: Receiver<Event>,
    icon_tx: Option<Sender<(u32, String)>>,
    /// The item list is being read, checked or downloaded.
    pub busy: bool,
    /// Bytes of the item list downloaded so far.
    received: Arc<AtomicU64>,
}

impl GameData {
    pub fn new(ctx: &egui::Context, source: Source) -> Self {
        let (tx, rx) = channel();
        Self { ctx: ctx.clone(), source, tx, rx, icon_tx: None, busy: false, received: Arc::default() }
    }

    /// The feature has been used before (its item list is cached).
    pub fn is_cached(&self) -> bool {
        self.source.is_cached()
    }

    pub fn received(&self) -> u64 {
        self.received.load(Ordering::Relaxed)
    }

    /// Read the cached item list, if any, then check for a newer one and download it.
    pub fn start(&mut self) {
        if self.busy {
            return;
        }
        self.busy = true;
        self.received.store(0, Ordering::Relaxed);
        let (source, tx, ctx, received) =
            (self.source.clone(), self.tx.clone(), self.ctx.clone(), self.received.clone());
        std::thread::spawn(move || {
            let send = |e| {
                let _ = tx.send(e);
                ctx.request_repaint();
            };
            let cached = read_cached(&source);
            let version = cached.as_ref().map(|d| d.version.clone());
            if let Some(db) = cached {
                send(Event::Items(Box::new(db)));
            }
            let r = update(&source, version.as_deref(), &received).map(|new| {
                if let Some(db) = new {
                    send(Event::Items(Box::new(db)));
                }
            });
            send(Event::Done(r));
        });
    }

    /// Ask for an icon: from the cache, or downloaded into it.
    pub fn request_icon(&mut self, id: u32, version: &str) {
        let icon_tx = self.icon_tx.get_or_insert_with(|| {
            let (itx, irx) = channel::<(u32, String)>();
            let irx = Arc::new(Mutex::new(irx));
            for _ in 0..ICON_THREADS {
                let (irx, source, tx, ctx) =
                    (irx.clone(), self.source.clone(), self.tx.clone(), self.ctx.clone());
                std::thread::spawn(move || {
                    let agent = agent(30);
                    loop {
                        // The lock is held only while waiting for the next request.
                        let next = irx.lock().map(|r| r.recv());
                        let Ok(Ok((id, version))) = next else { return };
                        let _ = tx.send(Event::Icon(id, icon(&agent, &source, id, &version)));
                        ctx.request_repaint();
                    }
                });
            }
            itx
        });
        let _ = icon_tx.send((id, version.to_string()));
    }

    pub fn poll(&mut self) -> Option<Event> {
        let e = self.rx.try_recv().ok()?;
        if matches!(e, Event::Done(_)) {
            self.busy = false;
        }
        Some(e)
    }
}

fn agent(seconds: u64) -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_connect(Some(Duration::from_secs(10)))
        .timeout_global(Some(Duration::from_secs(seconds)))
        .build()
        .into()
}

fn get(agent: &ureq::Agent, url: &str, max: u64, progress: Option<&AtomicU64>) -> Result<Vec<u8>, String> {
    let fail = |e: &dyn std::fmt::Display| format!("Couldn't download {url}: {e}");
    let mut res = agent.get(url).call().map_err(|e| fail(&e))?;
    let mut body = res.body_mut().as_reader();
    let (mut out, mut buf) = (Vec::new(), vec![0u8; 64 << 10]);
    loop {
        let n = body.read(&mut buf).map_err(|e| fail(&e))?;
        if n == 0 {
            return Ok(out);
        }
        out.extend_from_slice(&buf[..n]);
        if out.len() as u64 > max {
            return Err(fail(&"it's unexpectedly large"));
        }
        if let Some(p) = progress {
            p.store(out.len() as u64, Ordering::Relaxed);
        }
    }
}

/// Write a file in one step, so an interrupted write can't leave half a file behind.
fn write_file(path: &Path, data: &[u8]) -> Result<(), String> {
    let fail = |e: std::io::Error| format!("Couldn't save {}: {e}", path.display());
    std::fs::create_dir_all(path.parent().unwrap_or(Path::new("."))).map_err(fail)?;
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, data).map_err(fail)?;
    std::fs::rename(&tmp, path).map_err(fail)
}

fn read_cached(source: &Source) -> Option<ItemDb> {
    let mut db = ItemDb::parse(&std::fs::read_to_string(source.items_file()).ok()?).ok()?;
    db.version = std::fs::read_to_string(source.version_file()).unwrap_or_default().trim().to_string();
    Some(db)
}

/// Download the item list if the site has a different version from `have`.
fn update(source: &Source, have: Option<&str>, received: &AtomicU64) -> Result<Option<ItemDb>, String> {
    let agent = agent(300);
    let v = get(&agent, &format!("{}/fileversion.txt", source.base), 1 << 10, None)?;
    let version = String::from_utf8_lossy(&v).trim().to_string();
    // A web page or anything else that isn't a version number means the site has a problem.
    if version.is_empty() || !version.bytes().all(|b| b.is_ascii_digit()) {
        return Err("The game's data site didn't give a version number".into());
    }
    if have == Some(version.as_str()) {
        return Ok(None);
    }
    let url = format!("{}/v{version}/data/items.json", source.base);
    let bytes = get(&agent, &url, MAX_ITEMS_BYTES, Some(received))?;
    // Only replace the cached list with one that can be read.
    let text = String::from_utf8(bytes).map_err(|_| "The downloaded item list isn't text".to_string())?;
    let mut db = ItemDb::parse(&text).map_err(|e| format!("The downloaded item list can't be read: {e}"))?;
    if db.items.is_empty() {
        return Err("The downloaded item list is empty".into());
    }
    db.version = version;
    // The version goes last: if saving stops half-way, the list is downloaded again next time.
    let _ = std::fs::remove_file(source.version_file());
    write_file(&source.items_file(), text.as_bytes())?;
    write_file(&source.version_file(), db.version.as_bytes())?;
    Ok(Some(db))
}

fn decode(bytes: &[u8]) -> Option<egui::ColorImage> {
    let img = image::load_from_memory_with_format(bytes, image::ImageFormat::Png).ok()?.to_rgba8();
    Some(egui::ColorImage::from_rgba_unmultiplied([img.width() as usize, img.height() as usize], img.as_raw()))
}

fn icon(agent: &ureq::Agent, source: &Source, id: u32, version: &str) -> Icon {
    let path = source.icon_file(id);
    if let Some(img) = std::fs::read(&path).ok().and_then(|b| decode(&b)) {
        return Icon::Image(img);
    }
    if version.is_empty() {
        return Icon::Failed;
    }
    match get(agent, &format!("{}/v{version}/icons/icon_{id}.png", source.base), MAX_ICON_BYTES, None) {
        // For an icon that doesn't exist the site sends a web page, not an error.
        Ok(bytes) => match decode(&bytes) {
            Some(img) => {
                let _ = write_file(&path, &bytes);
                Icon::Image(img)
            }
            None => Icon::None,
        },
        Err(_) => Icon::Failed,
    }
}

/// A stand-in for the data site, for tests.
#[cfg(test)]
pub mod fake {
    use super::*;
    use std::collections::HashMap;
    use std::io::Write;
    use std::net::TcpListener;

    pub struct Site {
        pub source: Source,
        /// Path → contents. Change it to publish something new.
        pub files: Arc<Mutex<HashMap<String, Vec<u8>>>>,
        /// Every path that was asked for.
        pub asked: Arc<Mutex<Vec<String>>>,
    }

    pub fn png() -> Vec<u8> {
        let mut out = std::io::Cursor::new(Vec::new());
        image::RgbaImage::from_pixel(8, 8, image::Rgba([200, 40, 40, 255]))
            .write_to(&mut out, image::ImageFormat::Png)
            .unwrap();
        out.into_inner()
    }

    impl Site {
        pub fn start(name: &str, version: &str, items: &str) -> Self {
            let dir = std::env::temp_dir().join(format!("pgchat-data-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            let listener = TcpListener::bind("127.0.0.1:0").unwrap();
            let base = format!("http://{}", listener.local_addr().unwrap());
            let files: Arc<Mutex<HashMap<String, Vec<u8>>>> = Arc::default();
            let asked: Arc<Mutex<Vec<String>>> = Arc::default();
            let (f, a) = (files.clone(), asked.clone());
            std::thread::spawn(move || {
                for s in listener.incoming() {
                    let Ok(mut s) = s else { continue };
                    let (mut req, mut buf) = (Vec::new(), [0u8; 2048]);
                    while !req.windows(4).any(|w| w == b"\r\n\r\n") {
                        match s.read(&mut buf) {
                            Ok(n) if n > 0 => req.extend_from_slice(&buf[..n]),
                            _ => break,
                        }
                    }
                    let path = String::from_utf8_lossy(&req).split(' ').nth(1).unwrap_or("").to_string();
                    // Like the real site: a page with status 200 when there is no such file.
                    let body = f.lock().unwrap().get(&path).cloned().unwrap_or(b"<html>not here</html>".to_vec());
                    a.lock().unwrap().push(path);
                    let head = format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len());
                    let _ = s.write_all(head.as_bytes()).and_then(|_| s.write_all(&body));
                }
            });
            let site = Self { source: Source { base, dir }, files, asked };
            site.publish(version, items);
            site
        }

        pub fn publish(&self, version: &str, items: &str) {
            let mut f = self.files.lock().unwrap();
            f.insert("/fileversion.txt".into(), version.as_bytes().to_vec());
            f.insert(format!("/v{version}/data/items.json"), items.as_bytes().to_vec());
        }

        pub fn asked_for(&self, part: &str) -> usize {
            self.asked.lock().unwrap().iter().filter(|p| p.contains(part)).count()
        }
    }

    impl Drop for Site {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.source.dir);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ONE: &str = r#"{"item_1":{"Name":"Cotton","IconId":7}}"#;
    const TWO: &str = r#"{"item_1":{"Name":"Cotton","IconId":7},"item_2":{"Name":"Silk","IconId":8}}"#;

    /// Run one start to the end: the versions that arrived, and how it finished.
    fn run(source: &Source) -> (Vec<(String, usize)>, Result<(), String>) {
        let mut g = GameData::new(&egui::Context::default(), source.clone());
        g.start();
        let mut got = Vec::new();
        for _ in 0..1000 {
            match g.poll() {
                Some(Event::Items(d)) => got.push((d.version.clone(), d.items.len())),
                Some(Event::Done(r)) => return (got, r),
                _ => std::thread::sleep(Duration::from_millis(10)),
            }
        }
        panic!("never finished");
    }

    #[test]
    fn downloads_once_then_only_updates() {
        let site = fake::Site::start("update", "494", ONE);
        assert!(!site.source.is_cached());
        assert_eq!(run(&site.source), (vec![("494".into(), 1)], Ok(())));
        assert!(site.source.is_cached());
        // Next time the cached list is used and only the version is checked.
        assert_eq!(run(&site.source), (vec![("494".into(), 1)], Ok(())));
        assert_eq!((site.asked_for("items.json"), site.asked_for("fileversion")), (1, 2));
        // A new version arrives after the cached list.
        site.publish("495", TWO);
        assert_eq!(run(&site.source), (vec![("494".into(), 1), ("495".into(), 2)], Ok(())));
        // A broken download keeps the good list.
        site.publish("496", "<html>maintenance</html>");
        let (got, r) = run(&site.source);
        assert_eq!(got, [("495".into(), 2)]);
        assert!(r.is_err());
        // So does an unreachable site.
        let offline = Source { base: "http://127.0.0.1:1".into(), dir: site.source.dir.clone() };
        let (got, r) = run(&offline);
        assert_eq!(got, [("495".into(), 2)]);
        assert!(r.is_err());
        site.files.lock().unwrap().insert("/fileversion.txt".into(), b"<html>oops</html>".to_vec());
        assert!(run(&site.source).1.is_err());
    }

    #[test]
    fn icons_are_cached_and_missing_ones_are_not() {
        let site = fake::Site::start("icons", "494", ONE);
        site.files.lock().unwrap().insert("/v494/icons/icon_7.png".into(), fake::png());
        let a = agent(5);
        assert!(matches!(icon(&a, &site.source, 7, "494"), Icon::Image(_)));
        assert!(matches!(icon(&a, &site.source, 7, "494"), Icon::Image(_)));
        assert_eq!(site.asked_for("icon_7.png"), 1, "the second time comes from the cache");
        // The site answers 200 with a web page for this one.
        assert!(matches!(icon(&a, &site.source, 8, "494"), Icon::None));
        assert!(!site.source.icon_file(8).exists());
        let offline = Source { base: "http://127.0.0.1:1".into(), dir: site.source.dir.clone() };
        assert!(matches!(icon(&a, &offline, 7, "494"), Icon::Image(_)));
        assert!(matches!(icon(&a, &offline, 9, "494"), Icon::Failed));
    }
}
