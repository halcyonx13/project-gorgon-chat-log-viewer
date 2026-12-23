//! Drives the whole window with simulated mouse and keyboard input, on a small made-up log.

use crate::app::{App, Page};
use crate::model::game_data::{Source, fake};
use crate::settings::AppSettings;
use egui::{Event, Key, Modifiers, PointerButton, Pos2, Rect, Shape, vec2};

const DAY1: &str = "26-11-20 09:00:00\t**** Logged In As Aldra. Server Dreva. Timezone Offset 13:00:00.\r
26-11-20 09:00:00\t******************** Entering Area: Serbule\r
26-11-20 09:05:00\t[Global] Velka: older cotton chatter\r
";
const DAY2: &str = "26-11-21 09:30:00\t[Global] Velka: farming starts\r
26-11-21 09:30:10\t[Combat] Aldra: Fire Bolt 7 on Wild Boar #11! Dmg: 412 health, 120 armor\r
26-11-21 09:30:20\t[Status] Cotton added to inventory.\r
26-11-21 09:30:20\t[JSON:AddItem] {\"Name\": \"Cotton\", \"TypeId\": 12501, \"Stack\": 1, \"Flags\": []}\r
26-11-21 09:35:00\t[Tell] Aldra->You: switched spot\r
26-11-21 09:35:00\t[Tell] You->Aldra: switched spot\r
26-11-21 09:37:00\t[Status] Cotton x5 added to inventory.\r
26-11-21 09:37:00\t[JSON:AddItem] {\"Name\": \"Cotton\", \"TypeId\": 12501, \"Stack\": 5, \"Flags\": []}\r
26-11-21 09:40:00\t[Global] Velka: farming ends\r
";

const ITEMS: &str = r#"{"item_12501":{"Name":"Cotton","IconId":7},"item_12502":{"Name":"Cotton Shirt","IconId":8},
    "item_1":{"Name":"Empty Bottle","IconId":9}}"#;

struct Driver {
    ctx: egui::Context,
    app: App,
    time: f64,
    shapes: Vec<(Rect, Shape)>,
    copied: Option<String>,
    height: f32,
}

impl Driver {
    fn new(dir: &std::path::Path, source: &Source) -> Self {
        let ctx = egui::Context::default();
        let mut settings = AppSettings::default();
        settings.chat_logs_dir = Some(dir.to_path_buf());
        settings.gorgon_settings_skipped = true;
        settings.live_update = false;
        settings.animations = false;
        settings.timezone = Some("UTC".into());
        settings.tabs = vec![crate::settings::ChatTab::universal(1)];
        let app = App::build(&ctx, settings, true, source.clone());
        let mut d = Self { ctx, app, time: 0.0, shapes: Vec::new(), copied: None, height: 1700.0 };
        for _ in 0..200 {
            d.frame(vec![]);
            if d.app.store.is_some() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        assert!(d.app.store.is_some(), "logs loaded");
        d.settle();
        d
    }

    fn frame(&mut self, events: Vec<Event>) {
        self.time += 0.05;
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1500.0, self.height))),
            time: Some(self.time),
            events,
            ..Default::default()
        };
        let app = &mut self.app;
        let out = self.ctx.run_ui(input, |ui| app.ui_root(ui));
        for c in out.platform_output.commands {
            if let egui::OutputCommand::CopyText(t) = c {
                self.copied = Some(t);
            }
        }
        self.shapes.clear();
        fn walk(clip: Rect, s: Shape, out: &mut Vec<(Rect, Shape)>) {
            match s {
                Shape::Vec(v) => v.into_iter().for_each(|s| walk(clip, s, out)),
                s => out.push((clip, s)),
            }
        }
        for c in out.shapes {
            walk(c.clip_rect, c.shape, &mut self.shapes);
        }
    }

    fn settle(&mut self) {
        for _ in 0..6 {
            self.frame(vec![]);
        }
    }

    fn wheel(&mut self, over: Pos2, dy: f32) {
        self.frame(vec![Event::PointerMoved(over)]);
        self.frame(vec![Event::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            delta: vec2(0.0, dy),
            phase: egui::TouchPhase::Move,
            source: egui::MouseWheelSource::Unknown,
            modifiers: Modifiers::NONE,
        }]);
        for _ in 0..20 {
            self.frame(vec![]);
        }
    }

    /// Wait for something that background work brings on screen.
    fn wait_for(&mut self, text: &str) {
        for _ in 0..300 {
            if self.find(text).is_some() {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
            self.frame(vec![]);
        }
        panic!("\"{text}\" never appeared");
    }

    /// Where a piece of visible text is (the last drawn, so popups win).
    fn find(&self, text: &str) -> Option<Pos2> {
        self.shapes.iter().rev().find_map(|(clip, s)| match s {
            Shape::Text(t) if t.galley.text().contains(text) => {
                let r = t.visual_bounding_rect().intersect(*clip);
                r.is_positive().then(|| r.center())
            }
            _ => None,
        })
    }

    /// Where a piece of text that says exactly this is.
    fn exact(&self, text: &str) -> Pos2 {
        let hit = self.shapes.iter().find_map(|(_, s)| match s {
            Shape::Text(t) if t.galley.text() == text => Some(t.visual_bounding_rect().center()),
            _ => None,
        });
        hit.unwrap_or_else(|| panic!("\"{text}\" isn't on screen"))
    }

    fn at(&self, text: &str) -> Pos2 {
        self.find(text).unwrap_or_else(|| panic!("\"{text}\" isn't on screen"))
    }

    fn click_at(&mut self, pos: Pos2, button: PointerButton) {
        let press = |pressed| Event::PointerButton { pos, button, pressed, modifiers: Modifiers::NONE };
        self.frame(vec![Event::PointerMoved(pos)]);
        self.frame(vec![press(true)]);
        self.frame(vec![press(false)]);
        self.settle();
    }

    fn click(&mut self, text: &str) {
        let p = self.at(text);
        self.click_at(p, PointerButton::Primary);
    }

    /// Right-click a message, then choose a menu entry.
    fn menu(&mut self, on: &str, entry: &str) {
        let p = self.at(on);
        self.click_at(p, PointerButton::Secondary);
        self.click(entry);
    }

    /// Put the cursor in the "Ignore pickups larger than" box, at the end.
    fn click_stack_box(&mut self) {
        let label = self
            .shapes
            .iter()
            .rev()
            .find_map(|(_, s)| match s {
                Shape::Text(t) if t.galley.text() == "Ignore pickups larger than" => Some(t.visual_bounding_rect()),
                _ => None,
            })
            .expect("the size limit is on screen");
        self.click_at(label.right_center() + vec2(45.0, 0.0), PointerButton::Primary);
        self.key(Key::End);
    }

    fn typed(&mut self, text: &str) {
        self.frame(vec![Event::Text(text.into())]);
        self.settle();
    }

    fn key(&mut self, key: Key) {
        for pressed in [true, false] {
            let modifiers = Modifiers::NONE;
            self.frame(vec![Event::Key { key, physical_key: None, pressed, repeat: false, modifiers }]);
        }
        self.settle();
    }
}

fn sample_dir(name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("pgchat-ui-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("Chat-26-11-20.log"), DAY1).unwrap();
    std::fs::write(dir.join("Chat-26-11-21.log"), DAY2).unwrap();
    dir
}

#[test]
fn drop_rate_calculator_by_mouse_and_keyboard() {
    let dir = sample_dir("drops");
    let site = fake::Site::start("ui", "494", ITEMS);
    site.files.lock().unwrap().insert("/v494/icons/icon_7.png".into(), fake::png());
    let mut d = Driver::new(&dir, &site.source);

    // Without an item the menu has no drop rate entries.
    let p = d.at("farming starts");
    d.click_at(p, PointerButton::Secondary);
    assert!(d.find("Copy raw log line").is_some() && d.find("Drop Rate Start").is_none());
    d.key(Key::Escape);

    // Choose an item with the keyboard, then another by clicking it.
    d.click("Drop rates");
    assert!(site.asked.lock().unwrap().is_empty(), "nothing is downloaded before the first use");
    d.click("Search for an item");
    d.typed("cotton");
    d.wait_for("Cotton Shirt");
    assert_eq!(site.asked_for("items.json"), 1);
    d.key(Key::ArrowDown);
    d.key(Key::Enter);
    let by_key = d.app.settings.drops.item.clone().expect("Enter chooses the highlighted item");
    assert!(by_key != "Cotton" && by_key.contains("Cotton"), "{by_key}");
    d.click("Change the item");
    d.typed("cotton");
    // The first suggestion is the exact name.
    let p = d.at("cotton") + vec2(0.0, 34.0);
    d.click_at(p, PointerButton::Primary);
    assert_eq!(d.app.settings.drops.item.as_deref(), Some("Cotton"));

    // Icons are fetched once each and kept, except the one the site doesn't have.
    let icons = site.source.dir.join("icons");
    for _ in 0..200 {
        if site.asked_for("icon_8") > 0 && icons.join("icon_7.png").exists() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
        d.frame(vec![]);
    }
    d.settle();
    assert_eq!((site.asked_for("icon_7"), site.asked_for("icon_8")), (1, 1));
    assert!(icons.join("icon_7.png").exists() && !icons.join("icon_8.png").exists());

    // Set the range by right-clicking messages.
    d.app.page = Page::Chat;
    d.settle();
    d.menu("farming starts", "Drop Rate Start");
    assert_eq!(d.app.page, Page::Chat);
    d.menu("farming ends", "Drop Rate End");
    assert_eq!(d.app.page, Page::Drops, "the page opens once the range is complete");
    d.settle();
    // By default only single pickups count.
    d.at("You can right-click messages anywhere in the app to set a starting and ending time.");
    d.at("Length");
    d.click("📋 Copy");
    assert!(d.copied.as_ref().unwrap().contains("| Collected: 1 | Per minute: 0.10 |"));
    d.at("Not counted: 1 pickup (5 items)");
    // A higher number lets the stack of 5 in; so does an empty box or a cleared checkbox.
    d.click_stack_box();
    d.key(Key::Backspace);
    assert_eq!(d.app.settings.drops.max_stack, 0);
    d.at("0.60");
    d.typed("x4");
    assert_eq!(d.app.settings.drops.max_stack, 4);
    d.at("Not counted: 1 pickup (5 items)");
    d.typed("0");
    assert_eq!(d.app.settings.drops.max_stack, 40);
    assert!(d.find("Not counted").is_none());
    d.app.settings.drops.max_stack = 1;
    d.click("Timeline");
    d.at("Not counted");
    d.click("Ignore pickups larger than");
    assert!(!d.app.settings.drops.ignore_large && d.find("Not counted").is_none());
    for text in ["10m", "0.60", "≈ 36.00", "Per hour (estimated)", "Wild Boar", "Serbule"] {
        assert!(d.find(text).is_some(), "{text} is shown");
    }

    // The note's ring shows its text on hover.
    let ring = d
        .shapes
        .iter()
        .find_map(|(_, s)| match s {
            Shape::Circle(c) if c.radius == 10.0 && c.fill == egui::Color32::TRANSPARENT => Some(c.center),
            _ => None,
        })
        .expect("a ring for the note");
    assert!(d.find("switched spot").is_none());
    // Without the usual delay: egui hovers on the next frame and sizes the tooltip on another.
    d.frame(vec![Event::PointerMoved(ring)]);
    d.frame(vec![]);
    d.frame(vec![]);
    assert!(d.find("switched spot").is_some());

    // The rate per minute is the middle one of five figures.
    let x = |t: &str| d.exact(t).x;
    assert!(x("Collected") < x("Total time") && x("Total time") < x("Per minute"));
    assert!(x("Per minute") < x("Per hour (estimated)") && x("Per hour (estimated)") < x("Enemy types"));
    assert!((x("Per minute") * 2.0 - x("Total time") - x("Per hour (estimated)")).abs() < 2.0, "it is centred");
    // The enemy list ends with the total, which is no longer a figure of its own.
    assert!(d.exact("Total enemies fought").y > d.exact("Wild Boar").y);

    // Copy the text report.
    d.click("📋 Copy");
    assert_eq!(
        d.copied.as_deref(),
        Some(
            "Serbule Cotton Farm Results / Time: 10m | Collected: 6 | Per minute: 0.60 | Number of unique enemy types: 1 | Top 1 enemy types: Wild Boar"
        )
    );

    // Another item over the same range recalculates; clearing one keeps the other.
    d.click("Change the item");
    d.typed("empty bottle");
    d.key(Key::Enter);
    d.click("📋 Copy");
    assert!(d.copied.as_ref().unwrap().contains("Empty Bottle Farm Results / Time: 10m | Collected: 0"));
    d.click("Clear time range");
    assert!(d.app.settings.drops.start.is_none() && d.app.settings.drops.item.is_some());
    // Raw log lines offer the same entries.
    d.click("Raw logs");
    d.menu("farming starts", "Drop Rate Start");
    d.menu("farming ends", "Drop Rate End");
    assert_eq!(d.app.page, Page::Drops);
    d.click("Clear item");
    assert!(d.app.settings.drops.item.is_none() && d.app.settings.drops.end.is_some());

    // The right-click option clears everything.
    d.click("Search for an item");
    d.typed("cotton");
    d.key(Key::Enter);
    d.app.page = Page::Chat;
    d.settle();
    d.menu("farming starts", "Clear drop rate calculator");
    let s = &d.app.settings.drops;
    assert!(s.item.is_none() && s.start.is_none() && s.end.is_none());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn farming_sessions_can_be_picked() {
    // Pickups at these times before now (seconds), in two files.
    let now = crate::util::time::now_utc();
    let line = |ago: i64, text: &str| {
        let t = crate::util::time::naive_of(now - ago).format("%y-%m-%d %H:%M:%S").to_string();
        format!("{t}\t{text}\r\n")
    };
    let pickup = |ago: i64, n: u32| line(ago, &format!("[Status] Cotton x{n} added to inventory."));
    let (h, m) = (3600, 60);
    let login = "**** Logged In As Aldra. Server Dreva. Timezone Offset 00:00:00.";
    let old = 40 * 24 * h;
    let recent = 75 * h + 30;
    let dir = std::env::temp_dir().join(format!("pgchat-ui-blocks-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let name = |ago: i64| format!("Chat-{}.log", crate::util::time::naive_of(now - ago).format("%y-%m-%d"));
    std::fs::write(dir.join(name(old)), line(old, login) + &pickup(old - 5, 77)).unwrap();
    let text = [
        line(recent, login),
        // 40 minutes, 9 items.
        pickup(recent, 2),
        pickup(recent - 20 * m, 3),
        pickup(recent - 40 * m, 4),
        // 35 minutes later: 2 hours, 10 items.
        pickup(recent - 75 * m, 1),
        pickup(recent - 100 * m, 1),
        pickup(recent - 125 * m, 1),
        pickup(recent - 150 * m, 1),
        pickup(recent - 175 * m, 1),
        pickup(recent - 195 * m, 5),
        // Much later: one pickup.
        pickup(5 * h + 10 * m + 30, 6),
    ]
    .concat();
    std::fs::write(dir.join(name(recent)), text).unwrap();
    let site = fake::Site::start("blocks", "494", ITEMS);
    let mut d = Driver::new(&dir, &site.source);
    d.click("Drop rates");
    d.click("Search for an item");
    d.typed("cotton");
    d.wait_for("Cotton Shirt");
    d.key(Key::Enter);

    // By default only single pickups make a session, over the last 90 days.
    d.at("The last 90 days");
    assert!(d.find("1h 40m  ·  5 items").is_some() && d.find("9 items").is_none() && d.find("10 items").is_none());
    d.click_stack_box();
    d.key(Key::Backspace);
    d.at("2 sessions under 5 minutes not shown");
    d.app.settings.drops.session_days = 30;
    d.settle();
    d.at("The last 30 days");

    // Sessions under 5 minutes are left out unless the setting says otherwise.
    assert!(d.find("2h  ·  10 items").is_some() && d.find("Under a minute  ·").is_none());
    assert!(d.find("1 session under 5 minutes not shown").is_some());
    d.app.settings.drops.min_block_minutes = 0;
    d.settle();
    assert!(d.find("not shown").is_none());

    // The newest is at the bottom, and the list opens there.
    let y = |t: &str| d.at(t).y;
    assert!(y("2h  ·  10 items") < y("2 days 18 hours between"));
    assert!(y("2 days 18 hours between") < y("Under a minute  ·  6 items"));
    assert!(y("Under a minute  ·  6 items") < y("5 hours 10 minutes ago"));
    assert!(d.find("40m  ·  9 items").is_none(), "older ones are further up");
    // Scrolling up reveals them.
    d.wheel(d.at("Under a minute  ·  6 items"), 600.0);
    let y = |t: &str| d.at(t).y;
    assert!(y("40m  ·  9 items") < y("35 minutes between") && y("35 minutes between") < y("2h  ·  10 items"));
    assert!(d.find("77 items").is_none(), "older than 30 days");

    // Picking one sets the range and shows its report; cancelling clears only the range.
    d.click("2h  ·  10 items");
    assert_eq!(d.app.settings.drops.start.as_ref().map(|s| s.1), Some(4));
    assert_eq!(d.app.settings.drops.end.as_ref().map(|s| s.1), Some(9));
    // The chosen session is filled with the focus colour.
    let at = d.at("2h  ·  10 items");
    let focus = crate::ui::style::t().focus;
    assert!(d.shapes.iter().any(|(_, s)| matches!(s, Shape::Rect(r) if r.fill == focus && r.rect.contains(at))));
    assert!(d.find("Per hour").is_some() && d.find("estimated").is_none(), "2 hours is not an estimate");
    // The list keeps the wheel to itself, even at its end; elsewhere it scrolls the page.
    d.height = 700.0;
    d.settle();
    let title = d.at("Auto-detected farming sessions");
    let over = d.at("2h  ·  10 items");
    for _ in 0..4 {
        d.wheel(over, -500.0);
    }
    assert!(d.find("5 hours 10 minutes ago").is_some(), "the list is at its end");
    assert_eq!(d.at("Auto-detected farming sessions"), title, "the page stayed where it was");
    d.wheel(d.at("Time range"), -100.0);
    assert!(d.find("Auto-detected farming sessions").is_none_or(|p| p.y < title.y - 50.0));
    d.wheel(d.at("Time range"), 500.0);
    assert_eq!(d.at("Auto-detected farming sessions"), title);
    d.height = 1700.0;
    d.settle();
    d.wheel(d.at("Under a minute  ·  6 items"), 600.0);
    d.click("40m  ·  9 items");
    assert!(d.find("Per hour (estimated)").is_some() && d.find("≈ 13.50").is_some());
    d.click("Cancel selection");
    assert!(d.app.settings.drops.start.is_none() && d.app.settings.drops.item.is_some());

    // A longer allowed pause joins the first two.
    d.app.settings.drops.gap_minutes = 35;
    d.settle();
    assert!(d.find("3h 15m  ·  19 items").is_some() && d.find("35 minutes between").is_none());
    d.click("Settings");
    d.at("Start a new farming session after");
    d.at("Look for farming sessions in the last");
    assert!(d.find("35").is_some() && d.find("minutes").is_some());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn raw_search_and_continuous_feed() {
    let dir = sample_dir("raw");
    let mut d = Driver::new(&dir, &fake::Site::start("raw", "494", ITEMS).source);
    d.click("Raw logs");
    // One file: the newest, without the day before.
    assert!(d.find("farming starts").is_some() && d.find("older cotton").is_none());
    // Search every file.
    d.click("All chat logs");
    d.click("Search all chat logs");
    d.typed("COTTON");
    d.settle();
    assert!(d.find("5 matching lines").is_some());
    // Clicking a result from the other file opens it there.
    d.click("older cotton");
    assert_eq!(d.app.raw.selected, Some(0));
    assert!(d.find("1 / 5").is_some());
    // Enter moves on to the next match, back in the newer file.
    d.click("COTTON");
    d.key(Key::Enter);
    assert_eq!(d.app.raw.selected, Some(1));
    assert!(d.find("2 / 5").is_some());
    d.click("✖");
    // The continuous feed holds both files; its file list can be hidden.
    d.click("All files");
    assert!(d.find("older cotton").is_some() && d.find("farming ends").is_some());
    assert!(d.find("Chat log files").is_some());
    d.click("Hide file list");
    assert!(d.find("Chat log files").is_none() && d.find("Show file list").is_some());
    d.click("One file");
    assert!(d.find("Chat log files").is_some());
    let _ = std::fs::remove_dir_all(&dir);
}
