//! The menu bar of macOS. Windows has none; there the settings page offers the same.

use gpui::{App, Context, KeyBinding, Menu, MenuItem, actions};

use super::{Page, Shell};
use crate::tr;

actions!(
    echoic,
    [
        About,
        CheckForUpdates,
        OpenSettings,
        HideApp,
        HideOthers,
        ShowAll,
        Quit
    ]
);

/// What works without a window.
pub(super) fn init(cx: &mut App) {
    if cfg!(target_os = "macos") {
        cx.bind_keys([
            KeyBinding::new("cmd-q", Quit, None),
            KeyBinding::new("cmd-,", OpenSettings, None),
            KeyBinding::new("cmd-h", HideApp, None),
            KeyBinding::new("alt-cmd-h", HideOthers, None),
        ]);
    } else {
        cx.bind_keys([KeyBinding::new("ctrl-q", Quit, None)]);
    }
    cx.on_action(|_: &Quit, cx| cx.quit());
    cx.on_action(|_: &About, _| about());
    cx.on_action(|_: &HideApp, cx| cx.hide());
    cx.on_action(|_: &HideOthers, cx| cx.hide_other_apps());
    cx.on_action(|_: &ShowAll, cx| cx.unhide_other_apps());
}

/// The menus, in the current language.
pub(super) fn show(cx: &mut App) {
    cx.set_menus([Menu::new("Echoic").items([
        MenuItem::action(tr!("menu.about"), About),
        MenuItem::action(tr!("menu.updates"), CheckForUpdates),
        MenuItem::separator(),
        MenuItem::action(tr!("menu.settings"), OpenSettings),
        MenuItem::separator(),
        MenuItem::action(tr!("menu.hide"), HideApp),
        MenuItem::action(tr!("menu.hide_others"), HideOthers),
        MenuItem::action(tr!("menu.show_all"), ShowAll),
        MenuItem::separator(),
        MenuItem::action(tr!("app.quit"), Quit),
    ])]);
}

impl Shell {
    /// The entries that lead to a page.
    pub(super) fn listen_to_menus(cx: &mut Context<Self>) {
        let shell = cx.weak_entity();
        // For the whole app, not for one element as `Context::on_action` does.
        let cx: &mut App = cx;
        cx.on_action({
            let shell = shell.clone();
            move |_: &OpenSettings, cx| {
                let _ = shell.update(cx, |s, cx| s.go(Page::Settings, cx));
            }
        });
        cx.on_action(move |_: &CheckForUpdates, cx| {
            let _ = shell.update(cx, |s, cx| {
                s.go(Page::Settings, cx);
                s.notice = Some(tr!("update.checking").into());
                s.look_for_update(cx);
            });
        });
    }
}

/// The system's own panel: icon, name, version and the copyright line of Info.plist.
#[cfg(target_os = "macos")]
fn about() {
    use objc2::{MainThreadMarker, runtime::AnyObject};
    use objc2_app_kit::{NSAboutPanelOptionVersion, NSApplication};
    use objc2_foundation::{NSDictionary, NSString};

    let Some(main) = MainThreadMarker::new() else {
        return;
    };
    // Otherwise the same number is repeated in brackets, as the number of the build.
    let none = NSString::new();
    let none: &AnyObject = &none;
    // SAFETY: the key is a constant of AppKit, and its value is a string as documented.
    unsafe {
        let options = NSDictionary::from_slices(&[NSAboutPanelOptionVersion], &[none]);
        NSApplication::sharedApplication(main).orderFrontStandardAboutPanelWithOptions(&options);
    }
}

#[cfg(not(target_os = "macos"))]
fn about() {}
