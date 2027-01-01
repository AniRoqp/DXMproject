// SPDX-FileCopyrightText: 2027 AniRoqp
// SPDX-License-Identifier: LicenseRef-PolyForm-Strict-1.0.0

//! What the user arranged and wrote: the order of the menu, and the blocks of the home page.
//!
//! A layout can also be pasted from somebody else, so reading one trusts nothing: unknown parts
//! are dropped, text has a limit, and links can only be web addresses or Roblox places.

use serde_json::{json, Value};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tab {
    Home,
    Charts,
    Friends,
    Avatar,
    Shop,
    Studio,
    Robux,
    Alerts,
    Settings,
}

impl Tab {
    pub const ALL: [(Self, &'static str); 9] = [
        (Self::Home, "Home"),
        (Self::Charts, "Charts"),
        (Self::Friends, "Friends"),
        (Self::Avatar, "Avatar"),
        (Self::Shop, "Shop"),
        (Self::Studio, "Studio"),
        (Self::Robux, "Robux"),
        (Self::Alerts, "Alerts"),
        (Self::Settings, "Settings"),
    ];

    pub fn name(self) -> &'static str {
        Self::ALL[self as usize].1
    }

    /// The pages one goes to all the time. The others are in the menu under the user's picture, or
    /// have a button of their own at the top right.
    fn usually_in_the_bar(self) -> bool {
        !matches!(self, Self::Studio | Self::Robux | Self::Alerts | Self::Settings)
    }
}

#[derive(Clone, PartialEq, Debug)]
pub struct TabItem {
    pub tab: Tab,
    /// In the bar at the top. If not, it is in the menu under the user's picture.
    pub shown: bool,
    /// The user's own word for it. Empty: the usual one.
    pub label: String,
}

impl TabItem {
    pub fn text(&self) -> &str {
        if self.label.trim().is_empty() { self.tab.name() } else { self.label.trim() }
    }
}

#[derive(Clone, PartialEq, Debug, Default)]
pub struct TextCard {
    pub title: String,
    pub body: String,
    pub color: Option<[u8; 3]>,
    /// 0 small, 1 normal, 2 large.
    pub size: u8,
    pub center: bool,
    /// Without the glass behind it.
    pub bare: bool,
}

#[derive(Clone, PartialEq, Debug, Default)]
pub struct LinkButton {
    pub label: String,
    /// A web address, or the number of a Roblox place to join.
    pub target: String,
}

#[derive(Clone, PartialEq, Debug)]
pub enum Block {
    Hero,
    Friends,
    Recent,
    Favorites,
    /// What Roblox picked for the player.
    ForYou,
    Charts,
    Text(TextCard),
    Links { title: String, buttons: Vec<LinkButton> },
    Picture { source: String, height: u16 },
}

const BUILT_IN: [(Block, &str, &str); 6] = [
    (Block::Hero, "hero", "Continue playing and you"),
    (Block::Friends, "friends", "Friends"),
    (Block::Recent, "recent", "Jump back in"),
    (Block::Favorites, "favorites", "Favorites"),
    (Block::ForYou, "for-you", "Recommended by Roblox"),
    (Block::Charts, "charts", "Charts"),
];

impl Block {
    /// Blocks the user made can be edited and deleted; the others can only be hidden.
    pub fn is_own(&self) -> bool {
        matches!(self, Self::Text(_) | Self::Links { .. } | Self::Picture { .. })
    }

    pub fn name(&self) -> String {
        let or = |s: &str, other: &str| if s.trim().is_empty() { other.to_owned() } else { s.trim().to_owned() };
        match self {
            Self::Text(t) => or(&t.title, if t.body.trim().is_empty() { "Text" } else { t.body.trim() }),
            Self::Links { title, .. } => or(title, "Links"),
            Self::Picture { .. } => "Picture".to_owned(),
            _ => BUILT_IN.iter().find(|b| b.0 == *self).map_or("", |b| b.2).to_owned(),
        }
    }
}

#[derive(Clone, PartialEq, Debug)]
pub struct HomeItem {
    pub id: u32,
    pub shown: bool,
    pub block: Block,
}

#[derive(Clone, PartialEq, Debug)]
pub struct Layout {
    /// The name next to the logo.
    pub name: String,
    pub tabs: Vec<TabItem>,
    pub home: Vec<HomeItem>,
}

/// Layouts without this number are from when every page was in the bar.
const VERSION: u64 = 2;
const MAX_BLOCKS: usize = 40;
const MAX_BUTTONS: usize = 24;
const APP_NAME: &str = "DXMproject";

impl Default for Layout {
    fn default() -> Self {
        Self {
            name: APP_NAME.to_owned(),
            tabs: Tab::ALL.map(|(tab, _)| TabItem { tab, shown: tab.usually_in_the_bar(), label: String::new() }).to_vec(),
            home: BUILT_IN.iter().zip(1..).map(|(b, id)| HomeItem { id, shown: true, block: b.0.clone() }).collect(),
        }
    }
}

/// A web address that is safe to hand to the browser.
pub fn web_address(text: &str) -> Option<String> {
    let t = text.trim();
    let ok = (t.starts_with("https://") || t.starts_with("http://")) && !t.chars().any(|c| c.is_whitespace() || c.is_control());
    ok.then(|| t.to_owned())
}

/// A picture on this PC, by drive letter. Network folders are left out: merely looking at one signs
/// Windows in to whoever runs it.
fn is_local_file(text: &str) -> bool {
    let b = text.as_bytes();
    b.len() > 3 && b[0].is_ascii_alphabetic() && b[1] == b':' && matches!(b[2], b'\\' | b'/')
}

/// What to hand to the picture loader, if the source is one it may open.
pub fn picture_uri(source: &str) -> Option<String> {
    let s = source.trim();
    if is_local_file(s) {
        return Some(format!("file://{s}"));
    }
    web_address(s).filter(|u| u.starts_with("https://"))
}

fn short(v: &Value, max: usize) -> String {
    v.as_str().unwrap_or_default().chars().take(max).collect()
}

impl Layout {
    pub fn new_id(&self) -> u32 {
        self.home.iter().map(|h| h.id).max().unwrap_or(0) + 1
    }

    /// Adds a block at the top, where it is seen at once.
    pub fn add(&mut self, block: Block) -> Option<u32> {
        if self.home.len() >= MAX_BLOCKS {
            return None;
        }
        let id = self.new_id();
        self.home.insert(0, HomeItem { id, shown: true, block });
        Some(id)
    }

    pub fn to_json(&self) -> Value {
        let tabs: Vec<_> =
            self.tabs.iter().map(|t| json!({ "tab": t.tab.name(), "shown": t.shown, "label": t.label })).collect();
        let home: Vec<_> = self
            .home
            .iter()
            .map(|h| {
                let mut v = match &h.block {
                    Block::Text(t) => json!({
                        "kind": "text", "title": t.title, "body": t.body, "color": t.color, "size": t.size,
                        "center": t.center, "bare": t.bare,
                    }),
                    Block::Links { title, buttons } => {
                        let list: Vec<_> = buttons.iter().map(|b| json!({ "label": b.label, "target": b.target })).collect();
                        json!({ "kind": "links", "title": title, "buttons": list })
                    }
                    Block::Picture { source, height } => json!({ "kind": "picture", "source": source, "height": height }),
                    other => json!({ "kind": BUILT_IN.iter().find(|b| b.0 == *other).map(|b| b.1) }),
                };
                v["shown"] = json!(h.shown);
                v
            })
            .collect();
        json!({ "version": VERSION, "name": self.name, "tabs": tabs, "home": home })
    }

    pub fn from_json(v: &Value) -> Self {
        let usual = Self::default();
        let shown = |v: &Value| v["shown"].as_bool().unwrap_or(true);
        let crowded = v["version"].as_u64().unwrap_or(0) < VERSION;

        let mut tabs: Vec<TabItem> = Vec::new();
        for t in v["tabs"].as_array().into_iter().flatten() {
            let Some((tab, _)) = Tab::ALL.iter().find(|x| t["tab"] == x.1) else { continue };
            if tabs.iter().all(|x| x.tab != *tab) {
                let shown = shown(t) && (!crowded || tab.usually_in_the_bar());
                tabs.push(TabItem { tab: *tab, shown, label: short(&t["label"], 16) });
            }
        }
        // Tabs that a newer version brings go where that version puts them.
        for (i, t) in usual.tabs.into_iter().enumerate() {
            if tabs.iter().all(|x| x.tab != t.tab) {
                tabs.insert(i.min(tabs.len()), t);
            }
        }

        let mut home: Vec<HomeItem> = Vec::new();
        for h in v["home"].as_array().into_iter().flatten().take(MAX_BLOCKS) {
            let block = match h["kind"].as_str().unwrap_or_default() {
                "text" => Block::Text(TextCard {
                    title: short(&h["title"], 120),
                    body: short(&h["body"], 4000),
                    color: read_color(&h["color"]),
                    size: h["size"].as_u64().unwrap_or(1).min(2) as u8,
                    center: h["center"] == true,
                    bare: h["bare"] == true,
                }),
                "links" => {
                    let list = h["buttons"].as_array().into_iter().flatten().take(MAX_BUTTONS);
                    let buttons = list.map(|b| LinkButton { label: short(&b["label"], 40), target: short(&b["target"], 500) });
                    Block::Links { title: short(&h["title"], 120), buttons: buttons.collect() }
                }
                "picture" => Block::Picture {
                    source: short(&h["source"], 500),
                    height: h["height"].as_u64().unwrap_or(220).clamp(60, 600) as u16,
                },
                kind => match BUILT_IN.iter().find(|b| b.1 == kind) {
                    Some(b) if home.iter().all(|h| h.block != b.0) => b.0.clone(),
                    _ => continue,
                },
            };
            home.push(HomeItem { id: home.len() as u32 + 1, shown: shown(h), block });
        }
        // So do blocks, which go below the one they usually follow.
        let mut above = None;
        for b in BUILT_IN {
            let at = home.iter().position(|h| h.block == b.0).unwrap_or_else(|| {
                let at = above.map_or(0, |i: usize| i + 1);
                home.insert(at, HomeItem { id: home.len() as u32 + 1, shown: true, block: b.0 });
                at
            });
            above = Some(at);
        }
        let name = short(&v["name"], 24);
        Self { name: if name.trim().is_empty() { APP_NAME.to_owned() } else { name }, tabs, home }
    }

    /// As text to send to somebody else.
    pub fn share(&self) -> String {
        let mut v = self.to_json();
        v["dxm"] = json!("layout");
        v.to_string()
    }

    /// A layout somebody sent. Pictures from their disk mean nothing here and are left out.
    pub fn from_shared(text: &str) -> Option<Self> {
        let v: Value = serde_json::from_str(text.trim()).ok()?;
        if v["dxm"] != "layout" {
            return None;
        }
        let mut new = Self::from_json(&v);
        new.home.retain(|h| !matches!(&h.block, Block::Picture { source, .. } if is_local_file(source.trim())));
        Some(new)
    }
}

fn read_color(v: &Value) -> Option<[u8; 3]> {
    let part = |i: usize| v[i].as_u64().and_then(|n| u8::try_from(n).ok());
    Some([part(0)?, part(1)?, part(2)?])
}

/// Moves one entry of a list to another place.
pub fn shift<T>(list: &mut Vec<T>, from: usize, to: usize) {
    if from < list.len() && to < list.len() {
        let item = list.remove(from);
        list.insert(to, item);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn own() -> Layout {
        let mut l = Layout { name: "Base".to_owned(), ..Default::default() };
        l.add(Block::Text(TextCard { title: "Hi".to_owned(), body: "สวัสดี {name}".to_owned(), color: Some([1, 2, 3]), size: 2, center: true, bare: true }));
        l.add(Block::Links { title: "Mine".to_owned(), buttons: vec![LinkButton { label: "Bio".to_owned(), target: "https://aniroqp.pages.dev/".to_owned() }] });
        l.add(Block::Picture { source: r"C:\a.png".to_owned(), height: 300 });
        shift(&mut l.tabs, 0, 3);
        l.tabs[0].label = "Top".to_owned();
        l.tabs[1].shown = false;
        l
    }

    #[test]
    fn a_layout_survives_saving() {
        let l = own();
        let back = Layout::from_json(&l.to_json());
        assert_eq!((&back.name, &back.tabs), (&l.name, &l.tabs));
        let parts = |l: &Layout| l.home.iter().map(|h| (h.shown, h.block.clone())).collect::<Vec<_>>();
        assert_eq!(parts(&back), parts(&l));
    }

    #[test]
    fn nothing_saved_gives_the_usual_layout() {
        assert_eq!(Layout::from_json(&Value::Null), Layout::default());
        assert_eq!(Layout::default().tabs.len(), Tab::ALL.len());
        for (i, (tab, _)) in Tab::ALL.iter().enumerate() {
            assert_eq!(*tab as usize, i);
        }
    }

    #[test]
    fn what_is_new_goes_where_it_usually_is() {
        // Saved by 1.1.0, with the charts moved to the top.
        let v = json!({
            "tabs": [{ "tab": "Avatar" }, { "tab": "Home" }, { "tab": "Studio" }, { "tab": "Settings" }],
            "home": [{ "kind": "charts" }, { "kind": "hero" }, { "kind": "friends" }, { "kind": "recent" }, { "kind": "favorites" },
                { "kind": "text", "title": "Mine" }],
        });
        let l = Layout::from_json(&v);
        let names: Vec<_> = l.home.iter().map(|h| h.block.name()).collect();
        assert_eq!(names[4..], ["Favorites", "Recommended by Roblox", "Mine"]);
        assert_eq!(l.tabs.iter().position(|t| t.tab == Tab::Shop), Some(4));
        let bar: Vec<_> = l.tabs.iter().filter(|t| t.shown).map(|t| t.tab.name()).collect();
        assert_eq!(bar, ["Avatar", "Charts", "Friends", "Home", "Shop"], "1.1.0 had everything in the bar");
        let ids: std::collections::HashSet<_> = l.home.iter().map(|h| h.id).collect();
        assert_eq!(ids.len(), 7);
    }

    #[test]
    fn damaged_layouts_are_repaired() {
        let v = json!({
            "name": "  ",
            "tabs": [{ "tab": "Settings", "shown": false }, { "tab": "Settings" }, { "tab": "Nope" }],
            "home": [{ "kind": "charts", "shown": false }, { "kind": "charts" }, { "kind": "virus" }, 7],
        });
        let l = Layout::from_json(&v);
        assert_eq!(l.name, "DXMproject");
        assert_eq!(l.tabs.len(), Tab::ALL.len());
        assert_eq!(l.home.iter().filter(|h| h.block == Block::Charts).count(), 1);
        assert_eq!(l.home.len(), BUILT_IN.len());
        let mut ids: Vec<_> = l.home.iter().map(|h| h.id).collect();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), BUILT_IN.len());
    }

    #[test]
    fn shared_layouts_cannot_reach_this_pc() {
        let text = own().share();
        let got = Layout::from_shared(&text).unwrap();
        assert!(!got.home.iter().any(|h| matches!(h.block, Block::Picture { .. })));
        assert!(Layout::from_shared("{}").is_none());
        assert!(Layout::from_shared("not json").is_none());

        for bad in ["file:///c:/windows/system32/calc.exe", "javascript:alert(1)", r"\\evil\share", "roblox-player:1", "calc", "https://a b"] {
            assert_eq!(web_address(bad), None, "{bad}");
        }
        assert_eq!(web_address(" https://a.b/c ").as_deref(), Some("https://a.b/c"));
        assert_eq!(picture_uri(r"\\evil\share\a.png"), None);
        assert_eq!(picture_uri("http://a.b/c.png"), None);
        assert_eq!(picture_uri(r"D:\x\a.png").as_deref(), Some(r"file://D:\x\a.png"));
    }

    #[test]
    fn there_is_a_limit_to_blocks() {
        let mut l = Layout::default();
        while l.add(Block::Text(TextCard::default())).is_some() {}
        assert_eq!(l.home.len(), MAX_BLOCKS);
    }
}
