//! Which addresses are a video, and how they're written without the rest.

/// Films that are locked: nothing can be grabbed there, so the monster stays away.
const LOCKED: [&str; 14] = ["netflix.com", "disneyplus.com", "primevideo.com", "hulu.com", "max.com", "hbomax.com", "hotstar.com", "jiohotstar.com", "tv.apple.com", "paramountplus.com", "peacocktv.com", "crunchyroll.com", "spotify.com", "sonyliv.com"];
/// Feeds where only the address of the video itself is any use, and not the one of the whole page.
const FEEDS: [&str; 16] = ["youtube.com", "facebook.com", "instagram.com", "tiktok.com", "x.com", "twitter.com", "reddit.com", "linkedin.com", "threads.net", "threads.com", "twitch.tv", "snapchat.com", "vimeo.com", "dailymotion.com", "9gag.com", "bilibili.com"];

/// "https://www.a.com/b/c?d=e#f" as "a.com", ["b", "c"] and "d=e".
fn parts(u: &str) -> Option<(String, Vec<&str>, &str)> {
    let r = u.strip_prefix("https://").or_else(|| u.strip_prefix("http://"))?;
    let r = r.split('#').next()?;
    let (r, q) = r.split_once('?').unwrap_or((r, ""));
    let (h, p) = r.split_once('/').unwrap_or((r, ""));
    let h = h.rsplit('@').next()?.split(':').next()?.to_lowercase();
    let h = ["www.", "m.", "mobile.", "web."].iter().find_map(|w| h.strip_prefix(w).map(str::to_string)).unwrap_or(h);
    (!h.is_empty()).then(|| (h, p.split('/').filter(|s| !s.is_empty()).collect(), q))
}
fn under(h: &str, site: &str) -> bool { h == site || h.strip_suffix(site).is_some_and(|r| r.ends_with('.')) }
fn pinterest(h: &str) -> bool { h.split('.').any(|p| p == "pinterest") }
fn digits(s: &str) -> bool { s.len() > 4 && s.bytes().all(|b| b.is_ascii_digit()) }
fn value<'a>(q: &'a str, k: &str) -> Option<&'a str> { q.split('&').find_map(|p| p.split_once('=').filter(|v| v.0 == k && !v.1.is_empty()).map(|v| v.1)) }

/// The site, for people and for "not on this site".
pub fn site(u: &str) -> Option<String> { parts(u).map(|p| p.0) }
pub fn locked(u: &str) -> bool { parts(u).is_none_or(|(h, ..)| LOCKED.iter().any(|l| under(&h, l))) }
pub fn feed(u: &str) -> bool { parts(u).is_some_and(|(h, ..)| pinterest(&h) || FEEDS.iter().any(|f| under(&h, f))) }
/// A page with a list of videos, on a site where you open the one you want to watch.
pub fn lists(u: &str) -> bool { parts(u).is_some_and(|(h, ..)| ["youtube.com", "vimeo.com", "dailymotion.com", "twitch.tv", "bilibili.com"].iter().any(|s| under(&h, s))) && video(u).is_none() }

/// The address of one video, tidied up, if this is one on a site we know.
pub fn video(u: &str) -> Option<String> {
    let (h, p, q) = parts(u)?;
    let on = |s: &str| under(&h, s);
    // The word before it, and what comes after that.
    let after = |w: &str| p.iter().position(|s| *s == w).and_then(|i| p.get(i + 1)).copied();
    if on("youtube.com") {
        let id = if p.first() == Some(&"watch") { value(q, "v") } else { ["shorts", "live", "embed"].iter().find(|w| p.first() == Some(w)).and_then(|w| after(w)) }?;
        return Some(format!("https://www.youtube.com/watch?v={id}"));
    }
    if on("youtu.be") { return p.first().map(|id| format!("https://www.youtube.com/watch?v={id}")) }
    // "/pin/123456/", or with its title in front: "/pin/a-paper-bird--123456/".
    if pinterest(&h) { return after("pin").map(|n| n.rsplit("--").next().unwrap_or(n)).filter(|n| digits(n)).map(|n| format!("https://www.pinterest.com/pin/{n}/")) }
    if on("facebook.com") {
        if p.first() == Some(&"watch") { if let Some(v) = value(q, "v") { return Some(format!("https://www.facebook.com/watch/?v={v}")) } }
        if let Some(n) = after("reel").filter(|n| digits(n)) { return Some(format!("https://www.facebook.com/reel/{n}")) }
        if let Some(n) = p.iter().position(|s| *s == "videos").and_then(|i| p[i..].iter().rev().find(|n| digits(n))) { return Some(format!("https://www.facebook.com/watch/?v={n}")) }
        return (p.first() == Some(&"share") && p.len() > 2).then(|| format!("https://www.facebook.com/share/{}/{}/", p[1], p[2]));
    }
    if on("fb.watch") { return p.first().map(|id| format!("https://fb.watch/{id}/")) }
    if on("instagram.com") { return ["reel", "reels", "p", "tv"].iter().find_map(|w| after(w).filter(|id| id.len() > 6 && *id != "audio").map(|id| format!("https://www.instagram.com/{}/{id}/", if *w == "reels" { "reel" } else { w }))) }
    if on("tiktok.com") { return after("video").filter(|n| digits(n)).map(|n| format!("https://www.tiktok.com/{}/video/{n}", p[0])) }
    if on("x.com") || on("twitter.com") { return after("status").filter(|n| digits(n)).map(|n| format!("https://x.com/{}/status/{n}", p[0])) }
    if on("reddit.com") { return after("comments").map(|id| format!("https://www.reddit.com/comments/{id}/")) }
    if on("vimeo.com") { return p.iter().rev().find(|n| digits(n)).map(|_| format!("https://{h}/{}", p.join("/"))) }
    if on("dailymotion.com") { return after("video").map(|id| format!("https://www.dailymotion.com/video/{id}")) }
    if on("twitch.tv") { return if h == "clips.twitch.tv" { p.first().map(|c| format!("https://clips.twitch.tv/{c}")) } else { after("videos").map(|n| format!("https://www.twitch.tv/videos/{n}")).or_else(|| after("clip").map(|c| format!("https://clips.twitch.tv/{c}"))) } }
    if on("threads.net") || on("threads.com") { return after("post").map(|id| format!("https://www.threads.com/{}/post/{id}", p[0])) }
    if on("linkedin.com") { return (p.first() == Some(&"posts") && p.len() > 1 || p.starts_with(&["feed", "update"]) && p.len() > 2).then(|| format!("https://www.linkedin.com/{}/", p.join("/"))) }
    if on("snapchat.com") { return after("spotlight").map(|id| format!("https://www.snapchat.com/spotlight/{id}")) }
    if on("9gag.com") { return after("gag").map(|id| format!("https://9gag.com/gag/{id}")) }
    if on("bilibili.com") { return after("video").map(|id| format!("https://www.bilibili.com/video/{id}")) }
    if on("streamable.com") { return (p.len() == 1).then(|| format!("https://streamable.com/{}", p[0])) }
    None
}

/// The same, if a page with this address is a video for sure, and can't be a picture or only words.
pub fn sure(u: &str) -> Option<String> {
    let v = video(u)?;
    let (h, p, _) = parts(&v)?;
    let whole = ["youtube.com", "tiktok.com", "vimeo.com", "dailymotion.com", "twitch.tv", "clips.twitch.tv", "fb.watch", "streamable.com", "bilibili.com"].contains(&h.as_str());
    (whole || h == "facebook.com" && (p[0] == "watch" || p[0] == "reel") || h == "instagram.com" && p[0] == "reel" || h == "snapchat.com").then_some(v)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn videos_are_found_and_tidied() {
        for (a, b) in [
            ("https://www.youtube.com/watch?app=desktop&v=aqz-KE-bpKQ&list=PL1&t=9s", "https://www.youtube.com/watch?v=aqz-KE-bpKQ"), ("https://m.youtube.com/shorts/abc_def-123?feature=share", "https://www.youtube.com/watch?v=abc_def-123"), ("https://youtu.be/aqz-KE-bpKQ?si=x", "https://www.youtube.com/watch?v=aqz-KE-bpKQ"),
            ("https://in.pinterest.com/pin/664281013778109217/?lp=1", "https://www.pinterest.com/pin/664281013778109217/"), ("https://www.pinterest.com/pin/easy-origami-bird--664281013778109217/?x=1", "https://www.pinterest.com/pin/664281013778109217/"), ("https://www.pinterest.co.uk/pin/664281013778109217", "https://www.pinterest.com/pin/664281013778109217/"),
            ("https://www.facebook.com/watch/?v=647537299265662&x=1", "https://www.facebook.com/watch/?v=647537299265662"), ("https://www.facebook.com/infopico/videos/647537299265662/", "https://www.facebook.com/watch/?v=647537299265662"), ("https://www.facebook.com/a/videos/a-title/647537299265662/?a#b", "https://www.facebook.com/watch/?v=647537299265662"), ("https://www.facebook.com/reel/1234567890?s=x", "https://www.facebook.com/reel/1234567890"),
            ("https://www.instagram.com/someone/reel/DAbCdEfGh/", "https://www.instagram.com/reel/DAbCdEfGh/"), ("https://www.instagram.com/reels/DAbCdEfGh/", "https://www.instagram.com/reel/DAbCdEfGh/"), ("https://www.instagram.com/p/DAbCdEfGh/?img=1", "https://www.instagram.com/p/DAbCdEfGh/"),
            ("https://x.com/a/status/1234567890/video/1", "https://x.com/a/status/1234567890"), ("https://twitter.com/a/status/1234567890/analytics", "https://x.com/a/status/1234567890"), ("https://www.tiktok.com/@a.b/video/7106594312292453675?x=1", "https://www.tiktok.com/@a.b/video/7106594312292453675"),
            ("https://old.reddit.com/r/videos/comments/1abcde/a_title/", "https://www.reddit.com/comments/1abcde/"), ("https://vimeo.com/76979871#t=1", "https://vimeo.com/76979871"), ("https://www.twitch.tv/someone/clip/Funny-abc", "https://clips.twitch.tv/Funny-abc"),
        ] { assert_eq!(video(a).as_deref(), Some(b), "{a}"); }
    }
    #[test]
    fn only_some_pages_are_a_video_for_sure() {
        for a in ["https://www.youtube.com/watch?v=aqz-KE-bpKQ", "https://www.youtube.com/shorts/abc_def-123", "https://www.facebook.com/reel/1234567890", "https://www.instagram.com/reels/DAbCdEfGh/", "https://vimeo.com/76979871"] { assert_eq!(sure(a), video(a), "{a}"); assert!(sure(a).is_some(), "{a}"); }
        for a in ["https://www.youtube.com/", "https://www.pinterest.com/pin/664281013778109217/", "https://www.instagram.com/p/DAbCdEfGh/", "https://x.com/a/status/1234567890", "https://a.com/"] { assert_eq!(sure(a), None, "{a}"); }
    }
    #[test]
    fn lists_are_left_alone() {
        for a in ["https://www.youtube.com/", "https://m.youtube.com/results?search_query=a", "https://www.youtube.com/@someone/videos", "https://vimeo.com/watch", "https://www.twitch.tv/directory"] { assert!(lists(a), "{a}"); }
        for a in ["https://www.youtube.com/watch?v=aqz-KE-bpKQ", "https://www.youtube.com/shorts/abc_def-123", "https://in.pinterest.com/", "https://www.facebook.com/", "https://a.com/"] { assert!(!lists(a), "{a}"); }
    }
    #[test]
    fn other_pages_are_not_videos() {
        for a in ["https://www.youtube.com/", "https://www.youtube.com/@someone/videos", "https://www.youtube.com/watch", "https://www.pinterest.com/ideas/", "https://www.pinterest.com/pin/create/", "https://www.facebook.com/", "https://www.facebook.com/watch/", "https://www.facebook.com/a/videos/", "https://www.instagram.com/reels/", "https://www.instagram.com/reels/audio/123456789/", "https://x.com/home", "https://notyoutube.com/watch?v=abc", "https://youtube.com.evil.com/watch?v=abc", "javascript:alert(1)", "file:///C:/pin/9000/", "", "https://"] { assert_eq!(video(a), None, "{a}"); }
        assert!(locked("https://www.netflix.com/watch/1") && locked("chrome://settings") && !locked("https://a.com") && !locked("https://climax.com/x"));
        assert!(feed("https://in.pinterest.com/") && feed("https://www.facebook.com/") && !feed("https://www.w3schools.com/html"));
        assert_eq!(site("https://www.pinterest.com/pin/1").as_deref(), Some("pinterest.com"));
    }
}
