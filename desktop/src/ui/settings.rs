//! Appearance, models, playback speed and where things are kept.

use gpui::{
    AnyElement, App, ClipboardItem, Context, Div, Entity, IntoElement, SharedString, Window, div,
    prelude::*, px, rgb,
};
use gpui_component::{
    IndexPath,
    searchable_list::{SearchableListItem, SearchableVec},
    select::{Select, SelectEvent, SelectState},
};

use super::{
    ModelDownload, Page, Shell, Update,
    look::{self, Appearance},
    style::*,
};
use crate::{
    engine::Engine,
    i18n,
    phonetics::{self, Style},
    reminder, sound, tr,
};

const SPEEDS: [f64; 4] = [0.6, 0.7, 0.75, 0.85];

/// When a reminder that has just been turned on arrives.
const DEFAULT_TIME: &str = "20:00";
const GOALS: [usize; 5] = [5, 10, 20, 30, 50];

/// One line of a drop-down list. Font families are shown in their own letters.
#[derive(Clone)]
pub struct Choice {
    value: SharedString,
    title: SharedString,
    font: bool,
}

pub type Choices = SearchableVec<Choice>;

impl SearchableListItem for Choice {
    type Value = SharedString;

    fn title(&self) -> SharedString {
        self.title.clone()
    }

    fn render(&self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let mut font = reading_font(REGULAR);
        if self.font {
            font.family = self.value.clone();
        }
        div().font(font).truncate().child(self.title.clone())
    }

    fn value(&self) -> &SharedString {
        &self.value
    }
}

fn row(title: &'static str, about: impl Into<SharedString>, control: impl IntoElement) -> Div {
    div()
        .border_t_1()
        .border_color(rgb(t().line))
        .py(px(16.))
        .flex()
        .items_center()
        .gap(px(30.))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .child(div().text_size(px(16.)).font_weight(BOLD).child(title))
                .child(note(about)),
        )
        .child(control)
}

impl Shell {
    pub(super) fn settings_page(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        if self.fonts.is_none() {
            self.read_fonts(window, cx);
        }
        if self.lists.is_none() {
            self.make_lists(window, cx);
        }
        let appearance =
            div()
                .flex()
                .gap(px(6.))
                .children(Appearance::ALL.map(|(value, key, name)| {
                    chip(
                        key,
                        tr!(name),
                        self.appearance == value,
                        cx.listener(move |s, _, window, cx| {
                            s.appearance = value;
                            s.save("appearance", key);
                            look::apply(value, window.appearance(), cx);
                            cx.notify();
                        }),
                    )
                }));
        let symbols = div()
            .flex_none()
            .flex()
            .gap(px(6.))
            .children(Style::ALL.map(|(value, key, name)| {
                chip(
                    key,
                    tr!(name),
                    phonetics::style() == value,
                    cx.listener(move |s, _, _, cx| {
                        phonetics::choose(Some(key));
                        s.save("phonetics", key);
                        cx.notify();
                    }),
                )
            }));
        let goals = div().flex().gap(px(6.)).children(GOALS.map(|goal| {
            chip(
                ("goal", goal),
                format!("{goal}"),
                self.goal == goal,
                cx.listener(move |s, _, _, cx| {
                    s.goal = goal;
                    s.save("goal", &goal.to_string());
                    s.plan_reminders(cx);
                    cx.notify();
                }),
            )
        }));
        let on = self.reminder.is_some();
        let reminders = div()
            .flex_none()
            .flex()
            .items_center()
            .gap(px(6.))
            .when(on, |s| s.child(self.list(1, 120.).mr(px(8.))))
            .children([false, true].map(|value| {
                chip(
                    ("reminder", usize::from(value)),
                    if value {
                        tr!("common.on")
                    } else {
                        tr!("common.off")
                    },
                    on == value,
                    cx.listener(move |s, _, _, cx| s.set_reminder(value, cx)),
                )
            }));
        let recordings = div()
            .flex_none()
            .flex()
            .gap(px(6.))
            .children([false, true].map(|all| {
                chip(
                    ("keep", usize::from(all)),
                    if all {
                        tr!("settings.keep_all")
                    } else {
                        tr!("settings.keep_few")
                    },
                    self.keep_all == all,
                    cx.listener(move |s, _, _, cx| {
                        s.keep_all = all;
                        s.save("keep_all", if all { "1" } else { "0" });
                        s.tidy(false);
                        cx.notify();
                    }),
                )
            }));
        let auto = self.auto_update;
        let updates = div()
            .flex_none()
            .flex()
            .items_center()
            .gap(px(6.))
            .child(match &self.update {
                Update::Unknown => note(""),
                Update::Checking => note(tr!("update.checking")),
                Update::Latest => note(tr!("update.latest")),
                Update::Failed => note(tr!("update.failed")).text_color(rgb(t().wrong)),
                Update::Available(release) => {
                    note(tr!("update.available", version = release.version))
                }
            })
            .child(
                self.text_button("check-now", tr!("settings.check_now"))
                    .on_click(cx.listener(|s, _, _, cx| s.look_for_update(cx))),
            )
            .children([false, true].map(|value| {
                chip(
                    ("auto-update", usize::from(value)),
                    if value {
                        tr!("common.on")
                    } else {
                        tr!("common.off")
                    },
                    auto == value,
                    cx.listener(move |s, _, _, cx| {
                        s.auto_update = value;
                        s.save("auto_update", if value { "1" } else { "0" });
                        cx.notify();
                    }),
                )
            }));
        let speeds = div().flex().gap(px(6.)).children(SPEEDS.map(|speed| {
            chip(
                ("speed", (speed * 100.) as usize),
                format!("{speed}×"),
                self.slow_speed == speed,
                cx.listener(move |s, _, _, cx| {
                    s.slow_speed = speed;
                    s.save("slow_speed", &speed.to_string());
                    cx.notify();
                }),
            )
        }));
        let content = div()
            .max_w(px(860.))
            .mx_auto()
            .flex()
            .flex_col()
            .child(heading(tr!("settings.appearance")).mb(px(10.)))
            .child(row(
                tr!("settings.language"),
                tr!("settings.language_hint"),
                self.language_choice(cx),
            ))
            .child(row(
                tr!("settings.theme"),
                tr!("settings.theme_hint"),
                appearance,
            ))
            .child(row(
                tr!("settings.english_font"),
                tr!("settings.english_font_hint"),
                self.font_list(0),
            ))
            .child(row(
                tr!("settings.cjk_font"),
                tr!("settings.cjk_font_hint"),
                self.font_list(1),
            ))
            .child(row(
                tr!("settings.phonetics"),
                tr!("settings.phonetics_hint"),
                symbols,
            ))
            .child(heading(tr!("settings.models")).mt(px(26.)).mb(px(10.)))
            .child(row(
                tr!("settings.scoring"),
                tr!("settings.scoring_hint"),
                self.model_control(0, self.can_score, cx),
            ))
            .when(self.by_hand == Some(0), |s| {
                s.child(self.instructions(0, cx))
            })
            .child(row(
                tr!("settings.listening"),
                tr!("settings.listening_hint"),
                self.model_control(1, self.can_listen, cx),
            ))
            .when(self.by_hand == Some(1), |s| {
                s.child(self.instructions(1, cx))
            })
            .child(row(
                tr!("settings.mirror"),
                tr!("settings.mirror_hint"),
                self.mirror_choice(cx),
            ))
            .child(heading(tr!("settings.practice")).mt(px(26.)).mb(px(10.)))
            .child(row(tr!("settings.goal"), tr!("settings.goal_hint"), goals))
            .when(reminder::AVAILABLE, |s| {
                let about = if self.reminder_denied {
                    tr!("settings.reminder_denied")
                } else {
                    tr!("settings.reminder_hint")
                };
                s.child(row(tr!("settings.reminder"), about, reminders))
            })
            .child(row(
                tr!("settings.microphone"),
                tr!("settings.microphone_hint"),
                div()
                    .flex_none()
                    .flex()
                    .flex_col()
                    .items_end()
                    .gap(px(10.))
                    .child(self.microphone_list())
                    .child(self.microphone_test(cx)),
            ))
            .child(row(
                tr!("settings.speed"),
                tr!("settings.speed_hint"),
                speeds,
            ))
            .child(heading(tr!("settings.data")).mt(px(26.)).mb(px(10.)))
            .child(row(
                tr!("settings.recordings"),
                tr!("settings.recordings_hint"),
                recordings,
            ))
            .child(row(
                tr!("settings.location"),
                tr!(
                    "settings.location_hint",
                    path = self.store.dir.display(),
                    size = megabytes(self.store.size())
                ),
                button(
                    "reveal",
                    tr!("settings.open_folder"),
                    cx.listener(|s, _, _, cx| cx.reveal_path(&s.store.dir)),
                ),
            ))
            .child(heading(tr!("settings.about")).mt(px(26.)).mb(px(10.)))
            .child(row(
                tr!("settings.version"),
                tr!("settings.version_hint", version = env!("CARGO_PKG_VERSION")),
                button("source", tr!("settings.source"), |_, _, cx| {
                    cx.open_url("https://github.com/xialeistudio/echoic")
                }),
            ))
            .child(row(
                tr!("settings.updates"),
                tr!("settings.updates_hint"),
                updates,
            ))
            .child(row(
                tr!("settings.guide"),
                tr!("settings.guide_hint"),
                button(
                    "guide",
                    tr!("settings.open"),
                    cx.listener(|s, _, _, cx| s.go(Page::Welcome, cx)),
                ),
            ))
            .child(row(
                tr!("settings.licences"),
                tr!("settings.licences_hint"),
                button(
                    "licences",
                    tr!("settings.view"),
                    cx.listener(|s, _, _, cx| s.open_licences(cx)),
                ),
            ));
        self.screen("settings", content)
    }

    pub(super) fn language_choice(&self, cx: &mut Context<Self>) -> Div {
        let chosen = self.store.setting("language").filter(|s| !s.is_empty());
        let system = chip(
            "system-language",
            tr!("settings.system"),
            chosen.is_none(),
            cx.listener(|s, _, window, cx| s.set_language(None, window, cx)),
        );
        div()
            .flex_none()
            .flex()
            .gap(px(6.))
            .child(system)
            .children(i18n::LANGS.map(|(_, code, name)| {
                chip(
                    code,
                    name,
                    chosen.as_deref() == Some(code),
                    cx.listener(move |s, _, window, cx| s.set_language(Some(code), window, cx)),
                )
            }))
    }

    pub(super) fn mirror_choice(&self, cx: &mut Context<Self>) -> Div {
        div()
            .flex_none()
            .flex()
            .gap(px(6.))
            .children([false, true].map(|value| {
                chip(
                    ("mirror", usize::from(value)),
                    if value {
                        tr!("settings.mirror_site")
                    } else {
                        tr!("settings.official")
                    },
                    self.mirror == value,
                    cx.listener(move |s, _, _, cx| {
                        s.mirror = value;
                        s.save("mirror", if value { "1" } else { "0" });
                        cx.notify();
                    }),
                )
            }))
    }

    /// Turn the daily reminder on or off. The first time, macOS asks the user for permission.
    fn set_reminder(&mut self, on: bool, cx: &mut Context<Self>) {
        self.reminder_denied = false;
        if !on {
            self.reminder = None;
            self.save("reminder", "");
            self.plan_reminders(cx);
            return cx.notify();
        }
        if self.reminder.is_some() {
            return;
        }
        let job = cx.background_spawn(async move { reminder::allow() });
        cx.spawn(async move |this, cx| {
            let allowed = job.await;
            let _ = this.update(cx, |this, cx| {
                this.reminder_denied = !allowed;
                if allowed {
                    this.reminder = Some(DEFAULT_TIME.into());
                    this.save("reminder", DEFAULT_TIME);
                    this.lists = None;
                    this.plan_reminders(cx);
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// The lists of microphones and of reminder times.
    pub(super) fn make_lists(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let plain = |value: String, title: String| Choice {
            value: value.into(),
            title: title.into(),
            font: false,
        };
        let found = sound::microphones();
        let system = if found.is_empty() {
            tr!("settings.microphone_none")
        } else {
            tr!("settings.microphone_system")
        };
        let mut microphones = vec![plain(String::new(), system.to_owned())];
        microphones.extend(found.into_iter().map(|(id, name)| plain(id, name)));
        let microphone = self.store.setting("microphone").unwrap_or_default();
        let time = self.reminder.clone().unwrap_or(DEFAULT_TIME.into());
        let times = reminder::times()
            .into_iter()
            .map(|t| plain(t.clone(), t))
            .collect();
        let lists = [(microphones, microphone), (times, time)].map(|(choices, chosen)| {
            let choices: Vec<Choice> = choices;
            let at = choices.iter().position(|c| c.value == chosen).unwrap_or(0);
            cx.new(|cx| {
                let at = IndexPath::default().row(at);
                SelectState::new(SearchableVec::new(choices), Some(at), window, cx)
            })
        });
        for (which, list) in lists.iter().enumerate() {
            cx.subscribe(list, move |s, _, event: &SelectEvent<Choices>, cx| {
                let SelectEvent::Confirm(Some(value)) = event else {
                    return;
                };
                if which == 0 {
                    s.save("microphone", value);
                    sound::choose_microphone(value);
                    // A running test belongs to the microphone before.
                    s.mic_test = None;
                    s.mic_peak = None;
                    s.mic_error = None;
                } else {
                    s.save("reminder", value);
                    s.reminder = Some(value.to_string());
                    s.plan_reminders(cx);
                }
                cx.notify();
            })
            .detach();
        }
        self.lists = Some(lists);
    }

    fn list(&self, which: usize, width: f32) -> Div {
        let list = self.lists.as_ref().map(|l| &l[which]);
        let label = [tr!("settings.microphone"), tr!("settings.time")][which];
        div().w(px(width)).flex_none().children(list.map(|state| {
            Select::new(state)
                .menu_width(px(width))
                .accessibility_label(label)
        }))
    }

    pub(super) fn microphone_list(&self) -> Div {
        self.list(0, 280.)
    }

    pub(super) fn save(&mut self, key: &str, value: &str) {
        if let Err(e) = self.store.set_setting(key, value) {
            self.notice = Some(tr!("notice.setting_failed", why = format!("{e:#}")).into());
        }
    }

    /// List the computer's fonts. Opening them all takes a moment, so it happens in the background.
    pub(super) fn read_fonts(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let entity = cx.entity();
        let list = |which: usize,
                    families: Vec<SharedString>,
                    window: &mut Window,
                    cx: &mut Context<Self>| {
            let (default, chosen) = if which == 0 {
                (look::DEFAULT_ENGLISH, look::english_family())
            } else {
                (look::default_cjk(), look::cjk_family())
            };
            let choices = font_choices(default, families);
            let at = choices.iter().position(|f| f.value == chosen);
            cx.new(|cx| {
                SelectState::new(
                    SearchableVec::new(choices),
                    at.map(|row| IndexPath::default().row(row)),
                    window,
                    cx,
                )
                .searchable(true)
            })
        };
        // Until then the lists hold just what is in use.
        let fonts = [0, 1].map(|which| {
            let now = if which == 0 {
                look::english_family()
            } else {
                look::cjk_family()
            };
            list(which, vec![now], window, cx)
        });
        for (which, state) in fonts.iter().enumerate() {
            cx.subscribe_in(
                state,
                window,
                move |s, _, event: &SelectEvent<Choices>, window, cx| {
                    let SelectEvent::Confirm(Some(family)) = event else {
                        return;
                    };
                    let key = ["english_font", look::cjk_setting()][which];
                    s.save(key, family);
                    let mut names = [look::english_family(), look::cjk_family()];
                    names[which] = family.clone();
                    look::set_fonts(&names[0], &names[1]);
                    look::apply(s.appearance, window.appearance(), cx);
                    cx.notify();
                },
            )
            .detach();
        }
        self.fonts = Some(fonts);

        let text = cx.text_system().clone();
        let job = cx.background_spawn(async move { look::installed_fonts(&text) });
        cx.spawn_in(window, async move |_, cx| {
            let lists = job.await;
            let _ = entity.update_in(cx, |this, window, cx| {
                let Some(fonts) = &this.fonts else { return };
                let defaults = [look::DEFAULT_ENGLISH, look::default_cjk()];
                let chosen = [look::english_family(), look::cjk_family()];
                for (i, families) in lists.into_iter().enumerate() {
                    fonts[i].update(cx, |state, cx| {
                        let choices = font_choices(defaults[i], families);
                        state.set_items(SearchableVec::new(choices), window, cx);
                        state.set_selected_value(&chosen[i], window, cx);
                    });
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn font_list(&self, which: usize) -> Div {
        let list: Option<&Entity<SelectState<Choices>>> = self.fonts.as_ref().map(|f| &f[which]);
        div().w(px(280.)).flex_none().children(list.map(|state| {
            Select::new(state)
                .menu_width(px(280.))
                .search_placeholder(tr!("settings.font_search"))
                .placeholder(tr!("settings.font_choose"))
                .accessibility_label(if which == 0 {
                    tr!("settings.english_font")
                } else {
                    tr!("settings.cjk_font")
                })
                .empty(|_, _| note(tr!("settings.font_none")).p(px(14.)))
        }))
    }

    pub(super) fn model_control(&self, which: usize, ready: bool, cx: &mut Context<Self>) -> Div {
        let size: u64 = Self::model_files(which).iter().map(|f| f.size).sum();
        let start = |label: String| {
            button(
                ("download", which),
                label,
                cx.listener(move |s, _, _, cx| s.download_model(which, cx)),
            )
        };
        let open = self.by_hand == Some(which);
        let by_hand = self
            .text_button(
                ("by-hand", which),
                if open {
                    tr!("model.hide")
                } else {
                    tr!("model.by_hand")
                },
            )
            .on_click(cx.listener(move |s, _, _, cx| {
                s.by_hand = if open { None } else { Some(which) };
                cx.notify();
            }));
        let control = div().flex_none().flex().items_center().gap(px(14.));
        match &self.downloads[which] {
            Some(ModelDownload::Running(progress)) => {
                let progress = progress.clone();
                let done = progress.fraction();
                control
                    .child(div().w(px(150.)).child(meter(done, t().accent)))
                    .child(note(format!("{:.0}%", done * 100.)).w(px(40.)))
                    .child(button(
                        ("cancel", which),
                        tr!("common.cancel"),
                        move |_, _, _| {
                            progress
                                .cancelled
                                .store(true, std::sync::atomic::Ordering::Relaxed)
                        },
                    ))
            }
            Some(ModelDownload::Checking) => control.child(note(tr!("model.checking"))),
            Some(ModelDownload::Failed(why)) => control
                .child(note(why.clone()).max_w(px(260.)).text_color(rgb(t().wrong)))
                .child(by_hand)
                .when(!ready, |s| s.child(start(tr!("model.again").into()))),
            None if ready => control
                .child(glyph(Glyph::Check, 18., c(t().accent)))
                .child(note(tr!("model.installed", size = megabytes(size))))
                .child(by_hand),
            None => control
                .child(by_hand)
                .child(start(tr!("model.download", size = megabytes(size)))),
        }
    }

    /// How to install a model without the app's own download.
    pub(super) fn instructions(&self, which: usize, cx: &mut Context<Self>) -> Div {
        let mirror = self.mirror;
        let step = |text: &'static str| div().text_size(px(15.)).font_weight(BOLD).child(text);
        let files = Self::model_files(which)
            .iter()
            .enumerate()
            .map(|(i, file)| {
                let link = Engine::link(file, mirror);
                let copied = link.clone();
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .child(div().flex_1().min_w_0().truncate().child(file.name))
                    .child(note(megabytes(file.size)).mr(px(6.)))
                    .child(
                        self.text_button(("copy-link", which * 8 + i), tr!("model.copy_link"))
                            .on_click(move |_, _, cx| {
                                cx.write_to_clipboard(ClipboardItem::new_string(copied.clone()))
                            }),
                    )
                    .child(
                        self.text_button(("open-link", which * 8 + i), tr!("model.open_link"))
                            .on_click(move |_, _, cx| cx.open_url(&link)),
                    )
            });
        div()
            .mb(px(16.))
            .p(px(18.))
            .rounded(px(10.))
            .bg(rgb(t().hover))
            .flex()
            .flex_col()
            .gap(px(8.))
            .child(step(tr!("model.step1")))
            .children(files)
            .child(step(tr!("model.step2")).mt(px(8.)))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(10.))
                    .child(note(tr!("model.step2_hint")).flex_1().min_w_0())
                    .child(button(
                        ("models-folder", which),
                        tr!("model.folder"),
                        cx.listener(|s, _, _, cx| cx.open_with_system(&s.store.path("models"))),
                    ))
                    .child(primary(
                        ("pick-model", which),
                        tr!("model.pick"),
                        cx.listener(move |s, _, _, cx| s.pick_model(which, cx)),
                    )),
            )
    }
}

/// The default first, then the rest by name.
fn font_choices(default: &'static str, families: Vec<SharedString>) -> Vec<Choice> {
    let mut choices = vec![Choice {
        value: default.into(),
        title: tr!("common.default", name = default).into(),
        font: true,
    }];
    choices.extend(
        families
            .into_iter()
            .filter(|f| f != default)
            .map(|family| Choice {
                title: family.clone(),
                value: family,
                font: true,
            }),
    );
    choices
}
