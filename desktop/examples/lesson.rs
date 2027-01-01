//! Import a real recording into a data folder and score a sentence against itself.
//! Usage: ECHOIC_DATA=<dir> cargo run --example lesson [title words]

use std::time::Instant;

use echoic::{asr, audio, engine::Engine, gallery, net, store::Store};

fn main() -> anyhow::Result<()> {
    let wanted = std::env::args().nth(1).unwrap_or_default().to_lowercase();
    let store = Store::open(&Store::default_dir()?)?;
    let engine = Engine::new(store.path("models"));

    let t = Instant::now();
    let episodes = gallery::load(&store.path("gallery.json"), false)?;
    println!("{} episodes in {:.1?}", episodes.len(), t.elapsed());
    let mut by_program = std::collections::BTreeMap::new();
    for e in &episodes {
        *by_program.entry(e.program.as_str()).or_insert(0) += 1;
    }
    println!("{by_program:?}");
    let episode = episodes
        .iter()
        .find(|e| e.title.to_lowercase().contains(&wanted) && (60..420).contains(&e.duration))
        .or_else(|| {
            episodes
                .iter()
                .find(|e| e.title.to_lowercase().contains(&wanted))
        })
        .ok_or_else(|| anyhow::anyhow!("no such episode"))?;
    println!(
        "{} — {} ({} s)",
        episode.program, episode.title, episode.duration
    );

    let t = Instant::now();
    let file = store.path("lessons/example.download");
    net::download(&episode.url, &file, None, &net::Progress::default())?;
    println!("downloaded in {:.1?}", t.elapsed());
    let t = Instant::now();
    let name = format!("lessons/{}.wav", chrono::Local::now().timestamp_micros());
    let seconds = audio::import(&file, &store.path(&name))?;
    std::fs::remove_file(file)?;
    println!("decoded {seconds:.1} s in {:.1?}", t.elapsed());

    let t = Instant::now();
    let lesson = audio::read_clip(&store.path(&name), 0., f64::MAX)?;
    let samples = audio::resample(&lesson, audio::LESSON_RATE, audio::MODEL_RATE);
    let mut sentences = asr::transcribe(&engine.listening_model(), &samples, |_| {})?;
    engine.tighten(&lesson, &mut sentences);
    println!("{} sentences in {:.1?}", sentences.len(), t.elapsed());
    for s in &sentences {
        println!("{:7.2} {:5.2}  {}", s.start, s.end - s.start, s.text);
    }
    let origin = format!("{} {}", episode.source.label(), episode.program);
    let lesson = store.add_lesson(&episode.title, &origin, Some(&episode.url), &name, seconds)?;
    store.set_sentences(lesson, &sentences)?;

    for s in sentences
        .iter()
        .filter(|s| s.text.split(' ').count() > 5)
        .take(3)
    {
        let clip = audio::read_clip(&store.path(&name), s.start, s.end)?;
        let t = Instant::now();
        let report = engine.score(&clip, &s.text)?;
        println!(
            "\n{} → {:.0} (accuracy {:.0}, fluency {:.0}, complete {:.0}) in {:.1?}",
            s.text,
            report.overall(),
            report.accuracy,
            report.fluency,
            report.completeness,
            t.elapsed()
        );
        for w in &report.words {
            let sounds: Vec<String> = w
                .sounds
                .iter()
                .map(|s| format!("{}{:.0}", s.sound, s.score))
                .collect();
            println!("  {:12} {:>4.0?}  {}", w.text, w.score, sounds.join(" "));
        }
    }
    Ok(())
}
