//! Ronin Bar's 100 wallpapers: a hand-picked list of safe-for-work favourites from Wallhaven
//! (anime, F1 and other sports, and a few of each of the other themes), every one checked to be a
//! different picture. The list is built into the app, so it never changes under you and never
//! repeats. All of them are downloaded in the background on the first start; nothing is
//! redistributed. Every URL and file is checked before it is used.
use serde::{Deserialize, Serialize};

/// One wallpaper per line: `collection<TAB>id<TAB>full image URL<TAB>preview URL<TAB>resolution`.
const LIST: &str = include_str!("wallpapers.txt");

/// How many wallpapers there are.
pub const COUNT: usize = 100;
/// Largest file accepted.
pub const MAX_BYTES: usize = 25 * 1024 * 1024;

/// One wallpaper as kept in the catalogue.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Wallpaper {
    pub id: String,
    pub collection: String,
    /// Full image, e.g. https://w.wallhaven.cc/full/x8/wallhaven-x8kq2e.jpg
    pub url: String,
    /// Small preview, e.g. https://th.wallhaven.cc/small/x8/x8kq2e.jpg
    pub thumb: String,
    /// Page on wallhaven.cc that credits the uploader.
    pub page: String,
    pub resolution: String,
}

impl Wallpaper {
    /// File name of the full image on disk.
    pub fn file_name(&self) -> String {
        let ext = if self.url.ends_with(".png") { "png" } else { "jpg" };
        format!("{}.{ext}", self.id)
    }
}

/// Every wallpaper, in the order listed (each line checked; a bad one is left out).
pub fn all() -> &'static [Wallpaper] {
    static ALL: std::sync::OnceLock<Vec<Wallpaper>> = std::sync::OnceLock::new();
    ALL.get_or_init(|| parse_list(LIST))
}

fn parse_list(text: &str) -> Vec<Wallpaper> {
    let mut out: Vec<Wallpaper> = Vec::new();
    for line in text.lines() {
        let f: Vec<&str> = line.split('\t').collect();
        let [collection, id, url, thumb, resolution] = f[..] else { continue };
        let ok = is_id(id) && !collection.is_empty() && collection.chars().all(|c| c.is_ascii_alphanumeric() || " &-".contains(c))
            && ok_url(url, "w.wallhaven.cc", id) && (url.ends_with(".jpg") || url.ends_with(".png"))
            && ok_url(thumb, "th.wallhaven.cc", id)
            && !out.iter().any(|w| w.id == id);
        if !ok { continue }
        out.push(Wallpaper {
            id: id.to_string(), collection: collection.to_string(), url: url.to_string(), thumb: thumb.to_string(),
            page: format!("https://wallhaven.cc/w/{id}"),
            resolution: resolution.chars().filter(|c| c.is_ascii_digit() || *c == 'x').take(12).collect(),
        });
    }
    out
}

/// True when `id` is one of the listed wallpapers.
pub fn is_listed(id: &str) -> bool { all().iter().any(|w| w.id == id) }

/// Wallhaven ids are short lowercase letters and digits.
pub fn is_id(s: &str) -> bool {
    (4..=12).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
}

fn ok_url(u: &str, host: &str, id: &str) -> bool {
    u.starts_with(&format!("https://{host}/")) && u.contains(id) && !u.contains("..")
        && u.bytes().all(|b| b.is_ascii_alphanumeric() || b"/:._-".contains(&b))
}

/// True only for a real JPEG or PNG within the size limit (checked by content, not by name).
pub fn is_image(bytes: &[u8]) -> bool {
    bytes.len() <= MAX_BYTES && (bytes.starts_with(&[0xFF, 0xD8, 0xFF]) || bytes.starts_with(b"\x89PNG\r\n\x1a\n"))
}

/// The catalogue dealt out like cards: one of each collection in turn (in the order they are
/// first listed), so one grid shows every theme mixed together.
pub fn interleave(list: Vec<Wallpaper>) -> Vec<Wallpaper> {
    let mut order: Vec<String> = all().iter().map(|w| w.collection.clone()).collect();
    for w in &list { order.push(w.collection.clone()); }
    let rank = |w: &Wallpaper| order.iter().position(|c| *c == w.collection).unwrap_or(usize::MAX);
    let mut seen: std::collections::HashMap<String, usize> = std::collections::HashMap::new();
    let mut keyed: Vec<(usize, usize, Wallpaper)> = list.into_iter().map(|w| {
        let n = seen.entry(w.collection.clone()).or_insert(0);
        *n += 1;
        (*n, rank(&w), w)
    }).collect();
    keyed.sort_by_key(|(n, r, _)| (*n, *r));
    keyed.into_iter().map(|(_, _, w)| w).collect()
}

/// The next wallpaper id after `current` (wrapping), or the first.
pub fn next_id<'a>(list: &'a [Wallpaper], current: &str, step: isize) -> Option<&'a str> {
    if list.is_empty() { return None }
    let n = list.len() as isize;
    let i = list.iter().position(|w| w.id == current).map(|i| i as isize).unwrap_or(-1);
    let j = if i < 0 { 0 } else { (i + step).rem_euclid(n) };
    Some(&list[j as usize].id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exactly_one_hundred_unique_wallpapers() {
        let lines = LIST.lines().filter(|l| !l.is_empty()).count();
        assert_eq!(lines, COUNT);
        assert_eq!(all().len(), COUNT, "every listed line must be valid");
        let mut ids: Vec<&str> = all().iter().map(|w| w.id.as_str()).collect();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), COUNT, "no wallpaper twice");
        let mut urls: Vec<&str> = all().iter().map(|w| w.url.as_str()).collect();
        urls.sort_unstable();
        urls.dedup();
        assert_eq!(urls.len(), COUNT);
        for w in all() {
            assert!(!["UFC", "MMA", "Boxing"].contains(&w.collection.as_str()));
            assert!(crate::art::original_theme(&w.id).is_none());
            assert!(w.url.starts_with("https://w.wallhaven.cc/full/") && w.thumb.starts_with("https://th.wallhaven.cc/small/"));
            assert!(is_listed(&w.id));
        }
        for c in ["Anime", "F1"] { assert!(all().iter().any(|w| w.collection == c), "{c}"); }
        assert!(!is_listed("nope00"));
    }

    #[test]
    fn bad_lines_are_skipped() {
        let good = "Anime\tx8kq2e\thttps://w.wallhaven.cc/full/x8/wallhaven-x8kq2e.jpg\thttps://th.wallhaven.cc/small/x8/x8kq2e.jpg\t3840x2160<b>";
        let text = [good, good,
            "Anime\tevil01\thttps://evil.example/full/wallhaven-evil01.jpg\thttps://th.wallhaven.cc/small/ev/evil01.jpg\t1x1",
            "Anime\tgif001\thttps://w.wallhaven.cc/full/gi/wallhaven-gif001.gif\thttps://th.wallhaven.cc/small/gi/gif001.jpg\t1x1",
            "Anime\t../../x\thttps://w.wallhaven.cc/full/../../x.jpg\thttps://th.wallhaven.cc/small/x.jpg\t1x1",
            "too\tfew", ""].join("\n");
        let w = parse_list(&text);
        assert_eq!(w.len(), 1);
        assert_eq!(w[0].file_name(), "x8kq2e.jpg");
        assert_eq!(w[0].resolution, "3840x2160");
        assert_eq!(w[0].page, "https://wallhaven.cc/w/x8kq2e");
    }

    #[test]
    fn images_checked_by_content() {
        assert!(is_image(&[0xFF, 0xD8, 0xFF, 0xE0, 0, 0]));
        assert!(is_image(b"\x89PNG\r\n\x1a\nrest"));
        assert!(!is_image(b"<html>not an image</html>"));
        assert!(!is_image(b"MZ\x90\x00"));
        assert!(!is_image(&vec![0xFF; MAX_BYTES + 1]));
    }

    #[test]
    fn ids_and_cycling() {
        assert!(is_id("x8kq2e"));
        for bad in ["", "abc", "X8KQ2E", "../x", "a b c d", "abcdefghijklm"] { assert!(!is_id(bad), "{bad}"); }
        let list = &all()[..2];
        let (a, b) = (list[0].id.as_str(), list[1].id.as_str());
        assert_eq!(next_id(list, a, 1), Some(b));
        assert_eq!(next_id(list, b, 1), Some(a));
        assert_eq!(next_id(list, a, -1), Some(b));
        assert_eq!(next_id(list, "none", 1), Some(a));
        assert_eq!(next_id(&[], "x", 1), None);
    }

    #[test]
    fn interleave_deals_one_of_each() {
        let w = |id: &str, col: &str| Wallpaper { id: id.into(), collection: col.into(), url: String::new(), thumb: String::new(), page: String::new(), resolution: String::new() };
        let list = vec![w("a1", "Samurai"), w("a2", "Samurai"), w("b1", "Anime"), w("c1", "Old"), w("b2", "Anime")];
        let ids: Vec<String> = interleave(list).into_iter().map(|w| w.id).collect();
        assert_eq!(ids, ["b1", "a1", "c1", "b2", "a2"]);
    }
}
