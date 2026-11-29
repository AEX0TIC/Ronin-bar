//! The notification centre's rules: what a notification holds, how they are grouped by app,
//! how old each one reads ("5 min"), and how many are new since the centre was last opened.

/// One notification, as Windows keeps it in the Action Center.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Note {
    /// Windows' id for it (used to dismiss it).
    pub id: u32,
    /// A readable app name ("Discord"), and the app's id for opening it (may be empty).
    pub app: String,
    pub app_id: String,
    pub title: String,
    pub body: String,
    /// When it arrived, in seconds since 1970 (UTC).
    pub at: u64,
}

/// Longest title and body kept (a chat app can send a whole message).
pub const TITLE_MAX: usize = 120;
pub const BODY_MAX: usize = 400;

/// Windows' times count 100 ns steps since 1601; this turns one into seconds since 1970.
pub fn unix_from_ticks(ticks: i64) -> u64 {
    const EPOCH_DIFF: i64 = 116_444_736_000_000_000;
    (ticks.saturating_sub(EPOCH_DIFF).max(0) / 10_000_000) as u64
}

/// Text from an app, made safe to show: one line of single spaces, no control characters,
/// and cut (with "…") at `max` characters.
pub fn tidy(text: &str, max: usize) -> String {
    let clean: String = text.chars().map(|c| if c.is_control() { ' ' } else { c }).collect();
    let words: Vec<&str> = clean.split_whitespace().collect();
    let one = words.join(" ");
    if one.chars().count() <= max { return one }
    let mut cut: String = one.chars().take(max.saturating_sub(1)).collect();
    cut = cut.trim_end().to_string();
    cut.push('…');
    cut
}

/// How long ago, said briefly: "now", "4 min", "2 h", "yesterday", "3 days".
pub fn ago(now: u64, at: u64) -> String {
    let s = now.saturating_sub(at);
    match s {
        0..=59 => "now".into(),
        60..=3599 => format!("{} min", s / 60),
        3600..=86_399 => format!("{} h", s / 3600),
        86_400..=172_799 => "yesterday".into(),
        _ => format!("{} days", s / 86_400),
    }
}

/// Notifications by app: the app with the newest one first, and within each app newest first.
pub fn by_app(notes: &[Note]) -> Vec<(String, Vec<Note>)> {
    let mut sorted = notes.to_vec();
    sorted.sort_by(|a, b| b.at.cmp(&a.at).then(b.id.cmp(&a.id)));
    let mut groups: Vec<(String, Vec<Note>)> = Vec::new();
    for n in sorted {
        let key = if n.app_id.is_empty() { n.app.clone() } else { n.app_id.clone() };
        match groups.iter_mut().find(|(k, _)| *k == key) {
            Some((_, list)) => list.push(n),
            None => groups.push((key, vec![n])),
        }
    }
    groups
}

/// How many of `notes` arrived since the centre was last opened (their ids are not in `seen`).
pub fn unseen(notes: &[Note], seen: &std::collections::HashSet<u32>) -> usize {
    notes.iter().filter(|n| !seen.contains(&n.id)).count()
}

/// The count shown on the bell: up to 9, then "9+".
pub fn badge(n: usize) -> Option<String> {
    match n { 0 => None, 1..=9 => Some(n.to_string()), _ => Some("9+".into()) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    fn note(id: u32, app: &str, at: u64) -> Note {
        Note { id, app: app.into(), app_id: format!("{app}.id"), title: format!("t{id}"), body: String::new(), at }
    }

    #[test]
    fn ticks_become_unix_seconds() {
        assert_eq!(unix_from_ticks(116_444_736_000_000_000), 0);
        assert_eq!(unix_from_ticks(116_444_736_000_000_000 + 10_000_000 * 90), 90);
        assert_eq!(unix_from_ticks(0), 0);
        assert_eq!(unix_from_ticks(i64::MIN), 0);
    }

    #[test]
    fn tidy_makes_one_short_line() {
        assert_eq!(tidy("  Hello\n\tworld  \u{7}!", 100), "Hello world !");
        assert_eq!(tidy("abcdefghij", 10), "abcdefghij");
        assert_eq!(tidy("abcdefghijk", 10), "abcdefghi…");
        assert_eq!(tidy("ab  cd ef", 4), "ab…");
        assert_eq!(tidy("", 5), "");
        assert_eq!(tidy("ééééé", 3), "éé…");
    }

    #[test]
    fn ages_read_naturally() {
        assert_eq!(ago(1000, 1000), "now");
        assert_eq!(ago(1000, 2000), "now");   // a clock that jumped back
        assert_eq!(ago(1000 + 59, 1000), "now");
        assert_eq!(ago(1000 + 60 * 4, 1000), "4 min");
        assert_eq!(ago(1000 + 3600 * 2 + 5, 1000), "2 h");
        assert_eq!(ago(1000 + 86_400 + 1, 1000), "yesterday");
        assert_eq!(ago(1000 + 86_400 * 3, 1000), "3 days");
    }

    #[test]
    fn grouped_by_app_newest_first() {
        let notes = vec![note(1, "Mail", 10), note(2, "Chat", 30), note(3, "Mail", 40), note(4, "Chat", 20)];
        let g = by_app(&notes);
        assert_eq!(g.len(), 2);
        assert_eq!(g[0].0, "Mail.id");
        assert_eq!(g[0].1.iter().map(|n| n.id).collect::<Vec<_>>(), vec![3, 1]);
        assert_eq!(g[1].1.iter().map(|n| n.id).collect::<Vec<_>>(), vec![2, 4]);
        assert!(by_app(&[]).is_empty());
    }

    #[test]
    fn apps_without_an_id_group_by_name() {
        let mut a = note(1, "Old app", 5);
        a.app_id.clear();
        let mut b = note(2, "Old app", 6);
        b.app_id.clear();
        let g = by_app(&[a, b]);
        assert_eq!(g.len(), 1);
        assert_eq!(g[0].1.len(), 2);
    }

    #[test]
    fn unseen_and_badge() {
        let notes = vec![note(1, "A", 1), note(2, "A", 2), note(3, "B", 3)];
        let seen: HashSet<u32> = [1, 3].into_iter().collect();
        assert_eq!(unseen(&notes, &seen), 1);
        assert_eq!(unseen(&notes, &HashSet::new()), 3);
        assert_eq!(badge(0), None);
        assert_eq!(badge(4).as_deref(), Some("4"));
        assert_eq!(badge(12).as_deref(), Some("9+"));
    }
}
