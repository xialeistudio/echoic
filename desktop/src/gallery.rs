//! Lessons offered by VOA and BBC Learning English, read from their podcast feeds.

use std::{fs, path::Path, thread, time::SystemTime};

use anyhow::{Result, bail};
use chrono::DateTime;
use serde::{Deserialize, Serialize};

use crate::{net, tr};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Source {
    Voa,
    Bbc,
}

impl Source {
    pub fn label(self) -> &'static str {
        match self {
            Source::Voa => "VOA",
            Source::Bbc => "BBC",
        }
    }
}

pub struct Program {
    pub name: &'static str,
    pub level: usize,
    pub source: Source,
    feed: &'static str,
}

const fn voa(name: &'static str, level: usize, feed: &'static str) -> Program {
    Program {
        name,
        level,
        source: Source::Voa,
        feed,
    }
}

const fn bbc(name: &'static str, level: usize, feed: &'static str) -> Program {
    Program {
        name,
        level,
        source: Source::Bbc,
        feed,
    }
}

/// How many levels of difficulty there are. Their names are the texts `level.0` and so on.
pub const LEVELS: usize = 4;

#[rustfmt::skip]
pub const PROGRAMS: [Program; 16] = [
    voa("How to Pronounce", 0, "https://learningenglish.voanews.com/podcast/video.aspx?zoneId=6042"),
    voa("English in a Minute", 0, "https://learningenglish.voanews.com/podcast/video.aspx?zoneId=3619"),
    voa("Everyday Grammar", 1, "https://learningenglish.voanews.com/podcast/?zoneId=4456"),
    voa("Words and Their Stories", 1, "https://learningenglish.voanews.com/podcast/?zoneId=987"),
    voa("Ask a Teacher", 1, "https://learningenglish.voanews.com/podcast/?zoneId=5535"),
    voa("News Words", 1, "https://learningenglish.voanews.com/podcast/video.aspx?zoneId=3620"),
    voa("As It Is", 2, "https://learningenglish.voanews.com/podcast/?zoneId=3521"),
    voa("Health & Lifestyle", 2, "https://learningenglish.voanews.com/podcast/?zoneId=955"),
    voa("American Stories", 2, "https://learningenglish.voanews.com/podcast/?zoneId=1581"),
    voa("Science & Technology", 3, "https://learningenglish.voanews.com/podcast/?zoneId=1579"),
    bbc("6 Minute English", 3, "https://podcasts.files.bbci.co.uk/p02pc9tn.rss"),
    bbc("Learning English Grammar", 2, "https://podcasts.files.bbci.co.uk/p02pc9wq.rss"),
    bbc("Learning English Vocabulary", 2, "https://podcasts.files.bbci.co.uk/p02pc9xz.rss"),
    bbc("Learning English Conversations", 2, "https://podcasts.files.bbci.co.uk/p02pc9zn.rss"),
    bbc("Learning English from the News", 3, "https://podcasts.files.bbci.co.uk/p05hw4bq.rss"),
    bbc("Learning English for Work", 2, "https://podcasts.files.bbci.co.uk/p0h6ffwg.rss"),
];

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Episode {
    pub title: String,
    pub description: String,
    pub url: String,
    /// Seconds since 1970; 0 when the feed does not say.
    pub published: i64,
    /// Seconds; 0 when the feed does not say.
    pub duration: u32,
    /// Bytes to download; 0 when the feed does not say.
    pub size: u64,
    pub program: String,
    pub source: Source,
}

impl Episode {
    pub fn level(&self) -> usize {
        PROGRAMS
            .iter()
            .find(|p| p.name == self.program)
            .map_or(LEVELS - 1, |p| p.level)
    }
}

const FRESH_SECONDS: u64 = 3600;

/// Every episode, newest first. Falls back to the last saved list when offline.
pub fn load(cache: &Path, refresh: bool) -> Result<Vec<Episode>> {
    let saved =
        || -> Option<Vec<Episode>> { serde_json::from_str(&fs::read_to_string(cache).ok()?).ok() };
    let fresh = fs::metadata(cache)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| SystemTime::now().duration_since(t).ok())
        .is_some_and(|age| age.as_secs() < FRESH_SECONDS);
    if fresh
        && !refresh
        && let Some(episodes) = saved()
    {
        return Ok(episodes);
    }

    let fetched: Vec<Result<Vec<Episode>>> = thread::scope(|scope| {
        let jobs: Vec<_> = PROGRAMS
            .iter()
            .map(|p| scope.spawn(move || parse(&net::text(p.feed)?, p)))
            .collect();
        jobs.into_iter()
            .map(|j| j.join().unwrap_or_else(|_| bail!("feed reader crashed")))
            .collect()
    });
    let mut episodes: Vec<Episode> = fetched.into_iter().flatten().flatten().collect();
    if episodes.is_empty() {
        return match saved() {
            Some(old) => Ok(old),
            None => bail!("{}", tr!("gallery.offline")),
        };
    }
    episodes.sort_by_key(|e| std::cmp::Reverse(e.published));
    // The same recording sometimes appears in two programmes.
    let mut seen = std::collections::HashSet::new();
    episodes.retain(|e| seen.insert(e.url.clone()));
    fs::write(cache, serde_json::to_string(&episodes)?)?;
    Ok(episodes)
}

fn parse(xml: &str, program: &Program) -> Result<Vec<Episode>> {
    let options = roxmltree::ParsingOptions {
        allow_dtd: true,
        ..Default::default()
    };
    let doc = roxmltree::Document::parse_with_options(xml.trim_start_matches('\u{feff}'), options)?;
    let episodes = doc
        .descendants()
        .filter(|n| n.has_tag_name("item"))
        .filter_map(|item| {
            let text = |name: &str| {
                item.children()
                    .find(|c| c.tag_name().name() == name)
                    .and_then(|c| c.text())
                    .map(plain)
            };
            let enclosure = item.children().find(|c| c.has_tag_name("enclosure"))?;
            // Plain http would be blocked or tampered with on many networks.
            let url = enclosure
                .attribute("url")?
                .replacen("http://", "https://", 1);
            let kind = enclosure.attribute("type").unwrap_or("");
            if !kind.starts_with("audio/") && !kind.starts_with("video/") {
                return None;
            }
            Some(Episode {
                title: text("title")?,
                description: text("description").unwrap_or_default(),
                url,
                published: text("pubDate")
                    .and_then(|d| DateTime::parse_from_rfc2822(&d).ok())
                    .map_or(0, |d| d.timestamp()),
                duration: text("duration").map_or(0, |d| seconds(&d)),
                size: enclosure
                    .attribute("length")
                    .and_then(|l| l.trim().parse().ok())
                    .unwrap_or(0),
                program: program.name.into(),
                source: program.source,
            })
        })
        .collect();
    Ok(episodes)
}

/// "75", "1:15" and "0:01:15" all mean 75 seconds.
fn seconds(text: &str) -> u32 {
    text.split(':')
        .try_fold(0u32, |total, part| {
            Some(total * 60 + part.trim().parse::<f32>().ok()? as u32)
        })
        .unwrap_or(0)
}

fn plain(html: &str) -> String {
    let mut out = String::new();
    let mut in_tag = false;
    for c in html.chars() {
        match c {
            '<' => in_tag = true,
            '>' if in_tag => in_tag = false,
            c if !in_tag => out.push(c),
            _ => {}
        }
    }
    let out = [
        ("&nbsp;", " "),
        ("&quot;", "\""),
        ("&#39;", "'"),
        ("&rsquo;", "’"),
        ("&amp;", "&"),
    ]
    .iter()
    .fold(out, |s, (from, to)| s.replace(from, to));
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_a_feed() {
        let xml = r#"<?xml version="1.0"?><rss xmlns:itunes="http://www.itunes.com/dtds/podcast-1.0.dtd">
            <channel><title>Show</title>
            <item><title>Dish It Out &amp; Take It</title><description><![CDATA[<p>About&nbsp;<b>idioms</b></p>]]></description>
            <enclosure url="http://example.com/a.mp3" type="audio/mpeg" length="5082112"/>
            <pubDate>Sat, 05 Dec 2026 10:00:00 GMT</pubDate><itunes:duration>0:05:30</itunes:duration></item>
            <item><title>No sound</title></item></channel></rss>"#;
        let episodes = parse(xml, &PROGRAMS[3]).unwrap();
        assert_eq!(episodes.len(), 1);
        let e = &episodes[0];
        assert_eq!(e.title, "Dish It Out & Take It");
        assert_eq!(e.description, "About idioms");
        assert_eq!(e.url, "https://example.com/a.mp3");
        assert_eq!((e.duration, e.level()), (330, 1));
        assert_eq!(e.size, 5_082_112);
        assert_eq!(e.published, 1_796_464_800);
    }

    #[test]
    fn durations_in_every_shape() {
        assert_eq!([seconds("75"), seconds("1:15"), seconds("x")], [75, 75, 0]);
    }
}
