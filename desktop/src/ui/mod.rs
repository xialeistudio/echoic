//! The window: a title bar with four pages, and the practice page behind them.

mod drill;
mod edit;
mod flame;
mod gallery_page;
mod home;
mod lessons;
mod licences;
pub mod look;
mod menu;
mod microphone;
mod practice;
mod settings;
pub mod style;
mod welcome;

use std::{
    borrow::Cow,
    collections::HashMap,
    path::PathBuf,
    sync::{Arc, Mutex},
    time::Duration,
};

use anyhow::{Context as _, Result};
use chrono::{Local, NaiveDate};
use gpui::{
    AnyElement, App, Context, Entity, FocusHandle, IntoElement, KeyBinding, Render, SharedString,
    Window, WindowControlArea, actions, div, prelude::*, px, rgb,
};
use gpui_component::{
    input::{InputEvent, InputState},
    select::SelectState,
};

use look::Appearance;
pub use practice::{Phase, Practice};
use style::*;

use crate::{
    asr, audio,
    engine::{Engine, LISTENING, ModelFile, SCORING},
    gallery::{self, Episode, Source},
    i18n,
    lexicon::Lexicon,
    net::{self, Progress},
    phonetics, reminder,
    score::WordScore,
    sound,
    store::{LOCAL, Lesson, Stats, Store},
    tr,
    update::{self, Release},
};

actions!(
    echoic,
    [
        PlayOriginal,
        MainKey,
        PlayMine,
        ToggleSlow,
        ToggleLoop,
        Previous,
        Next,
        Leave
    ]
);

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Page {
    Home,
    Lessons,
    Gallery,
    Settings,
    Practice,
    /// Shown at the first start.
    Welcome,
    Licences,
}

/// The search for a newer version.
pub enum Update {
    Unknown,
    Checking,
    Latest,
    Failed,
    Available(Release),
}

/// What an import is doing right now.
#[derive(Clone, PartialEq)]
pub enum Stage {
    Waiting,
    Downloading,
    Converting,
    Listening,
    /// Trimming music and silence off the sentences.
    Cutting,
    Failed(String),
}

pub struct Import {
    id: u64,
    pub title: String,
    /// The lesson that is being cut into sentences, once it exists.
    lesson: Option<i64>,
    url: Option<String>,
    progress: Arc<Progress>,
    stage: Arc<Mutex<Stage>>,
}

impl Import {
    pub fn stage(&self) -> Stage {
        self.stage.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    fn describe(&self) -> String {
        let percent = (self.progress.fraction() * 100.) as u32;
        match self.stage() {
            Stage::Waiting => tr!("stage.waiting").into(),
            Stage::Downloading => tr!("stage.downloading", n = percent),
            Stage::Converting => tr!("stage.converting").into(),
            Stage::Listening => tr!("stage.listening", n = percent),
            Stage::Cutting => tr!("stage.cutting").into(),
            Stage::Failed(why) => why,
        }
    }
}

pub enum ModelDownload {
    Running(Arc<Progress>),
    /// Copying or checking files installed by hand.
    Checking,
    Failed(String),
}

pub enum Feed {
    Unloaded,
    Loading,
    Ready(Arc<Vec<Episode>>),
    Failed(String),
}

pub struct Shell {
    pub store: Store,
    pub engine: Engine,
    lexicon: Lexicon,
    pub page: Page,
    pub lessons: Vec<Lesson>,
    pub stats: Stats,
    pub practice: Option<Practice>,
    pub can_score: bool,
    pub can_listen: bool,
    pub slow_speed: f64,
    mirror: bool,
    pub appearance: Appearance,
    /// Drop-down lists for the English and the other font, once the fonts have been read.
    fonts: Option<[Entity<SelectState<settings::Choices>>; 2]>,
    /// Drop-down lists for the microphone and the time of the reminder.
    lists: Option<[Entity<SelectState<settings::Choices>>; 2]>,
    /// The model whose instructions for installing by hand are open.
    pub by_hand: Option<usize>,
    /// Recordings per day.
    pub goal: usize,
    /// When to remind, such as "20:00", if at all.
    reminder: Option<String>,
    reminder_denied: bool,
    /// Keep every recording instead of the last few.
    keep_all: bool,
    mic_test: Option<microphone::MicTest>,
    /// The loudest moment of the test.
    mic_peak: Option<f32>,
    mic_error: Option<String>,
    pub editing: Option<edit::Edit>,
    pub update: Update,
    auto_update: bool,
    /// The entry of the licences page whose text is open.
    pub licence: Option<usize>,
    licence_search: Entity<InputState>,
    /// The day the statistics belong to.
    day: NaiveDate,
    timings: HashMap<(i64, usize), Vec<(f64, f64)>>,
    pub imports: Vec<Import>,
    next_import: u64,
    /// Scoring model first, listening model second.
    downloads: [Option<ModelDownload>; 2],
    pub feed: Feed,
    level: Option<usize>,
    source: Option<Source>,
    search: Entity<InputState>,
    renaming: Option<(i64, Entity<InputState>)>,
    deleting: Option<i64>,
    notice: Option<SharedString>,
    focus: FocusHandle,
    /// The page has changed, so whatever had the keyboard is gone.
    refocus: bool,
    watching: bool,
}

/// Fonts, key bindings and input fields. Call once at start.
pub fn init(cx: &mut App) -> Result<()> {
    gpui_component::init(cx);
    look::read_motion(cx);
    cx.text_system().add_fonts(vec![
        Cow::Borrowed(include_bytes!("../../assets/fonts/CharisSIL-Regular.ttf").as_slice()),
        Cow::Borrowed(include_bytes!("../../assets/fonts/CharisSIL-Bold.ttf").as_slice()),
    ])?;
    let on = Some("Practice");
    cx.bind_keys([
        KeyBinding::new("space", PlayOriginal, on),
        KeyBinding::new("enter", MainKey, on),
        KeyBinding::new("m", PlayMine, on),
        KeyBinding::new("s", ToggleSlow, on),
        KeyBinding::new("l", ToggleLoop, on),
        KeyBinding::new("left", Previous, on),
        KeyBinding::new("right", Next, on),
        KeyBinding::new("escape", Leave, on),
        KeyBinding::new("escape", Leave, Some("Editing")),
    ]);
    menu::init(cx);
    Ok(())
}

/// Minimise, maximise and close, which Windows leaves to an app that draws its own title bar.
/// Windows itself acts on them, so they need no click handlers.
fn window_controls(maximized: bool) -> gpui::Div {
    let (size, size_name) = if maximized {
        (Glyph::Restore, tr!("window.restore"))
    } else {
        (Glyph::Maximize, tr!("window.maximize"))
    };
    let buttons = [
        (
            Glyph::Minimize,
            tr!("window.minimize"),
            WindowControlArea::Min,
        ),
        (size, size_name, WindowControlArea::Max),
        (Glyph::Close, tr!("window.close"), WindowControlArea::Close),
    ];
    div()
        .flex_none()
        .h_full()
        .flex()
        .children(buttons.map(|(icon, name, area)| {
            let hover = if area == WindowControlArea::Close {
                0xe81123
            } else {
                t().hover_body
            };
            div()
                .id(name)
                .occlude()
                .window_control_area(area)
                .role(gpui::Role::Button)
                .aria_label(name)
                .w(px(46.))
                .h_full()
                .flex()
                .items_center()
                .justify_center()
                .hover(move |s| s.bg(rgb(hover)))
                .child(glyph(icon, 12., c(t().ink)))
        }))
}

impl Shell {
    pub fn new(store: Store, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let engine = Engine::new(store.path("models"));
        i18n::set(store.setting("language").as_deref());
        gpui_component::set_locale(i18n::code());
        let search = cx.new(|cx| InputState::new(window, cx).placeholder(tr!("gallery.search")));
        let licence_search =
            cx.new(|cx| InputState::new(window, cx).placeholder(tr!("licences.search")));
        for input in [&search, &licence_search] {
            cx.subscribe(input, |_, _, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Change) {
                    cx.notify();
                }
            })
            .detach();
        }
        phonetics::choose(store.setting("phonetics").as_deref());
        sound::choose_microphone(&store.setting("microphone").unwrap_or_default());
        let focus = cx.focus_handle();
        focus.focus(window, cx);
        let mut shell = Self {
            can_score: engine.has(&SCORING),
            can_listen: engine.has(&LISTENING),
            slow_speed: store
                .setting("slow_speed")
                .and_then(|s| s.parse().ok())
                .unwrap_or(0.75),
            mirror: store.setting("mirror").as_deref() == Some("1"),
            appearance: Appearance::from_key(store.setting("appearance").as_deref()),
            fonts: None,
            lists: None,
            goal: store
                .setting("goal")
                .and_then(|s| s.parse().ok())
                .unwrap_or(10),
            reminder: store.setting("reminder").filter(|s| !s.is_empty()),
            reminder_denied: false,
            keep_all: store.setting("keep_all").as_deref() == Some("1"),
            mic_test: None,
            mic_peak: None,
            mic_error: None,
            editing: None,
            update: Update::Unknown,
            auto_update: store.setting("auto_update").as_deref() != Some("0"),
            licence: None,
            licence_search,
            day: Local::now().date_naive(),
            by_hand: None,
            engine,
            store,
            lexicon: Lexicon::bundled(),
            page: Page::Home,
            lessons: Vec::new(),
            stats: Stats::default(),
            practice: None,
            timings: HashMap::new(),
            imports: Vec::new(),
            next_import: 0,
            downloads: [None, None],
            feed: Feed::Unloaded,
            level: None,
            source: None,
            search,
            renaming: None,
            deleting: None,
            notice: None,
            focus,
            refocus: false,
            watching: false,
        };
        shell.use_fonts();
        look::apply(shell.appearance, window.appearance(), cx);
        cx.observe_window_appearance(window, |shell, window, cx| {
            look::apply(shell.appearance, window.appearance(), cx);
        })
        .detach();
        cx.observe_window_activation(window, |shell, window, cx| {
            if window.is_window_active() {
                look::read_motion(cx);
                // Files may have been put in the models folder in the meantime.
                shell.find_models(cx);
                if shell.day != Local::now().date_naive() {
                    shell.reload();
                    shell.plan_reminders(cx);
                }
            }
            cx.notify();
        })
        .detach();
        shell.reload();
        menu::show(cx);
        Self::listen_to_menus(cx);
        let new = shell.lessons.is_empty() && shell.stats.total.count == 0;
        if new && shell.store.setting("welcomed").is_none() {
            shell.page = Page::Welcome;
        }
        // Give the scoring model's memory back after a few idle minutes.
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_secs(30))
                    .await;
                if this.update(cx, |s, _| s.engine.unload_if_idle()).is_err() {
                    break;
                }
            }
        })
        .detach();
        shell
    }

    /// What the app does by itself after it has started.
    pub fn start(&mut self, cx: &mut Context<Self>) {
        self.tidy(false);
        self.plan_reminders(cx);
        let today = Local::now().date_naive().to_string();
        if self.auto_update && self.store.setting("update_checked").as_ref() != Some(&today) {
            self.save("update_checked", &today);
            self.look_for_update(cx);
        }
    }

    /// Use the fonts chosen for the current language.
    fn use_fonts(&self) {
        let font = |key| self.store.setting(key).unwrap_or_default();
        look::set_fonts(&font("english_font"), &font(look::cjk_setting()));
    }

    /// Change the language of the interface; `None` follows the system.
    pub fn set_language(
        &mut self,
        code: Option<&str>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.save("language", code.unwrap_or(""));
        i18n::set(code);
        gpui_component::set_locale(i18n::code());
        self.use_fonts();
        look::apply(self.appearance, window.appearance(), cx);
        // Their contents depend on the language.
        self.fonts = None;
        self.lists = None;
        self.mic_error = None;
        for (input, text) in [
            (&self.search, tr!("gallery.search")),
            (&self.licence_search, tr!("licences.search")),
        ] {
            input.update(cx, |input, cx| input.set_placeholder(text, window, cx));
        }
        menu::show(cx);
        self.plan_reminders(cx);
        cx.notify();
    }

    /// Delete recordings that are no longer of use. `gone` also when the user keeps them all, for
    /// lessons that have just been deleted.
    fn tidy(&mut self, gone: bool) {
        let result = match (self.keep_all, gone) {
            (false, _) => self.store.tidy(),
            (true, true) => self.store.tidy_deleted(),
            (true, false) => return,
        };
        if let Err(e) = result {
            eprintln!("cannot tidy recordings: {e:#}");
        }
    }

    /// Bring the system's list of reminders up to date.
    fn plan_reminders(&self, cx: &mut Context<Self>) {
        let at = self.reminder.as_deref().and_then(reminder::clock);
        let met = self.stats.today.count >= self.goal;
        let body = tr!("reminder.body");
        cx.background_spawn(async move { reminder::schedule(at, met, "Echoic", body) })
            .detach();
    }

    pub fn look_for_update(&mut self, cx: &mut Context<Self>) {
        self.update = Update::Checking;
        cx.notify();
        let job = cx.background_spawn(async move { update::check() });
        cx.spawn(async move |this, cx| {
            let result = job.await;
            let _ = this.update(cx, |this, cx| {
                this.update = match result {
                    Ok(Some(release)) => Update::Available(release),
                    Ok(None) => Update::Latest,
                    Err(e) => {
                        eprintln!("cannot check for updates: {e:#}");
                        Update::Failed
                    }
                };
                // Asked for in the menu, where the answer has no other place to show.
                if this.notice.as_deref() == Some(tr!("update.checking")) {
                    this.notice = Some(match &this.update {
                        Update::Available(r) => tr!("update.available", version = r.version).into(),
                        Update::Latest => tr!("update.latest").into(),
                        _ => tr!("update.failed").into(),
                    });
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Read lessons and statistics again.
    pub fn reload(&mut self) {
        self.day = Local::now().date_naive();
        match self.store.lessons() {
            Ok(lessons) => self.lessons = lessons,
            Err(e) => {
                self.notice = Some(tr!("notice.lessons_unreadable", why = format!("{e:#}")).into())
            }
        }
        match self.store.stats(self.day) {
            Ok(stats) => self.stats = stats,
            Err(e) => {
                self.notice = Some(tr!("notice.stats_unreadable", why = format!("{e:#}")).into())
            }
        }
    }

    pub fn go(&mut self, page: Page, cx: &mut Context<Self>) {
        if page != Page::Practice {
            self.practice = None;
        }
        if self.page == Page::Welcome {
            self.save("welcomed", "1");
        }
        self.page = page;
        self.refocus = true;
        self.editing = None;
        self.mic_test = None;
        self.mic_peak = None;
        self.mic_error = None;
        self.deleting = None;
        self.renaming = None;
        self.notice = None;
        self.reload();
        if matches!(page, Page::Settings | Page::Welcome) {
            // Microphones may have been plugged in since.
            self.lists = None;
            self.find_models(cx);
        }
        if page == Page::Gallery && matches!(self.feed, Feed::Unloaded) {
            self.load_feed(false, cx);
        }
        cx.notify();
    }

    /// Phonetic spelling of a word, empty when the dictionary does not have it.
    pub fn phones(&self, word: &str) -> String {
        self.lexicon
            .word(word.trim_matches(|c: char| !c.is_alphanumeric()))
            .into_iter()
            .next()
            .map(|sounds| {
                let labels: Vec<&str> = sounds.iter().map(|s| s.label.as_str()).collect();
                phonetics::word(&labels, phonetics::stress(&sounds)).0
            })
            .unwrap_or_default()
    }

    /// The same for the pronunciation that was scored, with the place of each sound in it.
    pub fn scored_phones(&self, word: &WordScore) -> (String, Vec<std::ops::Range<usize>>) {
        let labels: Vec<&str> = word.sounds.iter().map(|s| s.sound.as_str()).collect();
        let stress = self
            .lexicon
            .word(word.text.trim_matches(|c: char| !c.is_alphanumeric()))
            .iter()
            .find(|sounds| {
                sounds
                    .iter()
                    .map(|s| s.label.as_str())
                    .eq(labels.iter().copied())
            })
            .and_then(|sounds| phonetics::stress(sounds));
        phonetics::word(&labels, stress)
    }

    pub fn load_feed(&mut self, refresh: bool, cx: &mut Context<Self>) {
        self.feed = Feed::Loading;
        cx.notify();
        let cache = self.store.path("gallery.json");
        let job = cx.background_spawn(async move { gallery::load(&cache, refresh) });
        cx.spawn(async move |this, cx| {
            let result = job.await;
            let _ = this.update(cx, |this, cx| {
                this.feed = match result {
                    Ok(episodes) => Feed::Ready(Arc::new(episodes)),
                    Err(e) => Feed::Failed(format!("{e:#}")),
                };
                cx.notify();
            });
        })
        .detach();
    }

    pub fn choose_files(&mut self, cx: &mut Context<Self>) {
        let picked = cx.prompt_for_paths(gpui::PathPromptOptions {
            files: true,
            directories: false,
            multiple: true,
            prompt: Some(tr!("import.pick").into()),
        });
        cx.spawn(async move |this, cx| {
            if let Ok(Ok(Some(paths))) = picked.await {
                let _ = this.update(cx, |this, cx| {
                    for path in paths {
                        this.import_file(path, cx);
                    }
                });
            }
        })
        .detach();
    }

    pub fn import_file(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        let title = path.file_stem().map_or(tr!("import.untitled").into(), |s| {
            s.to_string_lossy().into_owned()
        });
        self.import(title, LOCAL.into(), None, Some(path), cx);
        self.page = Page::Lessons;
    }

    pub fn import_episode(&mut self, episode: &Episode, cx: &mut Context<Self>) {
        let origin = format!("{} {}", episode.source.label(), episode.program);
        self.import(
            episode.title.clone(),
            origin,
            Some(episode.url.clone()),
            None,
            cx,
        );
    }

    /// Fetch or read a recording, store it, and cut it into sentences.
    fn import(
        &mut self,
        title: String,
        origin: String,
        url: Option<String>,
        file: Option<PathBuf>,
        cx: &mut Context<Self>,
    ) {
        if !self.can_listen {
            self.page = Page::Settings;
            self.notice = Some(tr!("notice.import_needs_model").into());
            cx.notify();
            return;
        }
        // A failed attempt at the same episode is replaced by this one.
        self.imports
            .retain(|i| url.is_none() || i.url != url || !matches!(i.stage(), Stage::Failed(_)));
        let (id, progress, stage) = self.track(title.clone(), None, url.clone());
        let name = format!("lessons/{}-{id}.wav", Local::now().timestamp_micros());
        let dest = self.store.path(&name);
        let temporary = self.store.path(&format!("lessons/{id}.download"));
        let source = url.clone();
        let job = cx.background_spawn(async move {
            let set = |s| *stage.lock().unwrap_or_else(|e| e.into_inner()) = s;
            let path = match (&source, file) {
                (Some(url), _) => {
                    set(Stage::Downloading);
                    let _ = std::fs::remove_file(&temporary);
                    net::download(url, &temporary, None, &progress)?;
                    temporary.clone()
                }
                (None, Some(file)) => file,
                (None, None) => anyhow::bail!("{}", tr!("import.nothing")),
            };
            set(Stage::Converting);
            let result = audio::import(&path, &dest);
            if source.is_some() {
                let _ = std::fs::remove_file(&temporary);
            }
            if result.is_err() {
                let _ = std::fs::remove_file(&dest);
            }
            result
        });
        cx.spawn(async move |this, cx| {
            let result = job.await;
            let _ = this.update(cx, |this, cx| {
                let added = result.and_then(|seconds| {
                    this.store
                        .add_lesson(&title, &origin, url.as_deref(), &name, seconds)
                        .context(tr!("import.save_failed"))
                });
                match added {
                    Ok(lesson) => {
                        this.imports.retain(|i| i.id != id);
                        this.reload();
                        this.cut(lesson, cx);
                    }
                    Err(e) => this.fail_import(id, format!("{e:#}")),
                }
                cx.notify();
            });
        })
        .detach();
        self.watch(cx);
    }

    /// Cut a stored lesson into sentences.
    pub fn cut(&mut self, lesson: i64, cx: &mut Context<Self>) {
        if !self.can_listen {
            self.go(Page::Settings, cx);
            self.notice = Some(tr!("notice.cut_needs_model").into());
            return;
        }
        let Some(found) = self.lessons.iter().find(|l| l.id == lesson) else {
            return;
        };
        self.imports.retain(|i| i.lesson != Some(lesson));
        let path = self.store.path(&found.audio);
        let (id, progress, stage) =
            self.track(found.title.clone(), Some(lesson), found.url.clone());
        let model = self.engine.listening_model();
        let (engine, can_score) = (self.engine.clone(), self.can_score);
        let job = cx.background_spawn(async move {
            // One at a time: this uses four processor cores.
            static TURN: Mutex<()> = Mutex::new(());
            let _turn = TURN.lock().unwrap_or_else(|e| e.into_inner());
            *stage.lock().unwrap_or_else(|e| e.into_inner()) = Stage::Listening;
            let lesson = audio::read_clip(&path, 0., f64::MAX)?;
            let samples = audio::resample(&lesson, audio::LESSON_RATE, audio::MODEL_RATE);
            let mut sentences = asr::transcribe(&model, &samples, move |percent| {
                use std::sync::atomic::Ordering::Relaxed;
                progress.total.store(100, Relaxed);
                progress.done.store(percent.max(0) as u64, Relaxed);
            })?;
            anyhow::ensure!(!sentences.is_empty(), "{}", tr!("import.no_english"));
            if can_score {
                *stage.lock().unwrap_or_else(|e| e.into_inner()) = Stage::Cutting;
                engine.tighten(&lesson, &mut sentences);
            }
            Ok(sentences)
        });
        cx.spawn(async move |this, cx| {
            let result: Result<Vec<asr::Sentence>> = job.await;
            let _ = this.update(cx, |this, cx| {
                match result.and_then(|s| this.store.set_sentences(lesson, &s)) {
                    Ok(()) => this.imports.retain(|i| i.id != id),
                    Err(e) => this.fail_import(id, format!("{e:#}")),
                }
                this.reload();
                cx.notify();
            });
        })
        .detach();
        self.watch(cx);
    }

    fn track(
        &mut self,
        title: String,
        lesson: Option<i64>,
        url: Option<String>,
    ) -> (u64, Arc<Progress>, Arc<Mutex<Stage>>) {
        self.next_import += 1;
        let import = Import {
            id: self.next_import,
            title,
            lesson,
            url,
            progress: Arc::default(),
            stage: Arc::new(Mutex::new(Stage::Waiting)),
        };
        let handles = (import.id, import.progress.clone(), import.stage.clone());
        self.imports.insert(0, import);
        handles
    }

    fn fail_import(&mut self, id: u64, why: String) {
        if let Some(import) = self.imports.iter().find(|i| i.id == id) {
            *import.stage.lock().unwrap_or_else(|e| e.into_inner()) = Stage::Failed(why);
        }
    }

    pub fn download_model(&mut self, which: usize, cx: &mut Context<Self>) {
        let progress = Arc::new(Progress::default());
        self.downloads[which] = Some(ModelDownload::Running(progress.clone()));
        let (engine, mirror) = (self.engine.clone(), self.mirror);
        let files = Self::model_files(which);
        let job = cx.background_spawn(async move { engine.download(files, mirror, &progress) });
        cx.spawn(async move |this, cx| {
            let result = job.await;
            let _ = this.update(cx, |this, cx| {
                this.downloads[which] = result
                    .err()
                    .map(|e| ModelDownload::Failed(format!("{e:#}")));
                this.can_score = this.engine.has(&SCORING);
                this.can_listen = this.engine.has(&LISTENING);
                cx.notify();
            });
        })
        .detach();
        self.watch(cx);
    }

    /// Notice models that were put in place, or removed, outside the app.
    fn find_models(&mut self, cx: &mut Context<Self>) {
        for which in 0..2 {
            let known = [self.can_score, self.can_listen][which];
            let there = self.engine.has(Self::model_files(which));
            let working = matches!(
                self.downloads[which],
                Some(ModelDownload::Running(_) | ModelDownload::Checking)
            );
            if working || known == there {
                continue;
            }
            if there {
                self.check_models(which, Vec::new(), cx);
            } else {
                self.set_ready(which, false);
            }
        }
    }

    fn set_ready(&mut self, which: usize, ready: bool) {
        *[&mut self.can_score, &mut self.can_listen][which] = ready;
    }

    /// Install files the user picked, or with none picked check those in the folder.
    fn check_models(&mut self, which: usize, picked: Vec<PathBuf>, cx: &mut Context<Self>) {
        self.downloads[which] = Some(ModelDownload::Checking);
        cx.notify();
        let engine = self.engine.clone();
        let files = Self::model_files(which);
        let job = cx.background_spawn(async move {
            if picked.is_empty() {
                engine.verify(files)?;
            } else {
                engine.install(files, &picked)?;
            }
            Ok(files
                .iter()
                .filter(|f| !engine.has(std::slice::from_ref(f)))
                .map(|f| f.name)
                .collect::<Vec<_>>())
        });
        cx.spawn(async move |this, cx| {
            let result: Result<Vec<&str>> = job.await;
            let _ = this.update(cx, |this, cx| {
                this.downloads[which] = match &result {
                    Ok(missing) if missing.is_empty() => None,
                    Ok(missing) => Some(ModelDownload::Failed(tr!(
                        "model.missing",
                        names = missing.join(tr!("common.comma"))
                    ))),
                    Err(e) => Some(ModelDownload::Failed(format!("{e:#}"))),
                };
                if matches!(&result, Ok(missing) if missing.is_empty()) {
                    this.set_ready(which, true);
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn pick_model(&mut self, which: usize, cx: &mut Context<Self>) {
        let picked = cx.prompt_for_paths(gpui::PathPromptOptions {
            files: true,
            directories: false,
            multiple: true,
            prompt: Some(tr!("model.install").into()),
        });
        cx.spawn(async move |this, cx| {
            if let Ok(Ok(Some(paths))) = picked.await {
                let _ = this.update(cx, |this, cx| this.check_models(which, paths, cx));
            }
        })
        .detach();
    }

    fn model_files(which: usize) -> &'static [ModelFile] {
        if which == 0 { &SCORING } else { &LISTENING }
    }

    /// Redraw a few times a second while a download or an import is running.
    fn watch(&mut self, cx: &mut Context<Self>) {
        cx.notify();
        if std::mem::replace(&mut self.watching, true) {
            return;
        }
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(250))
                    .await;
                let going = this.update(cx, |this, cx| {
                    cx.notify();
                    this.watching = this
                        .imports
                        .iter()
                        .any(|i| !matches!(i.stage(), Stage::Failed(_)))
                        || this
                            .downloads
                            .iter()
                            .any(|d| matches!(d, Some(ModelDownload::Running(_))));
                    this.watching
                });
                if !matches!(going, Ok(true)) {
                    break;
                }
            }
        })
        .detach();
    }

    fn title_bar(&self, window: &Window, cx: &mut Context<Self>) -> impl IntoElement {
        // Pages that lead back to where they were opened from.
        let back = match self.page {
            Page::Practice => Some(self.way_out()),
            Page::Licences if self.licence.is_some() => Some(Page::Licences),
            Page::Licences => Some(Page::Settings),
            _ => None,
        };
        let left = if cfg!(target_os = "macos") { 88. } else { 14. };
        let bar = div()
            .id("title-bar")
            .window_control_area(WindowControlArea::Drag)
            .flex_none()
            .h(px(44.))
            .pl(px(left))
            // Windows wants its buttons in the very corner.
            .pr(px(if cfg!(windows) { 0. } else { 14. }))
            .flex()
            .items_center()
            .gap(px(4.))
            .on_click(|event, window, _| {
                if event.click_count() == 2 {
                    window.titlebar_double_click();
                }
            });
        let controls = cfg!(windows).then(|| window_controls(window.is_maximized()));
        if self.page == Page::Welcome {
            return bar.child(div().flex_1()).children(controls);
        }
        if let Some(back) = back {
            let name = match back {
                Page::Home => tr!("nav.home"),
                Page::Lessons => tr!("nav.lessons"),
                Page::Licences => tr!("settings.licences"),
                _ => tr!("nav.settings"),
            };
            let back = div()
                .id("back")
                .occlude()
                .role(gpui::Role::Button)
                .aria_label(name)
                .h(px(30.))
                .pl(px(6.))
                .pr(px(12.))
                .rounded_full()
                .flex()
                .items_center()
                .gap(px(4.))
                .text_size(px(14.))
                .cursor_pointer()
                .hover(|s| s.bg(rgb(t().hover_body)))
                .on_click(cx.listener(move |s, _, _, cx| {
                    if back == Page::Licences {
                        s.open_licences(cx);
                    } else {
                        s.go(back, cx);
                    }
                }))
                .child(glyph(Glyph::Back, 16., c(t().ink)))
                .child(name);
            return bar.child(back).child(div().flex_1()).children(controls);
        }
        bar.children(
            [
                (Page::Home, tr!("nav.home")),
                (Page::Lessons, tr!("nav.lessons")),
                (Page::Gallery, tr!("nav.gallery")),
                (Page::Settings, tr!("nav.settings")),
            ]
            .map(|(page, name)| {
                let on = self.page == page;
                div()
                    .id(name)
                    // Windows takes a click on what belongs to the title bar for a drag.
                    .occlude()
                    .role(gpui::Role::Tab)
                    .aria_label(name)
                    .tab_index(0)
                    .h(px(30.))
                    .px(px(14.))
                    .rounded_full()
                    .flex()
                    .items_center()
                    .text_size(px(14.))
                    .cursor_pointer()
                    .when(on, |s| s.bg(rgb(t().screen)).font_weight(BOLD))
                    .when(!on, |s| {
                        s.text_color(rgb(t().mute))
                            .hover(|s| s.bg(rgb(t().hover_body)))
                    })
                    .focus_visible(|s| s.border_1().border_color(c(t().accent)))
                    .on_click(cx.listener(move |s, _, _, cx| s.go(page, cx)))
                    .child(name)
            }),
        )
        .child(div().flex_1())
        .when_some(self.newer_version(), |s, release| {
            s.child(
                button(
                    "new-version",
                    tr!("update.available", version = release.version),
                    move |_, _, cx| cx.open_url(&release.page),
                )
                .h(px(28.))
                .occlude(),
            )
        })
        .children(controls)
    }

    /// The bright panel every page except practice sits on.
    fn screen(&self, id: &'static str, content: impl IntoElement) -> AnyElement {
        div()
            .flex_1()
            .min_h_0()
            .mx(px(14.))
            .mb(px(14.))
            .rounded(px(14.))
            .bg(rgb(t().screen))
            .border_1()
            .border_color(rgb(t().rim))
            .overflow_hidden()
            .flex()
            .flex_col()
            .when_some(self.notice.clone(), |s, text| {
                s.child(
                    div()
                        .flex_none()
                        .px(px(43.))
                        .py(px(10.))
                        .bg(rgb(t().accent_soft))
                        .text_size(px(14.))
                        .text_color(rgb(t().accent_ink))
                        .child(text),
                )
            })
            .child(
                div()
                    .id(id)
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .px(px(43.))
                    .py(px(28.))
                    .child(content),
            )
            .into_any_element()
    }

    fn newer_version(&self) -> Option<Release> {
        match &self.update {
            Update::Available(release) => Some(release.clone()),
            _ => None,
        }
    }

    /// Where the practice page leads back to.
    fn way_out(&self) -> Page {
        let drill = self.practice.as_ref().is_some_and(|p| p.drill.is_some());
        if drill { Page::Home } else { Page::Lessons }
    }

    /// Run a practice shortcut, unless Tab has moved to a button that wants the key itself.
    fn shortcut(
        &mut self,
        window: &Window,
        cx: &mut Context<Self>,
        run: impl FnOnce(&mut Self, &mut Context<Self>),
    ) {
        if self.focus.is_focused(window) {
            run(self, cx);
        } else {
            cx.propagate();
        }
    }
}

impl Render for Shell {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if std::mem::take(&mut self.refocus) {
            self.focus.focus(window, cx);
        }
        let editing = self.editing.is_some();
        let practising = self.page == Page::Practice && !editing;
        let page = match self.page {
            Page::Home => self.home_page(window, cx),
            Page::Lessons => self.lessons_page(cx),
            Page::Gallery => self.gallery_page(cx),
            Page::Settings => self.settings_page(window, cx),
            Page::Practice => self.practice_page(window, cx),
            Page::Welcome => self.welcome_page(window, cx),
            Page::Licences => self.licences_page(cx),
        };
        div()
            .size_full()
            .flex()
            .flex_col()
            .bg(rgb(t().body))
            .text_color(rgb(t().ink))
            .font(reading_font(REGULAR))
            .text_size(px(15.))
            .track_focus(&self.focus)
            .when(practising, |s| {
                s.key_context("Practice")
                    // After a click the keyboard still belongs to the whole machine.
                    .on_mouse_up(
                        gpui::MouseButton::Left,
                        cx.listener(|s, _, window, cx| s.focus.focus(window, cx)),
                    )
                    .on_action(cx.listener(|s, _: &PlayOriginal, w, cx| {
                        s.shortcut(w, cx, |s, cx| s.original_key(cx))
                    }))
                    .on_action(cx.listener(|s, _: &MainKey, w, cx| {
                        s.shortcut(w, cx, |s, cx| s.main_key(cx))
                    }))
                    .on_action(cx.listener(|s, _: &PlayMine, _, cx| s.mine_key(cx)))
                    .on_action(cx.listener(|s, _: &ToggleSlow, _, cx| s.toggle_slow(cx)))
                    .on_action(cx.listener(|s, _: &ToggleLoop, _, cx| s.toggle_repeat(cx)))
                    .on_action(cx.listener(|s, _: &Previous, _, cx| s.move_sentence(false, cx)))
                    .on_action(cx.listener(|s, _: &Next, _, cx| s.move_sentence(true, cx)))
                    .on_action(cx.listener(|s, _: &Leave, _, cx| s.go(s.way_out(), cx)))
            })
            .when(editing, |s| {
                s.key_context("Editing")
                    .on_action(cx.listener(|s, _: &Leave, _, cx| s.stop_editing(cx)))
            })
            .child(self.title_bar(window, cx))
            .child(page)
    }
}
