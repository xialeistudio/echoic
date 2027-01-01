#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use anyhow::Result;
use echoic::{
    store::Store,
    ui::{self, Shell},
};
use gpui::{AppContext, Bounds, TitlebarOptions, WindowBounds, WindowOptions, point, px, size};

fn main() -> Result<()> {
    let store = Store::open(&Store::default_dir()?)?;
    gpui_platform::application()
        .with_assets(gpui_kit_assets::Assets)
        .run(move |cx| {
            if let Err(e) = ui::init(cx) {
                eprintln!("cannot start: {e:#}");
                return cx.quit();
            }
            cx.on_window_closed(|cx, _| cx.quit()).detach();
            // The screen without the taskbar or menu bar, which on a laptop can be lower than 820,
            // less the frame that Windows adds around the window.
            let screen = cx
                .primary_display()
                .map_or(Bounds::centered(None, size(px(1280.), px(820.)), cx), |d| {
                    d.visible_bounds().dilate(px(-8.))
                });
            let fit = |w, h| size(px(w).min(screen.size.width), px(h).min(screen.size.height));
            let options = WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(Bounds::centered_at(
                    screen.center(),
                    fit(1280., 820.),
                ))),
                window_min_size: Some(fit(1040., 760.)),
                titlebar: Some(TitlebarOptions {
                    title: Some("Echoic".into()),
                    appears_transparent: true,
                    traffic_light_position: Some(point(px(16.), px(15.))),
                }),
                ..Default::default()
            };
            let opened = cx.open_window(options, |window, cx| {
                let shell = cx.new(|cx| Shell::new(store, window, cx));
                shell.update(cx, |shell, cx| shell.start(cx));
                cx.new(|cx| gpui_component::Root::new(shell, window, cx))
            });
            cx.spawn(async move |cx| {
                if let Err(e) = opened.await {
                    eprintln!("cannot open a window: {e:#}");
                    cx.update(|cx| cx.quit());
                }
            })
            .detach();
            cx.activate(true);
        });
    Ok(())
}
