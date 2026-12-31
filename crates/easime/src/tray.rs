//! The task bar icon: the active language as a letter, so it can be seen
//! without typing anything (the box next to the text cursor only appears when
//! the user switches language).
//!
//! **OS-specific: Linux** (KDE Plasma, and any desktop with a
//! StatusNotifierItem host). Windows shows the language in the notification
//! area through its own input indicator and macOS in the menu bar's input
//! source menu (`docs/platforms.md`).
//!
//! The icon is drawn like the box next to the cursor (`frontend_wayland::indicator`)
//! so both look the same. Everything here runs off the input thread: the
//! input method only sends "the language is now X" through a channel, and a
//! worker thread talks to D-Bus, so a slow desktop shell can never delay typing.

use frontend_wayland::SystemTheme;
use frontend_wayland::font::Fonts;
use frontend_wayland::indicator::{
    Bitmap, render_tray_label_with_palette, render_tray_with_palette,
};
use ime_core::Language;
use ime_session::Palette;
use ime_session::indicator::{language_fallback_label, language_glyph, language_native_name};
use ksni::menu::{RadioGroup, RadioItem, StandardItem};
use ksni::{Category, Icon, MenuItem, Status, ToolTip, Tray};
use std::collections::HashMap;
use std::sync::mpsc::{self, Sender};

/// Sizes the icon is offered in; the shell picks the one that fits (Plasma's
/// default system tray cell is 22 px, or 44/64 px on HiDPI).
const ICON_SIZES: [u32; 6] = [16, 22, 24, 32, 48, 64];

/// Every language the tray can show, drawn at every size. The two Chinese
/// scripts show the same letter in their own shape, or `SC` and `TC`.
const LANGUAGES: [Language; 5] = [
    Language::English,
    Language::Korean,
    Language::Japanese,
    Language::ChineseSimplified,
    Language::ChineseTraditional,
];

/// A drawn box as the StatusNotifierItem specification wants it: ARGB32 in
/// network byte order (the bytes are A, R, G, B) and **not** premultiplied.
/// The drawing is premultiplied B, G, R, A.
pub fn icon_from_bitmap(bitmap: &Bitmap) -> Icon {
    let mut data = Vec::with_capacity((bitmap.width * bitmap.height * 4) as usize);
    for y in 0..bitmap.height {
        for x in 0..bitmap.width {
            let [a, r, g, b] = bitmap.argb(x, y);
            let straight = |channel: u8| {
                if a == 0 {
                    0
                } else {
                    (u32::from(channel) * 255 / u32::from(a)).min(255) as u8
                }
            };
            data.extend_from_slice(&[a, straight(r), straight(g), straight(b)]);
        }
    }
    Icon {
        width: bitmap.width as i32,
        height: bitmap.height as i32,
        data,
    }
}

/// The icons of every language the tray can show.
pub struct Icons {
    by_language: HashMap<Language, Vec<Icon>>,
}

impl Icons {
    /// Draw the boxes with the default dark palette.
    #[cfg(test)]
    pub fn draw(fonts: &Fonts) -> Self {
        Self::draw_with_palette(fonts, &Palette::dark())
    }

    /// Draw the boxes with a font that has each glyph and colors from `palette`;
    /// when a CJK glyph font is missing, draw its Latin fallback label instead.
    pub fn draw_with_palette(fonts: &Fonts, palette: &Palette) -> Self {
        let mut by_language = HashMap::new();
        let latin = fonts.font_for_tray(Language::English, 'A');
        for language in LANGUAGES {
            let glyph = language_glyph(language);
            let font = fonts.font_for_tray(language, glyph);
            let fallback = language_fallback_label(language);
            let icons = ICON_SIZES
                .iter()
                .map(|&size| {
                    let bitmap = if let Some(font) = font.as_ref() {
                        render_tray_with_palette(glyph, Some(font), size, palette)
                    } else if let Some(latin) = latin.as_ref() {
                        render_tray_label_with_palette(fallback, latin, size, palette)
                    } else {
                        render_tray_with_palette(glyph, font.as_ref(), size, palette)
                    };
                    icon_from_bitmap(&bitmap)
                })
                .collect();
            by_language.insert(language, icons);
        }
        Self { by_language }
    }

    fn of(&self, language: Language) -> Vec<Icon> {
        self.by_language.get(&language).cloned().unwrap_or_default()
    }
}

/// The words the tray shows, in the user's display language. The translations
/// are the settings window's (drafts until a native speaker has reviewed them).
#[derive(Debug, PartialEq, Eq)]
pub struct Labels {
    pub settings: &'static str,
    pub clipboard_open: &'static str,
    pub clipboard_pause: &'static str,
    pub clipboard_clear: &'static str,
}

const ENGLISH: Labels = Labels {
    settings: "easime Settings",
    clipboard_open: "Clipboard history",
    clipboard_pause: "Pause / resume clipboard",
    clipboard_clear: "Clear clipboard history",
};
const KOREAN: Labels = Labels {
    settings: "easime 설정",
    clipboard_open: "클립보드 기록",
    clipboard_pause: "클립보드 일시정지 / 재개",
    clipboard_clear: "클립보드 기록 비우기",
};
const JAPANESE: Labels = Labels {
    settings: "easime 設定",
    clipboard_open: "クリップボード履歴",
    clipboard_pause: "クリップボード一時停止 / 再開",
    clipboard_clear: "クリップボード履歴を消去",
};
const TRADITIONAL_CHINESE: Labels = Labels {
    settings: "easime 設定",
    clipboard_open: "剪貼簿紀錄",
    clipboard_pause: "暫停 / 繼續剪貼簿紀錄",
    clipboard_clear: "清除剪貼簿紀錄",
};
const SIMPLIFIED_CHINESE: Labels = Labels {
    settings: "easime 设置",
    clipboard_open: "剪贴板记录",
    clipboard_pause: "暂停 / 继续剪贴板记录",
    clipboard_clear: "清空剪贴板记录",
};

/// The labels for the first of `tags` that is one of the five display
/// languages (the same five as the settings window); English otherwise.
pub fn labels_for(tags: &[String]) -> &'static Labels {
    for tag in tags {
        match easime_config::language_for_tag(tag) {
            Some(Language::Korean) => return &KOREAN,
            Some(Language::Japanese) => return &JAPANESE,
            Some(Language::ChineseTraditional) => return &TRADITIONAL_CHINESE,
            Some(Language::ChineseSimplified) => return &SIMPLIFIED_CHINESE,
            Some(Language::English) | None => {
                if tag.to_ascii_lowercase().starts_with("en") {
                    return &ENGLISH;
                }
            }
        }
    }
    &ENGLISH
}

/// What the user can ask of easime from the tray. Each is handed to the input
/// method (or the system) and returns at once.
pub struct Actions {
    /// "easime Settings".
    pub open_settings: Box<dyn Fn() + Send>,
    /// A language chosen from the menu.
    pub select_language: Box<dyn Fn(Language) + Send>,
    /// A click on the icon: the next language, as the switch key does.
    pub next_language: Box<dyn Fn() + Send>,
    /// Open or close the in-memory clipboard history popup.
    pub toggle_clipboard: Box<dyn Fn() + Send>,
    /// Pause or resume clipboard capture.
    pub toggle_clipboard_pause: Box<dyn Fn() + Send>,
    /// Clear in-memory clipboard history.
    pub clear_clipboard: Box<dyn Fn() + Send>,
}

impl Actions {
    /// The real ones: the input method is asked through its request channel.
    pub fn real() -> Self {
        Self {
            open_settings: Box::new(open_settings_window),
            select_language: Box::new(frontend_wayland::select_language),
            next_language: Box::new(frontend_wayland::next_language),
            toggle_clipboard: Box::new(frontend_wayland::toggle_clipboard),
            toggle_clipboard_pause: Box::new(frontend_wayland::toggle_clipboard_pause),
            clear_clipboard: Box::new(frontend_wayland::clear_clipboard),
        }
    }
}

/// The StatusNotifierItem.
pub struct LanguageTray {
    language: Language,
    /// The languages the switch key goes through, English first.
    cycle: Vec<Language>,
    icons: Icons,
    labels: &'static Labels,
    actions: Actions,
    clipboard_enabled: bool,
}

impl LanguageTray {
    pub fn new(
        language: Language,
        cycle: Vec<Language>,
        icons: Icons,
        labels: &'static Labels,
        actions: Actions,
    ) -> Self {
        Self {
            language,
            cycle,
            icons,
            labels,
            actions,
            clipboard_enabled: false,
        }
    }

    /// The input method switched language.
    pub fn set_language(&mut self, language: Language, cycle: Vec<Language>) {
        self.language = language;
        self.cycle = cycle;
    }

    /// Show or hide clipboard history actions based on settings.
    pub fn set_clipboard_enabled(&mut self, enabled: bool) {
        self.clipboard_enabled = enabled;
    }

    /// Replace rendered badge icons when the system theme changed.
    pub fn set_icons(&mut self, icons: Icons) {
        self.icons = icons;
    }
}

impl Tray for LanguageTray {
    fn id(&self) -> String {
        "easime".into()
    }

    fn category(&self) -> Category {
        Category::ApplicationStatus
    }

    fn title(&self) -> String {
        "easime".into()
    }

    fn status(&self) -> Status {
        Status::Active
    }

    fn icon_pixmap(&self) -> Vec<Icon> {
        self.icons.of(self.language)
    }

    fn tool_tip(&self) -> ToolTip {
        ToolTip {
            title: "easime".into(),
            description: language_native_name(self.language).into(),
            ..ToolTip::default()
        }
    }

    /// A click on the icon: the next language.
    fn activate(&mut self, _x: i32, _y: i32) {
        (self.actions.next_language)();
    }

    /// The languages to choose from (when there is more than English),
    /// optional clipboard history controls, then the settings.
    fn menu(&self) -> Vec<MenuItem<Self>> {
        let mut menu: Vec<MenuItem<Self>> = Vec::new();
        if self.cycle.len() > 1 {
            menu.push(
                RadioGroup {
                    selected: self
                        .cycle
                        .iter()
                        .position(|&language| language == self.language)
                        .unwrap_or(0),
                    select: Box::new(|tray: &mut Self, index| {
                        if let Some(&language) = tray.cycle.get(index) {
                            (tray.actions.select_language)(language);
                        }
                    }),
                    options: self
                        .cycle
                        .iter()
                        .map(|&language| RadioItem {
                            label: language_native_name(language).into(),
                            ..RadioItem::default()
                        })
                        .collect(),
                }
                .into(),
            );
            menu.push(MenuItem::Separator);
        }
        if self.clipboard_enabled {
            menu.push(
                StandardItem {
                    label: self.labels.clipboard_open.into(),
                    icon_name: "edit-paste".into(),
                    activate: Box::new(|tray: &mut Self| (tray.actions.toggle_clipboard)()),
                    ..StandardItem::default()
                }
                .into(),
            );
            menu.push(
                StandardItem {
                    label: self.labels.clipboard_pause.into(),
                    icon_name: "media-playback-pause".into(),
                    activate: Box::new(|tray: &mut Self| (tray.actions.toggle_clipboard_pause)()),
                    ..StandardItem::default()
                }
                .into(),
            );
            menu.push(
                StandardItem {
                    label: self.labels.clipboard_clear.into(),
                    icon_name: "edit-clear".into(),
                    activate: Box::new(|tray: &mut Self| (tray.actions.clear_clipboard)()),
                    ..StandardItem::default()
                }
                .into(),
            );
            menu.push(MenuItem::Separator);
        }
        menu.push(
            StandardItem {
                label: self.labels.settings.into(),
                icon_name: "configure".into(),
                activate: Box::new(|tray: &mut Self| (tray.actions.open_settings)()),
                ..StandardItem::default()
            }
            .into(),
        );
        menu
    }
}

/// Start the settings window. Failing to start it (it is not installed, there
/// is no display) is reported to the log and nothing else.
pub fn open_settings_window() {
    match std::process::Command::new("easime-settings")
        .stdin(std::process::Stdio::null())
        .spawn()
    {
        Ok(mut child) => {
            // Reap it when it exits, so no zombie is left behind.
            std::thread::spawn(move || {
                let _ = child.wait();
            });
        }
        Err(e) => frontend_wayland::log!("tray: could not start easime-settings: {e}"),
    }
}

/// What the input method tells the tray.
pub type LanguageNews = (Language, Vec<Language>);

/// Put the icon in the task bar and keep it showing the active language.
///
/// Returns the way to tell it the language, immediately: the icon itself is
/// set up on a worker thread (finding fonts, talking to D-Bus), and a desktop
/// without a task bar just means the news goes nowhere.
pub fn start() -> Sender<LanguageNews> {
    start_with(Actions::real())
}

/// [`start`] with the actions given (tests watch them).
pub fn start_with(actions: Actions) -> Sender<LanguageNews> {
    let (sender, receiver) = mpsc::channel::<LanguageNews>();
    let spawned = std::thread::Builder::new()
        .name("easime-tray".into())
        .spawn(move || {
            use ksni::blocking::TrayMethods;
            let fonts = Fonts::system();
            let mut theme = SystemTheme::new();
            let mut palette = theme.current();
            let icons = Icons::draw_with_palette(fonts, &palette);
            let labels = labels_for(&easime_config::system_language_tags());
            let mut tray = LanguageTray::new(
                Language::English,
                vec![Language::English],
                icons,
                labels,
                actions,
            );
            let mut clipboard_enabled = easime_config::Config::load()
                .map(|config| config.clipboard.enabled)
                .unwrap_or(false);
            tray.set_clipboard_enabled(clipboard_enabled);
            // `assume_sni_available`: at login the daemon may start before the
            // desktop shell has a task bar; keep trying instead of giving up.
            let handle = match tray.assume_sni_available(true).spawn() {
                Ok(handle) => handle,
                Err(e) => {
                    frontend_wayland::log!("tray: no task bar icon: {e}");
                    for _ in receiver.iter() {} // nobody listens; do not let news pile up
                    return;
                }
            };
            frontend_wayland::log!("tray: icon registered");
            for (mut language, mut cycle) in receiver.iter() {
                while let Ok(next) = receiver.try_recv() {
                    (language, cycle) = next;
                }
                let next_palette = theme.current();
                let new_icons = (next_palette != palette).then(|| {
                    palette = next_palette;
                    Icons::draw_with_palette(fonts, &palette)
                });
                let next_clipboard = easime_config::Config::load()
                    .map(|config| config.clipboard.enabled)
                    .unwrap_or(false);
                clipboard_enabled = next_clipboard;
                if handle
                    .update(|tray| {
                        tray.set_language(language, cycle.clone());
                        tray.set_clipboard_enabled(clipboard_enabled);
                        if let Some(icons) = new_icons {
                            tray.set_icons(icons);
                        }
                    })
                    .is_none()
                {
                    frontend_wayland::log!("tray: the icon service stopped");
                    break;
                }
            }
            for _ in receiver.iter() {}
        });
    if let Err(e) = spawned {
        frontend_wayland::log!("tray: could not start its thread: {e}");
    }
    sender
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};

    /// What the user asked of easime through the tray, in order.
    type Asked = Arc<Mutex<Vec<String>>>;

    fn tray_with(language: Language, cycle: Vec<Language>) -> (LanguageTray, Asked) {
        let asked: Asked = Arc::default();
        let (settings, select, next, clip_open, clip_pause, clip_clear) = (
            asked.clone(),
            asked.clone(),
            asked.clone(),
            asked.clone(),
            asked.clone(),
            asked.clone(),
        );
        let tray = LanguageTray::new(
            language,
            cycle,
            Icons::draw(&Fonts::empty()),
            &KOREAN,
            Actions {
                open_settings: Box::new(move || settings.lock().unwrap().push("settings".into())),
                select_language: Box::new(move |language| {
                    select.lock().unwrap().push(format!("select {language:?}"));
                }),
                next_language: Box::new(move || next.lock().unwrap().push("next".into())),
                toggle_clipboard: Box::new(move || {
                    clip_open.lock().unwrap().push("clip_open".into());
                }),
                toggle_clipboard_pause: Box::new(move || {
                    clip_pause.lock().unwrap().push("clip_pause".into());
                }),
                clear_clipboard: Box::new(move || {
                    clip_clear.lock().unwrap().push("clip_clear".into());
                }),
            },
        );
        (tray, asked)
    }

    fn tray(language: Language) -> (LanguageTray, Asked) {
        tray_with(
            language,
            vec![Language::English, Language::Korean, Language::Japanese],
        )
    }

    fn bitmap_with(pixel: [u8; 4]) -> Bitmap {
        // The drawing is B, G, R, A per pixel.
        Bitmap {
            width: 1,
            height: 1,
            stride: 4,
            data: vec![pixel[2], pixel[1], pixel[0], pixel[3]],
        }
    }

    #[test]
    fn an_opaque_pixel_becomes_argb_in_network_order() {
        // r, g, b, a
        let icon = icon_from_bitmap(&bitmap_with([10, 20, 30, 255]));
        assert_eq!((icon.width, icon.height), (1, 1));
        assert_eq!(icon.data, [255, 10, 20, 30]);
    }

    #[test]
    fn a_translucent_pixel_is_unpremultiplied() {
        // Premultiplied by 128/255: the straight colour is about twice as bright.
        let icon = icon_from_bitmap(&bitmap_with([50, 100, 25, 128]));
        assert_eq!(icon.data[0], 128);
        assert_eq!(&icon.data[1..], [99, 199, 49]);
        // A clear pixel has no colour to restore.
        assert_eq!(
            icon_from_bitmap(&bitmap_with([0, 0, 0, 0])).data,
            [0, 0, 0, 0]
        );
        // Rounding must never overflow a channel.
        assert_eq!(
            icon_from_bitmap(&bitmap_with([255, 255, 255, 200])).data[1],
            255
        );
    }

    #[test]
    fn every_language_has_an_icon_in_every_size() {
        let (mut tray, _) = tray(Language::Korean);
        for language in LANGUAGES {
            tray.language = language;
            let icons = tray.icon_pixmap();
            let sizes: Vec<i32> = icons.iter().map(|icon| icon.width).collect();
            assert_eq!(sizes, ICON_SIZES.map(|size| size as i32), "{language:?}");
            for icon in &icons {
                assert_eq!(icon.width, icon.height);
                assert_eq!(icon.data.len() as i32, icon.width * icon.height * 4);
            }
        }
    }

    #[test]
    fn both_chinese_scripts_have_a_tray_icon() {
        for language in [Language::ChineseSimplified, Language::ChineseTraditional] {
            let (tray, _) = tray(language);
            assert!(!tray.icon_pixmap().is_empty(), "{language:?}");
        }
    }

    #[test]
    fn the_tooltip_names_the_language_in_its_own_script() {
        let (mut tray, _) = tray(Language::Korean);
        assert_eq!(tray.tool_tip().title, "easime");
        assert_eq!(tray.tool_tip().description, "한국어");
        tray.language = Language::Japanese;
        assert_eq!(tray.tool_tip().description, "日本語");
        tray.language = Language::English;
        assert_eq!(tray.tool_tip().description, "English");
    }

    #[test]
    fn the_item_is_an_active_application_status() {
        let (tray, _) = tray(Language::Korean);
        assert_eq!(tray.id(), "easime");
        assert!(matches!(tray.category(), Category::ApplicationStatus));
        assert!(matches!(tray.status(), Status::Active));
        assert_eq!(tray.icon_name(), "", "the drawn letter is the icon");
    }

    #[test]
    fn the_menu_lists_the_languages_and_the_settings() {
        let (mut tray, asked) = tray(Language::Korean);
        let menu = tray.menu();
        assert_eq!(menu.len(), 3, "languages, a separator, settings: {menu:?}");
        let MenuItem::RadioGroup(group) = &menu[0] else {
            panic!("the languages come first");
        };
        let names: Vec<&str> = group.options.iter().map(|o| o.label.as_str()).collect();
        assert_eq!(names, ["English", "한국어", "日本語"]);
        assert_eq!(group.selected, 1, "Korean is the active one");
        assert!(matches!(menu[1], MenuItem::Separator));
        let MenuItem::Standard(item) = &menu[2] else {
            panic!("the settings come last");
        };
        assert_eq!(item.label, "easime 설정");

        // Choosing a language asks for exactly that language; the settings open.
        (group.select)(&mut tray, 2);
        (group.select)(&mut tray, 0);
        (item.activate)(&mut tray);
        assert_eq!(
            *asked.lock().unwrap(),
            ["select Japanese", "select English", "settings"]
        );
    }

    #[test]
    fn the_menu_follows_the_active_language() {
        let (mut tray, _) = tray(Language::Korean);
        tray.set_language(
            Language::Japanese,
            vec![Language::English, Language::Japanese],
        );
        let menu = tray.menu();
        let MenuItem::RadioGroup(group) = &menu[0] else {
            panic!("languages");
        };
        let names: Vec<&str> = group.options.iter().map(|o| o.label.as_str()).collect();
        assert_eq!(names, ["English", "日本語"]);
        assert_eq!(group.selected, 1);
    }

    #[test]
    fn with_only_english_there_is_nothing_to_choose() {
        let (tray, _) = tray_with(Language::English, vec![Language::English]);
        let menu = tray.menu();
        assert_eq!(menu.len(), 1, "only the settings");
        assert!(matches!(menu[0], MenuItem::Standard(_)));
    }

    #[test]
    fn a_click_asks_for_the_next_language() {
        let (mut tray, asked) = tray(Language::Korean);
        tray.activate(10, 20);
        tray.activate(10, 20);
        assert_eq!(*asked.lock().unwrap(), ["next", "next"]);
    }

    fn tags(list: &[&str]) -> Vec<String> {
        list.iter().map(|tag| (*tag).to_owned()).collect()
    }

    #[test]
    fn the_labels_follow_the_first_display_language_among_the_tags() {
        assert_eq!(labels_for(&tags(&["ko_KR.UTF-8"])), &KOREAN);
        assert_eq!(labels_for(&tags(&["ja"])), &JAPANESE);
        assert_eq!(labels_for(&tags(&["zh_TW"])), &TRADITIONAL_CHINESE);
        assert_eq!(labels_for(&tags(&["zh-Hant-HK"])), &TRADITIONAL_CHINESE);
        assert_eq!(labels_for(&tags(&["zh_CN"])), &SIMPLIFIED_CHINESE);
        assert_eq!(labels_for(&tags(&["en_US", "ko"])), &ENGLISH);
        // A language we have no words for is skipped.
        assert_eq!(labels_for(&tags(&["fr_FR", "ja_JP"])), &JAPANESE);
        assert_eq!(labels_for(&tags(&["fr_FR"])), &ENGLISH);
        assert_eq!(labels_for(&[]), &ENGLISH);
    }

    #[test]
    fn clipboard_menu_items_appear_only_when_enabled() {
        let (mut tray, asked) = tray(Language::Korean);
        assert_eq!(tray.menu().len(), 3);
        tray.set_clipboard_enabled(true);
        let menu = tray.menu();
        assert_eq!(menu.len(), 7);
        for index in [2, 3, 4] {
            let MenuItem::Standard(item) = &menu[index] else {
                panic!("expected clipboard item at {index}");
            };
            (item.activate)(&mut tray);
        }
        assert_eq!(
            *asked.lock().unwrap(),
            ["clip_open", "clip_pause", "clip_clear"]
        );
    }
}
