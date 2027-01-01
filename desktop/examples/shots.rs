//! Draw every page off screen and save it as a picture.
//! Usage: ECHOIC_DATA=<dir> ECHOIC_FAKE_MIC=<wav> cargo run --example shots -- <out dir> [width] [light|dark] [language] [pages]
//! With `pages` it only opens every page and does not practise.

use std::{path::PathBuf, sync::Arc, time::Duration};

use echoic::{
    store::Store,
    ui::{self, Page, Phase, Shell},
};
use gpui::{
    AnyWindowHandle, AppContext, Entity, HeadlessAppContext, Keystroke, Modifiers, MouseButton,
    MouseDownEvent, MouseUpEvent, PlatformInput, point, px, size,
};

struct Stage {
    cx: HeadlessAppContext,
    window: AnyWindowHandle,
    shell: Entity<Shell>,
    out: PathBuf,
}

impl Stage {
    /// Let `seconds` pass both for timers and for real.
    fn wait(&mut self, seconds: f64) {
        for _ in 0..(seconds / 0.05).ceil() as usize {
            std::thread::sleep(Duration::from_millis(50));
            self.cx.advance_clock(Duration::from_millis(50));
            // Off screen nothing else delivers the frames that animations ask for.
            self.cx
                .update_window(self.window, |_, window, cx| window.simulate_next_frame(cx))
                .unwrap();
            self.cx.run_until_parked();
        }
    }

    fn wait_for(&mut self, what: &str, done: impl Fn(&Shell) -> bool) {
        for _ in 0..600 {
            let shell = self.shell.clone();
            if self.cx.update(|cx| done(shell.read(cx))) {
                return;
            }
            self.wait(0.05);
        }
        panic!("gave up waiting for {what}");
    }

    fn key(&mut self, key: &'static str) {
        let keystroke = Keystroke::parse(key).unwrap();
        self.cx
            .update_window(self.window, |_, window, cx| {
                window.dispatch_keystroke(keystroke, cx);
            })
            .unwrap();
        self.cx.run_until_parked();
    }

    fn click(&mut self, x: f32, y: f32) {
        let position = point(px(x), px(y));
        let down = MouseDownEvent {
            button: MouseButton::Left,
            position,
            modifiers: Modifiers::default(),
            click_count: 1,
            first_mouse: false,
        };
        let up = MouseUpEvent {
            button: MouseButton::Left,
            position,
            modifiers: Modifiers::default(),
            click_count: 1,
        };
        self.cx
            .update_window(self.window, |_, window, cx| {
                window.dispatch_event(PlatformInput::MouseDown(down), cx);
                window.dispatch_event(PlatformInput::MouseUp(up), cx);
            })
            .unwrap();
        self.cx.run_until_parked();
    }

    fn go(&mut self, page: Page) {
        let shell = self.shell.clone();
        self.cx
            .update(|cx| shell.update(cx, |s, cx| s.go(page, cx)));
        self.cx.run_until_parked();
    }

    fn scroll(&mut self, x: f32, y: f32, by: f32) {
        let event = gpui::ScrollEvent {
            position: point(px(x), px(y)),
            delta: gpui::ScrollDelta::Pixels(point(px(0.), px(by))),
            ..Default::default()
        };
        self.cx
            .update_window(self.window, |_, window, cx| {
                window.dispatch_event(PlatformInput::Scroll(event), cx);
            })
            .unwrap();
        self.cx.run_until_parked();
    }

    fn edit(&mut self) {
        let shell = self.shell.clone();
        self.cx
            .update_window(self.window, |_, window, cx| {
                shell.update(cx, |s, cx| s.start_editing(window, cx))
            })
            .unwrap();
        self.wait(0.3);
    }

    fn sentences(&mut self) -> Vec<String> {
        let shell = self.shell.clone();
        self.cx.update(|cx| {
            let practice = shell.read(cx).practice.as_ref().unwrap();
            let all = practice.lesson.sentences.iter().flatten();
            all.map(|s| s.text.clone()).collect()
        })
    }

    fn shoot(&mut self, name: &str) {
        self.cx.run_until_parked();
        let image = self.cx.capture_screenshot(self.window).unwrap();
        image.save(self.out.join(format!("{name}.png"))).unwrap();
        println!("{name}");
    }
}

fn main() -> anyhow::Result<()> {
    let mut args = std::env::args().skip(1);
    let out = PathBuf::from(args.next().expect("output folder"));
    let side: f32 = args.next().map_or(1280., |w| w.parse().unwrap());
    let store = Store::open(&Store::default_dir()?)?;
    if let Some(appearance) = args.next() {
        store.set_setting("appearance", &appearance)?;
    }
    let language = args.next().unwrap_or("zh-CN".into());
    store.set_setting("language", &language)?;
    let only_pages = args.next().is_some();
    echoic::i18n::set(Some(&language));
    let text = gpui_platform::current_platform(true).text_system();
    let mut cx = HeadlessAppContext::with_platform(text, Arc::new(gpui_kit_assets::Assets), || {
        gpui_platform::current_headless_renderer()
    });
    cx.allow_parking();
    let start = std::time::Instant::now();
    let text = cx.update(|cx| cx.text_system().clone());
    let [english, chinese] = ui::look::installed_fonts(&text);
    println!(
        "{} English and {} other fonts read in {:?}",
        english.len(),
        chinese.len(),
        start.elapsed()
    );
    let has = |list: &[gpui::SharedString], name: &str| list.iter().any(|f| f == name);
    if cfg!(target_os = "macos") {
        let own = ui::look::default_cjk();
        assert!(has(&english, "Charter") && !has(&english, own));
        assert!(has(&chinese, own) && !has(&chinese, "Charter"));
    }
    cx.update(ui::init)?;
    let mut shell = None;
    let window = cx.open_window(size(px(side), px((side * 0.64).max(760.))), |window, cx| {
        let view = cx.new(|cx| Shell::new(store, window, cx));
        shell = Some(view.clone());
        cx.new(|cx| gpui_component::Root::new(view, window, cx))
    })?;
    let mut stage = Stage {
        cx,
        window: window.into(),
        shell: shell.unwrap(),
        out,
    };

    stage.go(Page::Home);
    stage.shoot("home");
    // What drawing the busiest page costs.
    let start = std::time::Instant::now();
    for _ in 0..100 {
        stage
            .cx
            .update_window(stage.window, |_, window, cx| {
                window.refresh();
                window.draw(cx).clear(cx);
            })
            .unwrap();
    }
    println!("home page: {:?} per frame", start.elapsed() / 100);
    stage.go(Page::Lessons);
    stage.shoot("lessons");
    stage.go(Page::Welcome);
    stage.wait(3.0);
    stage.shoot("welcome");
    stage.go(Page::Settings);
    stage.wait(1.0);
    stage.shoot("settings");
    for part in 2..=3 {
        stage.scroll(side / 2., 400., -620.);
        stage.shoot(&format!("settings-{part}"));
    }
    let shell = stage.shell.clone();
    stage
        .cx
        .update(|cx| shell.update(cx, |s, cx| s.open_licences(cx)));
    stage.shoot("licences");
    stage.cx.update(|cx| {
        shell.update(cx, |s, cx| {
            s.licence = Some(8);
            cx.notify();
        })
    });
    stage.shoot("licences-text");
    if only_pages {
        stage.go(Page::Gallery);
        stage.wait_for("the gallery", |s| matches!(s.feed, ui::Feed::Ready(_)));
        stage.shoot("gallery");
        let id = stage
            .cx
            .update(|cx| shell.read(cx).lessons.first().map(|l| l.id));
        if let Some(id) = id {
            stage
                .cx
                .update(|cx| shell.update(cx, |s, cx| s.open_lesson(id, cx)));
            stage.wait(2.0);
            stage.shoot("practice");
            stage.edit();
            stage.shoot("practice-edit");
        }
        return Ok(());
    }
    stage.go(Page::Settings);
    stage.wait(0.5);
    stage.click(side / 2. + (side - 116.).min(860.) / 2. - 140., 309.);
    stage.wait(0.5);
    stage.shoot("settings-fonts");
    for key in ["g", "e", "o", "r"] {
        stage.key(key);
    }
    stage.wait(0.5);
    stage.key("enter");
    stage.wait(0.5);
    stage.shoot("settings-font-chosen");
    println!("English font: {}", ui::look::english_family());
    // Back to the default for the other pages.
    stage.cx.update(|cx| {
        shell.update(cx, |s, _| s.store.set_setting("english_font", "").unwrap());
        ui::look::set_fonts("", "");
    });
    stage.cx.update(|cx| {
        shell.update(cx, |s, cx| {
            s.by_hand = Some(0);
            cx.notify();
        })
    });
    stage.shoot("settings-by-hand");
    stage.go(Page::Gallery);
    stage.wait_for("the gallery", |s| matches!(s.feed, ui::Feed::Ready(_)));
    stage.shoot("gallery");

    let shell = stage.shell.clone();
    let empty = stage.cx.update(|cx| shell.read(cx).lessons.is_empty());
    if empty {
        // The whole way from a feed to sentences, through the same code as the button.
        stage.cx.update(|cx| {
            shell.update(cx, |s, cx| {
                let ui::Feed::Ready(all) = &s.feed else {
                    return;
                };
                let short = all
                    .iter()
                    .find(|e| (30..120).contains(&e.duration))
                    .cloned();
                s.import_episode(&short.expect("a short episode"), cx);
            })
        });
        stage.shoot("gallery-importing");
        stage.wait_for("sentences", |s| {
            s.imports.is_empty() && s.lessons.iter().any(|l| l.sentences.is_some())
        });
        stage.go(Page::Lessons);
        stage.shoot("lessons-imported");
    }
    let ready = stage.cx.update(|cx| {
        shell.update(cx, |s, cx| {
            let first = s
                .lessons
                .iter()
                .find(|l| l.sentences.is_some())
                .map(|l| l.id);
            if let Some(id) = first {
                s.open_lesson(id, cx);
            }
            first.is_some()
        })
    });
    if ready && std::env::var_os("ECHOIC_FAKE_MIC").is_some() {
        stage.wait(0.15);
        stage.shoot("practice-0-entering");
        stage.wait(2.0);
        stage.shoot("practice-1-open");
        stage.key("enter");
        stage.wait(1.0);
        stage.shoot("practice-2-listen");
        let phase = |test: fn(&Phase) -> bool| {
            move |s: &Shell| s.practice.as_ref().is_some_and(|p| test(&p.phase))
        };
        stage.wait_for("recording", phase(|p| matches!(p, Phase::Record(_))));
        stage.wait(1.5);
        stage.shoot("practice-3-record");
        stage.wait_for("scoring", phase(|p| !matches!(p, Phase::Record(_))));
        stage.shoot("practice-3-scoring");
        stage.wait_for("the score", phase(|p| matches!(p, Phase::Idle)));
        stage.wait(0.35);
        stage.shoot("practice-4-revealing");
        stage.wait(1.5);
        stage.shoot("practice-4-result");
        stage.key("s");
        stage.key("space");
        stage.wait(0.8);
        stage.shoot("practice-5-slow");
        stage.key("space");
        stage.key("m");
        stage.wait(0.8);
        stage.shoot("practice-6-mine");
        stage.key("m");
        let shell = stage.shell.clone();
        stage
            .cx
            .update(|cx| shell.update(cx, |s, cx| s.practise_word(1, cx)));
        stage.wait_for(
            "recording one word",
            phase(|p| matches!(p, Phase::Record(_))),
        );
        stage.shoot("practice-7-word");
        stage.key("enter");
        stage.wait_for("the word's score", phase(|p| matches!(p, Phase::Idle)));
        stage.shoot("practice-8-word-result");
        for _ in 0..4 {
            stage.key("right");
        }
        stage.wait(1.0);
        stage.shoot("practice-9-next");
        // Correct a sentence with the keyboard, split it, put it together again.
        let before = stage.sentences();
        let at = |s: &Shell| s.practice.as_ref().unwrap().index;
        let index = stage.cx.update(|cx| at(shell.read(cx)));
        stage.edit();
        for key in ["home", "alt-right", "alt-right"] {
            stage.key(key);
        }
        stage.shoot("edit-1-open");
        let run = |stage: &mut Stage, what: fn(&mut Shell, &mut gpui::Context<Shell>)| {
            let shell = stage.shell.clone();
            stage.cx.update(|cx| shell.update(cx, what));
            stage.wait(1.0);
        };
        run(&mut stage, Shell::split_sentence);
        let after = stage.sentences();
        println!("split: {:?}", &after[index..index + 2]);
        assert_eq!(after.len(), before.len() + 1);
        assert_eq!(after[index..index + 2].join(" "), before[index]);
        stage.shoot("edit-2-split");
        stage.edit();
        run(&mut stage, |s, cx| s.merge_sentence(true, cx));
        assert_eq!(stage.sentences(), before);
        stage.edit();
        stage.key("escape");
        let editing = |s: &Shell| s.editing.is_none() && s.page == Page::Practice;
        assert!(
            stage.cx.update(|cx| editing(shell.read(cx))),
            "escape only cancels"
        );
        stage.key("escape");
        assert!(stage.cx.update(|cx| shell.read(cx).page == Page::Lessons));

        // One sound across lessons.
        run(&mut stage, |s, cx| s.start_drill("θ", cx));
        stage.wait(1.0);
        stage.shoot("drill-1");
        stage.key("right");
        stage.wait(0.5);
        stage.shoot("drill-2");
        run(&mut stage, |s, cx| s.start_drill("ʒ", cx));
        stage.key("escape");
        assert!(stage.cx.update(|cx| shell.read(cx).page == Page::Home));
        stage.shoot("home-after");

        // A short set, up to its review.
        run(&mut stage, |s, cx| s.start_drill("ɔɪ", cx));
        let set = |s: &Shell| s.practice.as_ref().unwrap().place().1;
        let count = stage.cx.update(|cx| set(shell.read(cx)));
        println!("{count} sentences with ɔɪ");
        for i in 0..count {
            if i > 0 {
                stage.key("right");
            }
            stage.wait(1.0);
            stage.key("enter");
            stage.wait_for("recording", phase(|p| matches!(p, Phase::Record(_))));
            stage.wait(1.5);
            stage.key("enter");
            stage.wait_for("the score", phase(|p| matches!(p, Phase::Idle)));
        }
        stage.wait(1.0);
        stage.shoot("drill-3-done");
        let reviewed = stage.cx.update(|cx| {
            let s = shell.read(cx);
            let due = |w: &echoic::store::WeakSound| w.sound == "ɔɪ" && w.due.is_some();
            let day = chrono::Local::now().date_naive() + chrono::Days::new(1);
            s.store.stats(day).unwrap().weak.iter().any(due)
        });
        assert!(reviewed, "a finished set is reviewed");

        // The microphone test, with the recording that stands in for one.
        stage.go(Page::Welcome);
        run(&mut stage, Shell::test_microphone);
        stage.wait(1.0);
        stage.shoot("welcome-microphone");
        run(&mut stage, Shell::test_microphone);
        // The built-in lesson.
        run(&mut stage, Shell::open_sample);
        stage.wait(1.0);
        stage.shoot("sample");
    }
    Ok(())
}
