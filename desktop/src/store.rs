//! Lessons, attempts and settings, kept in one folder on this computer.

use std::{
    collections::HashMap,
    fs,
    path::{Path, PathBuf},
};

use anyhow::{Context, Result};
use chrono::{Days, Local, NaiveDate};
use rusqlite::{Connection, OptionalExtension, Row, params};

use crate::{
    asr::Sentence,
    score::{Report, SCORER_VERSION},
    tr,
};

#[derive(Debug, Clone, PartialEq)]
pub struct Lesson {
    pub id: i64,
    pub title: String,
    /// Where it came from, e.g. "VOA Everyday Grammar", or `LOCAL`.
    pub origin: String,
    /// Relative to the data folder.
    pub audio: String,
    pub duration: f64,
    /// Bytes on disk.
    pub size: u64,
    /// `None` until the lesson has been cut into sentences.
    pub sentences: Option<Vec<Sentence>>,
    /// Sentence to continue with.
    pub position: usize,
    /// How many sentences have been read at least once.
    pub practised: usize,
    /// Average of the best score of every practised sentence.
    pub score: Option<f64>,
    pub url: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Attempt {
    pub id: i64,
    pub audio: String,
    pub report: Report,
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Period {
    pub count: usize,
    pub score: Option<f64>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct WeakSound {
    pub sound: String,
    /// Average over every time it was said, right or wrong.
    pub score: f64,
    pub count: usize,
    /// Words it went wrong in, most recent first.
    pub words: Vec<String>,
    /// When to practise it again, once it has been practised by itself.
    pub due: Option<NaiveDate>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Stats {
    pub today: Period,
    pub week: Period,
    pub total: Period,
    pub streak: usize,
    /// Attempts per day, for the last year.
    pub days: HashMap<NaiveDate, Period>,
    pub weak: Vec<WeakSound>,
}

pub struct Store {
    db: Connection,
    pub dir: PathBuf,
}

const OVERALL: &str = "0.5*accuracy + 0.3*fluency + 0.2*completeness";

/// The origin of lessons made from the user's own files.
pub const LOCAL: &str = "local";
/// What the first version wrote instead.
const OLD_LOCAL: &str = "本地文件";

impl Lesson {
    pub fn origin(&self) -> &str {
        match self.origin.as_str() {
            LOCAL | OLD_LOCAL => tr!("lesson.local"),
            other => other,
        }
    }
}

/// Recordings kept for every sentence besides the best one.
const KEEP: usize = 3;
/// The place of attempts at a sentence that has been changed since. They only count for statistics.
const GONE: i64 = -1;

impl Store {
    pub fn default_dir() -> Result<PathBuf> {
        if let Some(dir) = std::env::var_os("ECHOIC_DATA") {
            return Ok(dir.into());
        }
        let home = std::env::var_os("HOME")
            .or_else(|| std::env::var_os("USERPROFILE"))
            .map(PathBuf::from)
            .context(tr!("error.no_home"))?;
        Ok(if cfg!(target_os = "macos") {
            home.join("Library/Application Support/Echoic")
        } else if cfg!(windows) {
            std::env::var_os("LOCALAPPDATA")
                .map_or(home.join("AppData/Local"), PathBuf::from)
                .join("Echoic")
        } else {
            home.join(".local/share/echoic")
        })
    }

    pub fn open(dir: &Path) -> Result<Self> {
        for sub in ["lessons", "attempts", "models"] {
            fs::create_dir_all(dir.join(sub))?;
        }
        let db = Connection::open(dir.join("echoic.db"))?;
        db.execute_batch(
            "PRAGMA journal_mode = WAL;
             PRAGMA foreign_keys = ON;
             CREATE TABLE IF NOT EXISTS lessons (
                 id INTEGER PRIMARY KEY,
                 title TEXT NOT NULL,
                 origin TEXT NOT NULL,
                 url TEXT UNIQUE,
                 audio TEXT NOT NULL,
                 duration REAL NOT NULL,
                 sentences TEXT,
                 position INTEGER NOT NULL DEFAULT 0,
                 opened_at INTEGER NOT NULL
             );
             CREATE TABLE IF NOT EXISTS attempts (
                 id INTEGER PRIMARY KEY,
                 lesson_id INTEGER REFERENCES lessons(id) ON DELETE SET NULL,
                 sentence INTEGER NOT NULL,
                 text TEXT NOT NULL,
                 audio TEXT NOT NULL,
                 accuracy REAL NOT NULL,
                 fluency REAL NOT NULL,
                 completeness REAL NOT NULL,
                 report TEXT NOT NULL,
                 scorer INTEGER NOT NULL,
                 day TEXT NOT NULL,
                 created_at INTEGER NOT NULL
             );
             CREATE INDEX IF NOT EXISTS attempts_by_sentence ON attempts(lesson_id, sentence);
             CREATE INDEX IF NOT EXISTS attempts_by_day ON attempts(day);
             CREATE TABLE IF NOT EXISTS reviews (
                 sound TEXT PRIMARY KEY,
                 stage INTEGER NOT NULL,
                 due TEXT NOT NULL
             );
             CREATE TABLE IF NOT EXISTS settings (key TEXT PRIMARY KEY, value TEXT NOT NULL);
             PRAGMA user_version = 1;",
        )?;
        Ok(Self {
            db,
            dir: dir.to_owned(),
        })
    }

    pub fn path(&self, relative: &str) -> PathBuf {
        self.dir.join(relative)
    }

    pub fn add_lesson(
        &self,
        title: &str,
        origin: &str,
        url: Option<&str>,
        audio: &str,
        duration: f64,
    ) -> Result<i64> {
        self.db.execute(
            "INSERT INTO lessons (title, origin, url, audio, duration, opened_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![title, origin, url, audio, duration, now()],
        )?;
        Ok(self.db.last_insert_rowid())
    }

    pub fn set_sentences(&self, lesson: i64, sentences: &[Sentence]) -> Result<()> {
        self.db.execute(
            "UPDATE lessons SET sentences = ?2 WHERE id = ?1",
            params![lesson, serde_json::to_string(sentences)?],
        )?;
        Ok(())
    }

    /// Store changed sentences. Those at `changed` in the old list are no longer the same, and the
    /// ones after them have moved by `shift`.
    pub fn edit_sentences(
        &self,
        lesson: i64,
        sentences: &[Sentence],
        changed: std::ops::Range<usize>,
        shift: i64,
    ) -> Result<()> {
        let tx = self.db.unchecked_transaction()?;
        tx.execute(
            "UPDATE attempts SET sentence = ?4
             WHERE lesson_id = ?1 AND sentence >= ?2 AND sentence < ?3",
            params![lesson, changed.start as i64, changed.end as i64, GONE],
        )?;
        tx.execute(
            "UPDATE attempts SET sentence = sentence + ?3 WHERE lesson_id = ?1 AND sentence >= ?2",
            params![lesson, changed.end as i64, shift],
        )?;
        tx.execute(
            "UPDATE lessons SET sentences = ?2 WHERE id = ?1",
            params![lesson, serde_json::to_string(sentences)?],
        )?;
        Ok(tx.commit()?)
    }

    /// The lesson that was made from `url`.
    pub fn lesson_from(&self, url: &str) -> Result<Option<i64>> {
        Ok(self
            .db
            .query_row("SELECT id FROM lessons WHERE url = ?1", [url], |r| r.get(0))
            .optional()?)
    }

    /// Delete recordings nobody will listen to again: all but the last few and the best one of
    /// every sentence, and those of deleted lessons and changed sentences. Scores stay.
    pub fn tidy(&self) -> Result<usize> {
        self.tidy_where(&format!(
            "lesson_id IS NULL OR sentence < 0 OR (age > {KEEP} AND place > 1)"
        ))
    }

    fn tidy_where(&self, which: &str) -> Result<usize> {
        let mut query = self.db.prepare(&format!(
            "SELECT id, audio FROM (
                 SELECT id, audio, lesson_id, sentence,
                     ROW_NUMBER() OVER (PARTITION BY lesson_id, sentence ORDER BY id DESC) AS age,
                     ROW_NUMBER() OVER (PARTITION BY lesson_id, sentence
                                        ORDER BY {OVERALL} DESC, id DESC) AS place
                 FROM attempts WHERE audio <> '')
             WHERE {which}"
        ))?;
        let old: Vec<(i64, String)> = query
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect::<Result<_, _>>()?;
        let tx = self.db.unchecked_transaction()?;
        for (id, audio) in &old {
            // Only ever touch the app's own recordings.
            let own = audio
                .strip_prefix("attempts/")
                .is_some_and(|name| !name.contains(['/', '\\']));
            if own {
                let _ = fs::remove_file(self.path(audio));
            }
            tx.execute("UPDATE attempts SET audio = '' WHERE id = ?1", [id])?;
        }
        tx.commit()?;
        Ok(old.len())
    }

    /// Delete only the recordings of deleted lessons.
    pub fn tidy_deleted(&self) -> Result<usize> {
        self.tidy_where("lesson_id IS NULL")
    }

    /// Remember when a sound is to be practised again.
    pub fn set_review(&self, sound: &str, stage: usize, due: NaiveDate) -> Result<()> {
        self.db.execute(
            "INSERT INTO reviews (sound, stage, due) VALUES (?1, ?2, ?3)
             ON CONFLICT(sound) DO UPDATE SET stage = excluded.stage, due = excluded.due",
            params![sound, stage as i64, due.to_string()],
        )?;
        Ok(())
    }

    pub fn review_stage(&self, sound: &str) -> usize {
        self.db
            .query_row("SELECT stage FROM reviews WHERE sound = ?1", [sound], |r| {
                r.get::<_, i64>(0)
            })
            .map_or(0, |stage| stage.max(0) as usize)
    }

    /// Sentences where `sound` went wrong lately, as lesson and place.
    pub fn missed(&self, sound: &str) -> Result<Vec<(i64, usize)>> {
        let mut query = self.db.prepare(
            "SELECT lesson_id, sentence, report FROM attempts
             WHERE scorer = ?1 AND lesson_id IS NOT NULL AND sentence >= 0
             ORDER BY id DESC LIMIT 200",
        )?;
        let rows = query.query_map([SCORER_VERSION], |r| {
            Ok(((r.get(0)?, r.get::<_, i64>(1)? as usize), r.get(2)?))
        })?;
        // The newest attempt at a sentence decides.
        let mut seen = std::collections::HashSet::new();
        let mut missed = Vec::new();
        for row in rows {
            let (place, report): ((i64, usize), String) = row?;
            if !seen.insert(place) {
                continue;
            }
            let (right, total) = crate::drill::tally(&serde_json::from_str(&report)?, sound);
            if right < total {
                missed.push(place);
            }
        }
        Ok(missed)
    }

    /// Remember where the learner is. Also moves the lesson to the front of the list.
    pub fn set_position(&self, lesson: i64, sentence: usize) -> Result<()> {
        self.db.execute(
            "UPDATE lessons SET position = ?2, opened_at = ?3 WHERE id = ?1",
            params![lesson, sentence as i64, now()],
        )?;
        Ok(())
    }

    pub fn rename_lesson(&self, lesson: i64, title: &str) -> Result<()> {
        self.db.execute(
            "UPDATE lessons SET title = ?2 WHERE id = ?1",
            params![lesson, title],
        )?;
        Ok(())
    }

    /// Remove a lesson and its audio. Attempts stay, so the statistics do not change.
    pub fn delete_lesson(&self, lesson: i64) -> Result<()> {
        let audio: Option<String> = self
            .db
            .query_row("SELECT audio FROM lessons WHERE id = ?1", [lesson], |r| {
                r.get(0)
            })
            .optional()?;
        self.db
            .execute("DELETE FROM lessons WHERE id = ?1", [lesson])?;
        if let Some(audio) = audio {
            let _ = fs::remove_file(self.path(&audio));
        }
        Ok(())
    }

    /// Most recently used first.
    pub fn lessons(&self) -> Result<Vec<Lesson>> {
        let mut query = self.db.prepare(&format!(
            "SELECT l.id, l.title, l.origin, l.audio, l.duration, l.sentences, l.position, l.url,
                    COUNT(a.sentence), AVG(a.best)
             FROM lessons l
             LEFT JOIN (SELECT lesson_id, sentence, MAX({OVERALL}) AS best
                        FROM attempts WHERE sentence >= 0
                        GROUP BY lesson_id, sentence) a ON a.lesson_id = l.id
             GROUP BY l.id ORDER BY l.opened_at DESC, l.id DESC"
        ))?;
        let rows = query.query_map([], |r| {
            let sentences: Option<String> = r.get(5)?;
            let audio: String = r.get(3)?;
            Ok(Lesson {
                size: fs::metadata(self.path(&audio)).map_or(0, |m| m.len()),
                id: r.get(0)?,
                title: r.get(1)?,
                origin: r.get(2)?,
                audio,
                duration: r.get(4)?,
                sentences: sentences.and_then(|s| serde_json::from_str(&s).ok()),
                position: r.get::<_, i64>(6)? as usize,
                url: r.get(7)?,
                practised: r.get::<_, i64>(8)? as usize,
                score: r.get(9)?,
            })
        })?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    pub fn add_attempt(
        &self,
        lesson: i64,
        sentence: usize,
        text: &str,
        audio: &str,
        report: &Report,
    ) -> Result<i64> {
        self.add_attempt_on(
            Local::now().date_naive(),
            lesson,
            sentence,
            text,
            audio,
            report,
        )
    }

    pub fn add_attempt_on(
        &self,
        day: NaiveDate,
        lesson: i64,
        sentence: usize,
        text: &str,
        audio: &str,
        report: &Report,
    ) -> Result<i64> {
        self.db.execute(
            "INSERT INTO attempts (lesson_id, sentence, text, audio, accuracy, fluency,
                 completeness, report, scorer, day, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
            params![
                lesson,
                sentence as i64,
                text,
                audio,
                report.accuracy,
                report.fluency,
                report.completeness,
                serde_json::to_string(report)?,
                SCORER_VERSION,
                day.to_string(),
                now()
            ],
        )?;
        Ok(self.db.last_insert_rowid())
    }

    /// The last two attempts at a sentence, newest first.
    pub fn last_attempts(&self, lesson: i64, sentence: usize) -> Result<Vec<Attempt>> {
        let mut query = self.db.prepare(
            "SELECT id, audio, report FROM attempts
             WHERE lesson_id = ?1 AND sentence = ?2 AND scorer = ?3 ORDER BY id DESC LIMIT 2",
        )?;
        let rows = query.query_map(params![lesson, sentence as i64, SCORER_VERSION], |r| {
            Ok((r.get(0)?, r.get(1)?, r.get::<_, String>(2)?))
        })?;
        rows.map(|row| {
            let (id, audio, report) = row?;
            Ok(Attempt {
                id,
                audio,
                report: serde_json::from_str(&report)?,
            })
        })
        .collect()
    }

    pub fn stats(&self, today: NaiveDate) -> Result<Stats> {
        let period = |r: &Row| -> rusqlite::Result<Period> {
            Ok(Period {
                count: r.get::<_, i64>(0)? as usize,
                score: r.get(1)?,
            })
        };
        let since = |day: NaiveDate| -> Result<Period> {
            Ok(self.db.query_row(
                &format!("SELECT COUNT(*), AVG({OVERALL}) FROM attempts WHERE day >= ?1"),
                [day.to_string()],
                period,
            )?)
        };
        let back = |n: u64| today.checked_sub_days(Days::new(n)).unwrap_or(today);

        let mut query = self.db.prepare(&format!(
            "SELECT COUNT(*), AVG({OVERALL}), day FROM attempts GROUP BY day"
        ))?;
        let days: HashMap<NaiveDate, Period> = query
            .query_map([], |r| Ok((r.get::<_, String>(2)?, period(r)?)))?
            .filter_map(|row| {
                let (day, period) = row.ok()?;
                Some((day.parse().ok()?, period))
            })
            .collect();
        // A day that has not been practised yet does not break the streak.
        let first = u64::from(!days.contains_key(&today));
        let streak = (first..)
            .take_while(|&n| days.contains_key(&back(n)))
            .count();
        Ok(Stats {
            today: since(today)?,
            week: since(back(6))?,
            total: since(NaiveDate::MIN)?,
            streak,
            days,
            weak: self.weak_sounds(today)?,
        })
    }

    /// Sounds to work on: first those whose review is due, then those that went wrong most often in
    /// the last 200 attempts.
    fn weak_sounds(&self, today: NaiveDate) -> Result<Vec<WeakSound>> {
        let mut query = self.db.prepare("SELECT sound, due FROM reviews")?;
        let mut due: HashMap<String, NaiveDate> = query
            .query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?
            .filter_map(|row| {
                let (sound, day) = row.ok()?;
                Some((sound, day.parse().ok()?))
            })
            .collect();
        let mut query = self
            .db
            .prepare("SELECT report FROM attempts WHERE scorer = ?1 ORDER BY id DESC LIMIT 200")?;
        let reports = query.query_map([SCORER_VERSION], |r| r.get::<_, String>(0))?;
        let mut sounds: HashMap<String, (WeakSound, usize)> = HashMap::new();
        for report in reports {
            let report: Report = serde_json::from_str(&report?)?;
            for word in &report.words {
                let weak = word.weak_sound();
                for (i, sound) in word.sounds.iter().enumerate() {
                    let (entry, said) = sounds.entry(sound.sound.clone()).or_insert_with(|| {
                        let empty = WeakSound {
                            sound: sound.sound.clone(),
                            score: 0.0,
                            count: 0,
                            words: Vec::new(),
                            due: due.remove(&sound.sound),
                        };
                        (empty, 0)
                    });
                    entry.score += sound.score;
                    *said += 1;
                    if weak != Some(i) {
                        continue;
                    }
                    entry.count += 1;
                    let plain = word
                        .text
                        .trim_matches(|c: char| !c.is_alphanumeric())
                        .to_lowercase();
                    if entry.words.len() < 3 && !entry.words.contains(&plain) {
                        entry.words.push(plain);
                    }
                }
            }
        }
        let mut sounds: Vec<WeakSound> = sounds
            .into_values()
            .filter(|(s, _)| s.count > 0 || s.due.is_some())
            .map(|(mut s, said)| {
                s.score /= said as f64;
                s
            })
            .collect();
        sounds.sort_by(|a, b| {
            // Practised already and resting until its review.
            let group = |s: &WeakSound| match s.due {
                Some(day) if day <= today => 0,
                None => 1,
                Some(_) => 2,
            };
            group(a)
                .cmp(&group(b))
                .then(b.count.cmp(&a.count))
                .then(a.score.total_cmp(&b.score))
        });
        sounds.truncate(5);
        Ok(sounds)
    }

    pub fn setting(&self, key: &str) -> Option<String> {
        self.db
            .query_row("SELECT value FROM settings WHERE key = ?1", [key], |r| {
                r.get(0)
            })
            .optional()
            .ok()
            .flatten()
    }

    pub fn set_setting(&self, key: &str, value: &str) -> Result<()> {
        self.db.execute(
            "INSERT INTO settings (key, value) VALUES (?1, ?2)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            [key, value],
        )?;
        Ok(())
    }

    /// Bytes used by lessons and recordings.
    pub fn size(&self) -> u64 {
        ["lessons", "attempts"]
            .iter()
            .filter_map(|sub| fs::read_dir(self.dir.join(sub)).ok())
            .flatten()
            .filter_map(|entry| Some(entry.ok()?.metadata().ok()?.len()))
            .sum()
    }
}

fn now() -> i64 {
    Local::now().timestamp_millis()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::score::{SoundScore, WordScore};

    fn report(score: f64) -> Report {
        Report {
            accuracy: score,
            fluency: score,
            completeness: score,
            words: vec![WordScore {
                text: "Think,".into(),
                score: Some(score),
                start: 0.0,
                end: 1.0,
                sounds: vec![SoundScore {
                    sound: "θ".into(),
                    score,
                }],
            }],
        }
    }

    struct Temp(PathBuf);
    impl Drop for Temp {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn store(name: &str) -> (Temp, Store) {
        let dir = std::env::temp_dir().join(format!("echoic-{name}-{}", std::process::id()));
        let store = Store::open(&dir).unwrap();
        (Temp(dir), store)
    }

    #[test]
    fn lessons_track_progress() {
        let (_dir, s) = store("lessons");
        let id = s
            .add_lesson("A", LOCAL, None, "lessons/a.wav", 9.0)
            .unwrap();
        let other = s
            .add_lesson("B", LOCAL, Some("https://x"), "lessons/b.wav", 9.0)
            .unwrap();
        assert_eq!(s.lessons().unwrap()[0].id, other);
        assert!(s.lessons().unwrap()[0].sentences.is_none());

        let sentence = Sentence {
            text: "Think,".into(),
            start: 0.0,
            end: 1.0,
        };
        s.set_sentences(id, &[sentence]).unwrap();
        std::thread::sleep(std::time::Duration::from_millis(3));
        s.set_position(id, 0).unwrap();
        for score in [60.0, 80.0] {
            s.add_attempt(id, 0, "Think,", "attempts/1.wav", &report(score))
                .unwrap();
        }
        let first = s.lessons().unwrap().remove(0);
        assert_eq!((first.id, first.practised), (id, 1));
        assert!((first.score.unwrap() - 80.0).abs() < 1e-9);
        let last = s.last_attempts(id, 0).unwrap();
        assert_eq!(last.len(), 2);
        assert_eq!(last[0].report.accuracy, 80.0);
    }

    #[test]
    fn statistics_survive_deleting_a_lesson() {
        let (_dir, s) = store("stats");
        let id = s.add_lesson("A", "x", None, "lessons/a.wav", 9.0).unwrap();
        let today: NaiveDate = "2027-01-01".parse().unwrap();
        for (back, score) in [(1, 10.0), (2, 90.0), (2, 80.0), (9, 100.0)] {
            let day = today.checked_sub_days(Days::new(back)).unwrap();
            s.add_attempt_on(day, id, 0, "Think,", "x", &report(score))
                .unwrap();
        }
        s.delete_lesson(id).unwrap();
        let stats = s.stats(today).unwrap();
        assert_eq!(
            (stats.today.count, stats.week.count, stats.total.count),
            (0, 3, 4)
        );
        assert_eq!(stats.streak, 2);
        assert_eq!(stats.weak[0].words, ["think"]);
        assert_eq!((stats.weak[0].count, stats.weak[0].score), (1, 70.0));
        assert_eq!(
            s.stats(today.checked_sub_days(Days::new(1)).unwrap())
                .unwrap()
                .streak,
            2
        );
    }

    fn three_sentences(s: &Store) -> i64 {
        let id = s
            .add_lesson("A", LOCAL, None, "lessons/a.wav", 9.0)
            .unwrap();
        let sentences: Vec<Sentence> = (0..3)
            .map(|i| Sentence {
                text: format!("Think {i}."),
                start: i as f64,
                end: i as f64 + 1.0,
            })
            .collect();
        s.set_sentences(id, &sentences).unwrap();
        id
    }

    #[test]
    fn attempts_follow_their_sentence_when_others_change() {
        let (_dir, s) = store("edit");
        let id = three_sentences(&s);
        for i in 0..3 {
            let score = 50.0 + 10.0 * i as f64;
            s.add_attempt(id, i, "x", "x", &report(score)).unwrap();
        }
        // Split the middle one.
        let mut now = s.lessons().unwrap()[0].sentences.clone().unwrap();
        now.insert(1, now[1].clone());
        s.edit_sentences(id, &now, 1..2, 1).unwrap();
        let score = |i: usize| {
            let last = s.last_attempts(id, i).unwrap();
            last.first().map(|a| a.report.accuracy)
        };
        assert_eq!(
            [0, 1, 2, 3].map(score),
            [Some(50.0), None, None, Some(70.0)]
        );
        assert_eq!(s.lessons().unwrap()[0].practised, 2);
        // Merge the first two.
        now.remove(0);
        s.edit_sentences(id, &now, 0..2, -1).unwrap();
        assert_eq!([0, 1, 2].map(score), [None, None, Some(70.0)]);
        assert_eq!(s.lessons().unwrap()[0].sentences.as_ref().unwrap().len(), 3);
        let today = Local::now().date_naive();
        assert_eq!(s.stats(today).unwrap().total.count, 3);
    }

    #[test]
    fn tidying_keeps_the_last_three_and_the_best() {
        let (dir, s) = store("tidy");
        let id = three_sentences(&s);
        let add = |sentence: usize, n: usize, score: f64| {
            let name = format!("attempts/{sentence}-{n}.wav");
            fs::write(dir.0.join(&name), "x").unwrap();
            s.add_attempt(id, sentence, "x", &name, &report(score))
                .unwrap();
        };
        for (n, score) in [40.0, 90.0, 50.0, 60.0, 70.0, 30.0].into_iter().enumerate() {
            add(0, n, score);
        }
        add(1, 0, 10.0);
        // An odd name must never lead outside the folder.
        fs::write(dir.0.join("lessons/a.wav"), "x").unwrap();
        s.add_attempt(id, 2, "x", "attempts/../lessons/a.wav", &report(1.0))
            .unwrap();
        for n in 0..3 {
            add(2, n, 50.0);
        }
        assert_eq!(s.tidy().unwrap(), 3);
        assert_eq!(s.tidy().unwrap(), 0);
        let mut left: Vec<_> = fs::read_dir(dir.0.join("attempts"))
            .unwrap()
            .map(|f| f.unwrap().file_name().into_string().unwrap())
            .collect();
        left.sort();
        let kept = ["0-1", "0-3", "0-4", "0-5", "1-0", "2-0", "2-1", "2-2"];
        assert_eq!(left, kept.map(|n| format!("{n}.wav")));
        assert!(dir.0.join("lessons/a.wav").exists());
        let today = Local::now().date_naive();
        assert_eq!(s.stats(today).unwrap().total.count, 11);
        // A deleted lesson takes its recordings along.
        s.delete_lesson(id).unwrap();
        s.tidy().unwrap();
        assert_eq!(fs::read_dir(dir.0.join("attempts")).unwrap().count(), 0);
        assert_eq!(s.stats(today).unwrap().total.count, 11);
    }

    #[test]
    fn a_sound_comes_back_when_its_review_is_due() {
        let (_dir, s) = store("review");
        let id = three_sentences(&s);
        s.add_attempt(id, 0, "x", "x", &report(10.0)).unwrap();
        s.add_attempt(id, 1, "x", "x", &report(10.0)).unwrap();
        s.add_attempt(id, 1, "x", "x", &report(90.0)).unwrap();
        assert_eq!(s.missed("θ").unwrap(), [(id, 0)]);
        assert_eq!(s.review_stage("θ"), 0);
        let day: NaiveDate = "2027-01-04".parse().unwrap();
        s.set_review("θ", 1, day).unwrap();
        s.set_review("θ", 2, day).unwrap();
        assert_eq!(s.review_stage("θ"), 2);
        assert_eq!(s.stats(day).unwrap().weak[0].due, Some(day));
    }

    #[test]
    fn settings_are_remembered() {
        let (_dir, s) = store("settings");
        assert_eq!(s.setting("speed"), None);
        s.set_setting("speed", "0.75").unwrap();
        s.set_setting("speed", "0.6").unwrap();
        assert_eq!(s.setting("speed").as_deref(), Some("0.6"));
    }
}
