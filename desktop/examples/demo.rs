//! Film one sentence being practised, off screen and silently, as raw 10 fps video on standard output.
//! Usage: ECHOIC_DATA=<dir> ECHOIC_FAKE_MIC=<wav> cargo run --release --example demo -- <lesson id> <sentence> [language] > frames.rgba
//! The size of a frame is printed to standard error; scripts/demo.sh turns the frames into a GIF.

use std::{
    io::Write,
    sync::Arc,
    time::{Duration, Instant},
};

use echoic::{
    store::Store,
    ui::{self, Phase, Shell},
};
use gpui::{AppContext, HeadlessAppContext, Keystroke, px, size};

const FRAME: Duration = Duration::from_millis(100);

fn main() -> anyhow::Result<()> {
    let args: Vec<String> = std::env::args().collect();
    let (lesson, sentence): (i64, usize) = (args[1].parse()?, args[2].parse()?);
    let language = args.get(3).map_or("en", String::as_str);
    let store = Store::open(&Store::default_dir()?)?;
    store.set_setting("appearance", "light")?;
    store.set_setting("language", language)?;
    echoic::i18n::set(Some(language));
    let text = gpui_platform::current_platform(true).text_system();
    let mut cx = HeadlessAppContext::with_platform(text, Arc::new(gpui_kit_assets::Assets), || {
        gpui_platform::current_headless_renderer()
    });
    cx.allow_parking();
    cx.update(ui::init)?;
    let mut shell = None;
    let window = cx.open_window(size(px(1280.), px(819.)), |window, cx| {
        let view = cx.new(|cx| Shell::new(store, window, cx));
        shell = Some(view.clone());
        cx.new(|cx| gpui_component::Root::new(view, window, cx))
    })?;
    let shell = shell.unwrap();
    let mut out = std::io::stdout().lock();

    cx.update(|cx| shell.update(cx, |s, cx| s.open_lesson(lesson, cx)));
    let press = |cx: &mut HeadlessAppContext, key: &'static str| {
        let keystroke = Keystroke::parse(key).unwrap();
        cx.update_window(window.into(), |_, window, cx| {
            window.dispatch_keystroke(keystroke, cx);
        })
        .unwrap();
        cx.run_until_parked();
    };
    let step = |cx: &mut HeadlessAppContext| {
        cx.advance_clock(FRAME / 2);
        cx.update_window(window.into(), |_, window, cx| {
            window.simulate_next_frame(cx)
        })
        .unwrap();
        cx.run_until_parked();
    };
    cx.update(|cx| shell.update(cx, |s, cx| s.show_sentence(sentence - 1, cx)));
    for _ in 0..40 {
        std::thread::sleep(FRAME / 2);
        step(&mut cx);
    }

    // A moment to read the sentence, the whole round, and a while to look at the result.
    let (mut before, mut after) = (8, 0);
    let (mut started, mut number) = (Instant::now(), 0);
    while after < 45 {
        if before > 0 {
            before -= 1;
            if before == 0 {
                press(&mut cx, "enter");
            }
        } else if cx.update(|cx| {
            let practice = shell.read(cx).practice.as_ref();
            practice.is_some_and(|p| matches!(p.phase, Phase::Idle))
        }) {
            after += 1;
        }
        step(&mut cx);
        step(&mut cx);
        let image = cx.capture_screenshot(window.into())?;
        if number == 0 {
            eprintln!("{}x{}", image.width(), image.height());
            started = Instant::now();
        }
        out.write_all(image.as_raw())?;
        number += 1;
        let next = started + FRAME * number;
        match next.checked_duration_since(Instant::now()) {
            Some(left) => std::thread::sleep(left),
            None => eprintln!("frame {number} is late"),
        }
    }
    Ok(())
}
