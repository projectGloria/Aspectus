//! Application shell: routing, top bar, sidebar, overlays, keyboard shortcuts.
mod account;
mod chrome;
mod dialogs;
mod downloads_panel;
mod keyboard;
mod overlays;
mod search_box;
mod tabs;

use super::pages::*;
use crate::i18n::{t, tf};
use super::*;
use crate::api::innertube;
use crate::api::{auth, types::{PlaylistItem, VideoItem}};
use crate::player::controller::{KeyboardFeedback, Player, new_tab_player, player, set_active_player, tab_players};
use crate::player::view::PlayerView;
use crate::store;
use gpui_kit::component::input::{Input, InputEvent, InputState};

// ───────────────────────── routes ─────────────────────────

#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum Route {
    Home,
    Explore(usize),
    Shorts(Option<String>),
    Subscriptions,
    Channels,
    History,
    Library,
    LocalPlaylist(i64),
    Playlist(String),
    Search(String),
    Channel(String),
    Watch { id: String, playlist: Option<String>, start: Option<f64> },
    Settings,
    Downloads,
}

impl Route {
    fn title(&self) -> String {
        match self {
            Route::Home => t("Home").into(),
            Route::Explore(i) => innertube::EXPLORE.get(*i).map(|e| t(e.0).to_string()).unwrap_or_default(),
            Route::Shorts(_) => "Shorts".into(),
            Route::Subscriptions => t("Subscriptions").into(),
            Route::Channels => t("Channels").into(),
            Route::History => t("History").into(),
            Route::Library => t("Playlists").into(),
            Route::LocalPlaylist(_) | Route::Playlist(_) => t("Playlist").into(),
            Route::Search(q) => q.clone(),
            Route::Channel(_) => t("Channel").into(),
            Route::Watch { .. } => t("Watch").into(),
            Route::Settings => t("Settings").into(),
            Route::Downloads => t("Downloads").into(),
        }
    }
}

#[derive(Clone, Copy, Default)]
pub struct UiState {
    pub fullscreen: bool,
    /// the Shorts page is showing
    pub shorts: bool,
    /// fullscreen layout inside the window, without OS fullscreen
    pub windowed: bool,
    pub sidebar_open: bool,
    pub content_width: Pixels,
    pub viewport: Size<Pixels>,
}
impl Global for UiState {}

const COLLAPSED_SIDEBAR_WIDTH: f32 = 88.0;

pub struct AppHandle(pub WeakEntity<AppView>);
impl Global for AppHandle {}

pub(crate) fn shortcut_key(key: &str) -> &str {
    // Match the US key positions when the platform reports Russian characters.
    match key {
        "ф" | "Ф" => "a",
        "и" | "И" => "b",
        "с" | "С" => "c",
        "в" | "В" => "d",
        "у" | "У" => "e",
        "а" | "А" => "f",
        "п" | "П" => "g",
        "р" | "Р" => "h",
        "ш" | "Ш" => "i",
        "о" | "О" => "j",
        "л" | "Л" => "k",
        "д" | "Д" => "l",
        "ь" | "Ь" => "m",
        "т" | "Т" => "n",
        "щ" | "Щ" => "o",
        "з" | "З" => "p",
        "й" | "Й" => "q",
        "к" | "К" => "r",
        "ы" | "Ы" => "s",
        "е" | "Е" => "t",
        "г" | "Г" => "u",
        "м" | "М" => "v",
        "ц" | "Ц" => "w",
        "ч" | "Ч" => "x",
        "н" | "Н" => "y",
        "я" | "Я" => "z",
        "б" => ",",
        "Б" => "<",
        "ю" => ".",
        "Ю" => ">",
        "э" => "'",
        "Э" => "\"",
        _ => key,
    }
}

#[cfg(test)]
mod shortcut_tests {
    use super::shortcut_key;

    #[::core::prelude::v1::test]
    fn accepts_russian_shortcut_keys() {
        assert_eq!(shortcut_key("л"), "k");
        assert_eq!(shortcut_key("Ш"), "i");
        assert_eq!(shortcut_key("е"), "t");
        assert_eq!(shortcut_key("б"), ",");
        assert_eq!(shortcut_key("Ю"), ">");
        assert_eq!(shortcut_key("э"), "'");
        assert_eq!(shortcut_key("left"), "left");
        assert_eq!(shortcut_key("m"), "m");
    }
}

/// The page a YouTube (or `aspectus:`) link opens, if it's one we understand.
pub fn route_from_link(arg: &str) -> Option<Route> {
    let arg = crate::links::normalize(arg);
    let search_arg = arg
        .contains("/results?")
        .then(|| arg.split(['?', '&']).find_map(|kv| kv.strip_prefix("search_query=")))
        .flatten()
        .map(|q| crate::api::http::urldecode(&q.replace('+', " ")))
        .filter(|q| !q.trim().is_empty());
    let param = |key: &str| {
        arg.split(['?', '&', '#']).skip(1).find_map(|kv| kv.strip_prefix(key).and_then(|v| v.strip_prefix('='))).map(str::to_string)
    };
    search_arg.map(Route::Search).or_else(|| {
        innertube::parse_youtube_url(&arg).map(|r| match r {
            // a shared position (t=90, t=1m30s) and the playlist it's played from
            innertube::ResolvedUrl::Video(id) => Route::Watch {
                id,
                playlist: param("list").filter(|l| !l.is_empty()),
                start: param("t").or_else(|| param("start")).and_then(|t| parse_link_time(&t)).filter(|t| *t > 0.0),
            },
            innertube::ResolvedUrl::Channel(id) => Route::Channel(id),
            innertube::ResolvedUrl::Playlist(id) => Route::Playlist(id),
        })
    })
}

/// "90", "90s", "1m30s" or "1h2m3s" in seconds.
fn parse_link_time(t: &str) -> Option<f64> {
    if let Ok(s) = t.trim_end_matches('s').parse::<f64>() {
        return Some(s);
    }
    let (mut total, mut num) = (0.0, String::new());
    for c in t.chars() {
        if c.is_ascii_digit() || c == '.' {
            num.push(c);
        } else {
            let n: f64 = num.parse().ok()?;
            num.clear();
            total += n * match c {
                'h' => 3600.0,
                'm' => 60.0,
                's' => 1.0,
                _ => return None,
            };
        }
    }
    (num.is_empty()).then_some(total)
}

#[cfg(test)]
mod link_tests {
    use super::{Route, parse_link_time, route_from_link};

    #[test]
    fn links_keep_time_and_playlist() {
        let r = route_from_link("aspectus://open?url=https%3A%2F%2Fwww.youtube.com%2Fwatch%3Fv%3DdQw4w9WgXcQ%26t%3D1m30s%26list%3DPL123");
        assert!(matches!(r, Some(Route::Watch { ref id, playlist: Some(ref l), start: Some(s) }) if id == "dQw4w9WgXcQ" && l == "PL123" && s == 90.0), "{r:?}");
        let r = route_from_link("https://youtu.be/dQw4w9WgXcQ?t=42");
        assert!(matches!(r, Some(Route::Watch { start: Some(s), playlist: None, .. }) if s == 42.0), "{r:?}");
        let r = route_from_link("https://www.youtube.com/watch?v=dQw4w9WgXcQ");
        assert!(matches!(r, Some(Route::Watch { start: None, playlist: None, .. })), "{r:?}");
        assert_eq!(parse_link_time("1h2m3s"), Some(3723.0));
        assert_eq!(parse_link_time("abc"), None);
    }
}

pub fn navigate(route: Route, window: &mut Window, cx: &mut App) {
    // Ctrl+click (Cmd+click) on any card or link opens it in a new tab, like a browser
    if window.modifiers().secondary(cx) {
        open_in_new_tab(route, false, window, cx);
        return;
    }
    if let Some(app) = cx.try_global::<AppHandle>().and_then(|h| h.0.upgrade()) {
        app.update(cx, |a, cx| a.go(route, window, cx));
    }
}

/// Opens a page in a new tab, in the background unless `switch` is set.
pub fn open_in_new_tab(route: Route, switch: bool, window: &mut Window, cx: &mut App) {
    if let Some(app) = cx.try_global::<AppHandle>().and_then(|h| h.0.upgrade()) {
        app.update(cx, |a, cx| a.new_tab(route, switch, window, cx));
    }
}

pub fn go_back(window: &mut Window, cx: &mut App) {
    if let Some(app) = cx.try_global::<AppHandle>().and_then(|h| h.0.upgrade()) {
        app.update(cx, |a, cx| a.back(window, cx));
    }
}

/// Leaves the watch page while keeping playback (mini player).
pub fn go_back_keep_playing(window: &mut Window, cx: &mut App) {
    exit_fullscreen(window, cx);
    if let Some(app) = cx.try_global::<AppHandle>().and_then(|h| h.0.upgrade()) {
        app.update(cx, |a, cx| {
            if a.history.is_empty() {
                a.go(Route::Home, window, cx);
            } else {
                a.back(window, cx);
            }
        });
    }
}

pub fn toggle_fullscreen(window: &mut Window, cx: &mut App) {
    window.toggle_fullscreen();
    let ui = cx.global_mut::<UiState>();
    if ui.windowed {
        // windowed fullscreen -> real fullscreen, the layout stays the same
        ui.windowed = false;
    } else {
        ui.fullscreen = !ui.fullscreen;
    }
    cx.refresh_windows();
}

pub fn toggle_theater_mode(cx: &mut App) {
    store::update_settings(|settings| settings.theater_mode = !settings.theater_mode);
    cx.refresh_windows();
}

/// The player fills the whole window (no top bar, sidebar or page) without going
/// to OS fullscreen, like the "Windowed FullScreen" browser extension.
pub fn toggle_windowed_fullscreen(window: &mut Window, cx: &mut App) {
    let ui = cx.global_mut::<UiState>();
    if ui.windowed {
        ui.windowed = false;
        ui.fullscreen = false;
    } else if ui.fullscreen {
        // real fullscreen -> windowed fullscreen
        window.toggle_fullscreen();
        ui.windowed = true;
    } else {
        ui.fullscreen = true;
        ui.windowed = true;
    }
    cx.refresh_windows();
}

/// Leaves either kind of fullscreen.
pub fn exit_fullscreen(window: &mut Window, cx: &mut App) {
    let ui = cx.global_mut::<UiState>();
    if ui.windowed {
        ui.windowed = false;
        ui.fullscreen = false;
        cx.refresh_windows();
    } else if ui.fullscreen {
        toggle_fullscreen(window, cx);
    }
}

/// Called by the player when the queue advances so the watch page follows.
pub fn sync_watch_route(id: String, cx: &mut App) {
    if let Some(app) = cx.try_global::<AppHandle>().and_then(|h| h.0.upgrade()) {
        app.update(cx, |a, cx| {
            if let Route::Watch { .. } = a.route {
                a.pending_watch_sync = Some(id);
                cx.notify();
            }
        });
    }
}

pub fn is_current_page(page: EntityId, cx: &App) -> bool {
    cx.try_global::<AppHandle>().and_then(|h| h.0.upgrade()).is_some_and(|app| app.read(cx).page.entity_id() == page)
}

pub fn has_autoplay_next(cx: &App) -> bool {
    player(cx).read(cx).autoplay_next.is_some()
}

pub fn play_next(window: &mut Window, cx: &mut App) {
    let p = player(cx);
    let (pos, len) = {
        let pl = p.read(cx);
        (pl.queue_pos, pl.queue.len())
    };
    if let Some(i) = pos.filter(|i| i + 1 < len) {
        p.update(cx, |p, cx| p.play_queue_index(i + 1, cx));
        return;
    }
    if let Some(v) = p.read(cx).autoplay_next.clone() {
        navigate(Route::Watch { id: v.id, playlist: None, start: None }, window, cx);
    }
}

/// The previous queue item, else the video watched before this one, else the
/// start of this one.
pub fn play_previous(window: &mut Window, cx: &mut App) {
    let p = player(cx);
    if let Some(i) = p.read(cx).queue_pos.filter(|i| *i > 0) {
        p.update(cx, |p, cx| p.play_queue_index(i - 1, cx));
        return;
    }
    match p.update(cx, |p, _| p.take_played_before()) {
        Some(v) => navigate(Route::Watch { id: v.id, playlist: None, start: None }, window, cx),
        None => p.update(cx, |p, cx| {
            p.seek_to(0.0);
            cx.notify();
        }),
    }
}

// ───────────────────────── menus & dialogs ─────────────────────────

#[derive(Clone)]
pub struct MenuItem {
    pub icon: &'static str,
    pub label: SharedString,
    pub action: Arc<dyn Fn(&mut Window, &mut App)>,
    /// an on/off item: the player menu shows a checkbox at the end of the row
    pub checked: Option<bool>,
    /// the player menu draws a divider line above this item
    pub divider: bool,
}

impl MenuItem {
    pub fn new(icon: &'static str, label: impl Into<SharedString>, f: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        Self { icon, label: label.into(), action: Arc::new(f), checked: None, divider: false }
    }

    pub fn checked(mut self, on: bool) -> Self {
        self.checked = Some(on);
        self
    }
}

#[derive(Clone)]
pub enum MenuContent {
    Items(Vec<MenuItem>),
    /// the video's right-click menu, drawn like youtube.com's player menu
    Player(Vec<MenuItem>),
    View(AnyView),
}

#[derive(Default)]
pub struct OpenMenu(pub Option<(Point<Pixels>, MenuContent)>);
impl Global for OpenMenu {}

pub fn open_menu(pos: Point<Pixels>, items: Vec<MenuItem>, _window: &mut Window, cx: &mut App) {
    cx.set_global(OpenMenu(Some((pos, MenuContent::Items(items)))));
    cx.refresh_windows();
}

/// Opens the video's right-click menu, styled like youtube.com's player menu.
pub fn open_player_menu(pos: Point<Pixels>, items: Vec<MenuItem>, _window: &mut Window, cx: &mut App) {
    cx.set_global(OpenMenu(Some((pos, MenuContent::Player(items)))));
    cx.refresh_windows();
}

pub enum Dialog {
    SignIn,
    /// signing in to youtube.com in a browser, so watches reach the account
    WebSignIn,
    SaveToPlaylist(Box<VideoItem>),
    TextPrompt { title: String, placeholder: String, on_submit: Arc<dyn Fn(String, &mut Window, &mut App)> },
    Confirm { title: String, body: String, confirm: String, on_confirm: Arc<dyn Fn(&mut Window, &mut App)> },
    /// a newer version is on GitHub
    Update,
}

/// State of the TV device-code sign-in shown in the sign-in dialog.
#[derive(Default)]
pub struct LoginFlow {
    code: Option<crate::api::auth::DeviceCode>,
    error: Option<String>,
    attempt: u64,
}

/// State of the browser sign-in dialog.
#[derive(Default)]
pub struct WebLoginFlow {
    error: Option<String>,
    browser: Option<String>,
    cancel: Option<Arc<std::sync::atomic::AtomicBool>>,
    channel_ready: Arc<std::sync::atomic::AtomicBool>,
    channel_confirmed: Arc<std::sync::atomic::AtomicBool>,
    attempt: u64,
}

pub fn open_web_sign_in(cx: &mut App) {
    if let Some(app) = cx.try_global::<AppHandle>().and_then(|h| h.0.upgrade()) {
        app.update(cx, |a, cx| a.start_web_sign_in(cx));
    }
}

/// Connects the browser session from a cookies.txt file the user picks.
pub fn import_web_cookies(cx: &mut App) {
    let rx = cx.prompt_for_paths(PathPromptOptions { files: true, directories: false, multiple: false, prompt: Some("Use cookies".into()) });
    cx.spawn(async move |cx| {
        let Ok(Ok(Some(paths))) = rx.await else { return };
        let Some(path) = paths.into_iter().next() else { return };
        let res = blocking(move || crate::api::web::import_cookies_txt(&path)).await;
        cx.update(|cx| {
            if let Some(app) = cx.try_global::<AppHandle>().and_then(|h| h.0.upgrade()) {
                app.update(cx, |a, cx| {
                    if matches!(a.dialog, Some(Dialog::WebSignIn)) {
                        if let Some(c) = a.web_login.cancel.take() {
                            c.store(true, std::sync::atomic::Ordering::Relaxed);
                        }
                        a.dialog = None;
                    }
                    cx.notify();
                });
            }
            match res {
                Ok(name) => after_web_sign_in(name, cx),
                Err(e) => toast(cx, crate::ui::friendly_error(&format!("{e:#}"))),
            }
            cx.refresh_windows();
        });
    })
    .detach();
}

/// After the browser sign-in connects: say so, reload what depends on the account,
/// and bring the account's subscriptions to this device.
pub(super) fn after_web_sign_in(name: String, cx: &mut App) {
    toast(cx, tf!("Signed in as {0}", name));
    super::history::refresh_current(cx, false);
    reload_current_page(cx);
    cx.spawn(async move |cx| {
        let res = blocking(crate::api::auth::sync_subscriptions).await;
        cx.update(|cx| {
            if let Ok((added, removed)) = res {
                store::kv_set("subs_synced_at", &crate::api::json::now().to_string());
                if added > 0 {
                    toast(cx, tf!("Added {0} subscriptions from your account", added));
                }
                if added > 0 || removed > 0 {
                    reload_current_page(cx);
                }
            }
        });
    })
    .detach();
}

fn reload_current_page(cx: &mut App) {
    if let Some(app) = cx.try_global::<AppHandle>().and_then(|h| h.0.upgrade()) {
        app.update(cx, |a, cx| {
            a.reload_page = true;
            cx.notify();
        });
    }
}

/// Starts signing in: the browser sign-in, which is the main way. Its dialog links
/// to the TV code sign-in for when no browser window can be used.
pub fn open_sign_in(_window: &mut Window, cx: &mut App) {
    open_web_sign_in(cx);
}

/// Signs out of the account everywhere: the browser session and the TV sign-in.
pub fn sign_out(cx: &mut App) {
    crate::api::auth::sign_out();
    crate::api::web::disconnect();
    super::history::refresh_current(cx, false);
    toast(cx, t("Signed out"));
    if let Some(app) = cx.try_global::<AppHandle>().and_then(|h| h.0.upgrade()) {
        app.update(cx, |a, cx| {
            a.reload_page = true;
            cx.notify();
        });
    }
}

pub fn open_save_dialog(v: VideoItem, window: &mut Window, cx: &mut App) {
    open_dialog(Dialog::SaveToPlaylist(Box::new(v)), window, cx);
}

/// The signed-in account's Favorites playlist id, once its playlists have loaded.
pub fn account_favorites_id(cx: &App) -> Option<String> {
    let app = cx.try_global::<AppHandle>()?.0.upgrade()?;
    app.read(cx).yt_playlists.as_deref().and_then(account_favorites).map(|p| p.id.clone())
}

fn account_favorites(playlists: &[PlaylistItem]) -> Option<&PlaylistItem> {
    playlists.iter().find(|p| p.id.starts_with("FL")).or_else(|| {
        playlists.iter().find(|p| !p.id.is_empty() && !matches!(p.id.as_str(), "LL" | "WL") && p.title.trim().eq_ignore_ascii_case("Favorites"))
    })
}

struct FavoriteMembership {
    playlist: String,
    video: String,
    contains: Option<bool>,
    pending: bool,
    request: std::sync::Arc<()>,
}

#[cfg(test)]
mod favorite_playlist_tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn account_favorites_prefers_legacy_ids_and_excludes_built_in_lists() {
        let playlist = |id: &str, title: &str| PlaylistItem { id: id.into(), title: title.into(), ..Default::default() };
        let candidates = [playlist("LL", "Favorites"), playlist("PLcustom", "Favorites"), playlist("FLlegacy", "Избранное")];
        assert_eq!(account_favorites(&candidates).unwrap().id, "FLlegacy");
        assert_eq!(account_favorites(&candidates[..2]).unwrap().id, "PLcustom");
        assert!(account_favorites(&candidates[..1]).is_none());
    }
}

pub fn open_dialog(d: Dialog, window: &mut Window, cx: &mut App) {
    if let Some(app) = cx.try_global::<AppHandle>().and_then(|h| h.0.upgrade()) {
        app.update(cx, |a, cx| {
            a.dialog_input.update(cx, |i, cx| i.set_value("", window, cx));
            if let Dialog::TextPrompt { placeholder, .. } = &d {
                a.dialog_input.update(cx, |input, cx| input.set_placeholder(t(placeholder).to_string(), window, cx));
                let fh = a.dialog_input.read(cx).focus_handle(cx);
                window.focus(&fh, cx);
            }
            a.dialog = Some(d);
            cx.notify();
        });
    }
}

pub fn prompt_text(title: &str, placeholder: &str, window: &mut Window, cx: &mut App, f: impl Fn(String, &mut Window, &mut App) + 'static) {
    open_dialog(
        Dialog::TextPrompt { title: title.into(), placeholder: placeholder.into(), on_submit: Arc::new(f) },
        window,
        cx,
    );
}

pub fn confirm(title: &str, body: &str, confirm: &str, window: &mut Window, cx: &mut App, f: impl Fn(&mut Window, &mut App) + 'static) {
    open_dialog(
        Dialog::Confirm { title: title.into(), body: body.into(), confirm: confirm.into(), on_confirm: Arc::new(f) },
        window,
        cx,
    );
}

// ───────────────────────── AppView ─────────────────────────

/// A tab that isn't the one shown. The shown tab lives in AppView's own
/// route/page/history fields; switching swaps them with one of these.
#[derive(Clone)]
struct Tab {
    id: u64,
    route: Route,
    /// built the first time the tab is shown, so a video opened in the
    /// background doesn't start playing on its own
    page: Option<AnyView>,
    history: Vec<(Route, AnyView)>,
    forward: Vec<(Route, AnyView)>,
    /// the queue and position of the video this tab was playing when it was
    /// left, so coming back resumes it with its queue (one player is shared)
    playback: Option<(String, Arc<Vec<VideoItem>>, Option<usize>, f64)>,
    pinned: bool,
    player: Option<Entity<Player>>,
    last_active: std::time::Instant,
}

impl Tab {
    fn new(id: u64, route: Route, pinned: bool) -> Self {
        Self {
            id, route, pinned,
            page: None,
            history: Vec::new(),
            forward: Vec::new(),
            playback: None,
            player: None,
            last_active: std::time::Instant::now(),
        }
    }
}

/// At most this many tabs; more would only hold pages nobody looks at.
const MAX_TABS: usize = 12;
const MAX_BACKGROUND_PLAYERS: usize = 2;

#[cfg(all(test, windows))]
mod tab_playback_smoke {
    use super::*;
    use std::cell::RefCell;
    use std::rc::Rc;
    use std::time::Duration;

    async fn wait_for_playback(playback: &Entity<Player>, at: f64, cx: &mut AsyncApp) -> anyhow::Result<()> {
        for _ in 0..100 {
            let position = cx.update(|cx| playback.read(cx).time);
            if position > at { return Ok(()); }
            cx.background_executor().timer(Duration::from_millis(150)).await;
        }
        anyhow::bail!("The test video did not reach {at}s");
    }

    #[::core::prelude::v1::test]
    #[ignore = "starts native windows and plays public YouTube videos"]
    fn tabs_keep_playing_and_pip_stays_with_its_tab() {
        assert!(std::env::var_os("ASPECTUS_DATA_DIR").is_some(), "use a dedicated test profile");
        crate::store::init();
        crate::store::update_settings(|s| {
            s.independent_tab_playback = true;
            s.start_page = "history".into();
            s.volume = 0.;
            s.sponsorblock = false;
            s.check_updates = false;
            s.default_quality = 360;
        });
        let result = Rc::new(RefCell::new(Err(anyhow::anyhow!("test did not finish"))));
        let finished = result.clone();
        gpui_kit::application().with_assets(crate::assets::Assets).run(move |cx| {
            gpui_kit::init(cx);
            crate::ui::apply_theme(None, cx);
            crate::player::preview::init(cx);
            crate::player::controller::init(cx);
            let (window, app) = gpui_kit::open_window(WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(Bounds::new(point(px(-10000.), px(-10000.)), size(px(720.), px(480.))))),
                show: true, focus: false, ..Default::default()
            }, cx, |window, cx| cx.new(|cx| AppView::new(window, cx))).unwrap();
            let watch = |id: &str| Route::Watch { id: id.to_owned(), playlist: None, start: Some(0.) };
            window.update(cx, |_, w, cx| app.update(cx, |app, cx| app.go(watch("dQw4w9WgXcQ"), w, cx))).unwrap();
            let first = player(cx);
            cx.spawn(async move |cx| {
                let result = async {
                    wait_for_playback(&first, 0.5, cx).await?;
                    let (first_time, second) = cx.update(|cx| {
                        let first_time = first.read(cx).time;
                        window.update(cx, |_, w, cx| app.update(cx, |app, cx| app.new_tab(watch("9bZkp7q19f0"), true, w, cx))).unwrap();
                        (first_time, player(cx))
                    });
                    wait_for_playback(&second, 0.5, cx).await?;
                    wait_for_playback(&first, first_time + 0.5, cx).await?;
                    cx.update(|cx| -> anyhow::Result<()> {
                        anyhow::ensure!(first != second, "tabs reused one player");
                        anyhow::ensure!(first.read(cx).mpv().and_then(|p| p.get_string("vid")).as_deref() == Some("no"), "background player still decodes video");
                        window.update(cx, |_, w, cx| app.update(cx, |app, cx| app.switch_tab(0, w, cx)))?;
                        crate::ui::pip::open(cx);
                        window.update(cx, |_, w, cx| app.update(cx, |app, cx| app.switch_tab(1, w, cx)))?;
                        anyhow::ensure!(crate::ui::pip::owner(cx).as_ref() == Some(&first), "PiP switched to the active tab");
                        window.update(cx, |_, w, cx| app.update(cx, |app, cx| {
                            app.new_tab(watch("dQw4w9WgXcQ"), true, w, cx);
                            app.new_tab(watch("9bZkp7q19f0"), true, w, cx);
                        }))?;
                        let engines = tab_players(cx).iter().filter(|p| p.read(cx).has_engine()).count();
                        anyhow::ensure!(engines == 3, "expected three live players, got {engines}");
                        anyhow::ensure!(!second.read(cx).has_engine(), "old background player was not released");
                        Ok(())
                    })?;
                    Ok(())
                }.await;
                cx.update(|cx| { *finished.borrow_mut() = result; cx.quit(); });
            }).detach();
        });
        result.borrow_mut().as_mut().unwrap();
    }
}

#[derive(Clone)]
struct SidebarData {
    key: u64,
    /// the protected lists only (Watch later, Favorites)
    playlists: Vec<store::LocalPlaylist>,
    subs: Vec<store::Subscription>,
}

// GPUI copies a cached view's hitboxes into frames that reuse it, but not its
// window-control regions. While a video plays only the player redraws and the
// cached `AppView` is reused, so the top bar's drag gaps and caption buttons
// dropped out of the frame: the window couldn't be moved until something
// redrew the page (#286). The top bar records where its regions are, and
// `Shell`, which renders every frame, adds them again over it.
thread_local! {
    static CONTROL_RECTS: std::cell::RefCell<(Vec<(WindowControlArea, Bounds<Pixels>)>, Vec<(WindowControlArea, Bounds<Pixels>)>)> =
        const { std::cell::RefCell::new((Vec::new(), Vec::new())) };
}

/// Fills its parent and records it as a window-control region for `Shell`.
fn control_rect(area: WindowControlArea) -> impl IntoElement {
    canvas(
        move |bounds, window, _| {
            let moved = CONTROL_RECTS.with(|r| {
                let mut r = r.borrow_mut();
                r.0.push((area, bounds));
                // `Shell` drew last frame's regions: draw again when they moved
                let i = r.0.len() - 1;
                r.1.get(i) != Some(&(area, bounds))
            });
            if moved {
                window.refresh();
            }
        },
        |_, _, _, _| {},
    )
    .absolute()
    .size_full()
}

fn control_overlays() -> Vec<AnyElement> {
    if !cfg!(windows) {
        return Vec::new();
    }
    CONTROL_RECTS.with(|r| {
        let mut r = r.borrow_mut();
        r.1 = r.0.clone();
        r.1.iter()
            .enumerate()
            .map(|(i, (area, b))| {
                div()
                    .id(("win-area", i))
                    .absolute()
                    .left(b.origin.x)
                    .top(b.origin.y)
                    .w(b.size.width)
                    .h(b.size.height)
                    .window_control_area(*area)
                    .into_any_element()
            })
            .collect()
    })
}

/// The window's root. GPUI renders the root view on every frame it draws, and a
/// view that notifies dirties all views above it, so the players live here, beside
/// the (cached) `AppView` instead of inside it: a video frame re-renders this thin
/// view and the player, while the page, sidebar and top bar are reused as drawn.
pub struct Shell {
    app: Entity<AppView>,
}

impl Shell {
    pub fn new(app: Entity<AppView>) -> Self {
        Self { app }
    }
}

impl Render for Shell {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let a = self.app.read(cx);
        let music = super::music::state(cx);
        // music mode's "Now playing" shows the cover art unless the video is asked
        // for (fullscreen always shows the video)
        let has_slot = match a.route {
            Route::Watch { .. } => !music.on || music.video || cx.global::<UiState>().fullscreen,
            Route::Shorts(_) => true,
            _ => false,
        };
        let clip = cx.global::<crate::ui::slot::PageClip>().0.clone();
        let main = has_slot.then(|| crate::ui::pip::main_surface(&a.main_view, cx).clip(clip.clone()));
        // only over a thumbnail drawn on this page (the slot is cleared when a
        // preview stops or moves to another video)
        let preview = (crate::player::preview::showing(cx).is_some() && cx.global::<crate::player::preview::PreviewSlot>().0.get().is_some()).then(|| {
            let slot = cx.global::<crate::player::preview::PreviewSlot>().0.clone();
            crate::ui::slot::SlotFollower::with_slot(slot, AnyView::from(a.preview_view.clone())).clip(clip.clone())
        });
        // the same conditions as `AppView::render_mini_player` (fullscreen is a watch page)
        // in music mode the bar along the bottom takes the mini player's place
        let mini = (!has_slot && !music.on && crate::ui::pip::owner(cx).as_ref() != Some(&player(cx)) && player(cx).read(cx).video.is_some()).then(|| {
            let slot = cx.global::<crate::ui::slot::MiniSlot>().0.clone();
            crate::ui::slot::SlotFollower::with_slot(slot, a.mini_view.clone())
        });
        div()
            .image_cache(a.images.clone())
            .size_full()
            .relative()
            .child(AnyView::from(self.app.clone()).cached(StyleRefinement::default().size_full()))
            .children(control_overlays())
            .children(main)
            .children(preview)
            .children(mini)
    }
}

pub struct AppView {
    /// every tab in order; the entry at `active_tab` is a placeholder for the
    /// tab shown through the fields below
    tabs: Vec<Tab>,
    active_tab: usize,
    next_tab_id: u64,
    independent_tab_playback: bool,
    pub route: Route,
    /// space is down: released quickly it toggles pause, held it plays at 2x
    space_down: bool,
    page: AnyView,
    pub history: Vec<(Route, AnyView)>,
    forward: Vec<(Route, AnyView)>,
    search: Entity<InputState>,
    suggestions: Vec<String>,
    history_suggestions: Vec<String>,
    show_suggestions: bool,
    suggestion_serial: u64,
    suggestion_task: Option<Task<()>>,
    sel_suggestion: Option<usize>,
    mini_view: Entity<PlayerView>,
    /// The player bar in music mode
    music_bar: Entity<super::music::MusicBar>,
    /// Mini player placement: distance from the window's right and bottom edges, and width
    mini_geom: (f32, f32, f32),
    mini_drag: Option<MiniDrag>,
    /// the last press on the mini player's title moved it (so its click doesn't open the video)
    mini_dragged: bool,
    main_view: Entity<PlayerView>,
    player_observer: Subscription,
    preview_view: Entity<crate::player::preview::PreviewView>,
    /// bounded cache for every thumbnail and avatar in this window
    images: Entity<crate::ui::image_cache::LruImageCache>,
    /// the playing video as the shell shows it (mini player title), so the shell
    /// re-renders only when that changes, never for a video frame
    #[allow(dead_code)]
    shown_video: Option<(String, String, String)>,
    /// sidebar lists read from the database, refreshed when `store::generation` moves
    sidebar_cache: Option<SidebarData>,
    last_bounds_save: std::time::Instant,
    dialog: Option<Dialog>,
    /// the signed-in account's playlists for the Save dialog (None while loading)
    yt_playlists: Option<Vec<PlaylistItem>>,
    yt_playlist_session: Option<std::sync::Arc<()>>,
    favorite_membership: Option<FavoriteMembership>,
    /// account playlists a video was saved to or removed from in the Save dialog,
    /// by (playlist, video): (saved, request pending)
    yt_saved: std::collections::HashMap<(String, String), (bool, bool)>,
    dialog_input: Entity<InputState>,
    focus: FocusHandle,
    pending_watch_sync: Option<String>,
    login: LoginFlow,
    web_login: WebLoginFlow,
    reload_page: bool,
    /// slide-over sidebar on the watch page
    drawer_open: bool,
    /// sidebar subscriptions list: all channels instead of the first few
    subs_expanded: bool,
    /// downloads dropdown under the topbar button
    dl_panel: bool,
    nav_serial: u64,
    _subs: Vec<Subscription>,
    had_video: bool,
}

impl AppView {
    fn observe_current_player(player: &Entity<Player>, cx: &mut Context<Self>) -> Subscription {
        cx.observe(player, |this: &mut Self, player, cx| {
            let has_video = player.read(cx).video.is_some();
            if has_video != this.had_video {
                this.had_video = has_video;
                cx.notify();
            }
        })
    }

    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        crate::idle_inhibit::set_main_window(cx, window);
        cx.set_global(AppHandle(cx.entity().downgrade()));
        cx.set_global(UiState { sidebar_open: true, ..Default::default() });
        cx.set_global(OpenMenu::default());
        crate::downloads::load_history(cx);
        cx.set_global(crate::ui::cards::Watched::default());
        cx.spawn(async move |_, cx| {
            loop {
                let (generation, progress) = blocking(|| (store::history_generation(), store::progress_map())).await;
                let applied = cx.update(|cx| {
                    if generation != store::history_generation() {
                        return false;
                    }
                    let watched = &mut cx.default_global::<crate::ui::cards::Watched>().0;
                    let changed = progress.keys().any(|id| !watched.contains_key(id));
                    for (id, position) in progress {
                        watched.entry(id).or_insert(position);
                    }
                    if changed {
                        refresh_all_pages(cx);
                    }
                    true
                });
                if applied {
                    break;
                }
            }
        }).detach();
        let search = cx.new(|cx| InputState::new(window, cx).placeholder(t("Search or paste a YouTube link")));
        let dialog_input = cx.new(|cx| InputState::new(window, cx));
        let mut subs = Vec::new();
        subs.push(cx.subscribe_in(&search, window, |this: &mut Self, state, ev: &InputEvent, window, cx| match ev {
            InputEvent::PressEnter { .. } => {
                let q = state.read(cx).value().to_string();
                this.submit_search(q, window, cx);
            }
            InputEvent::Change | InputEvent::Focus => {
                let q = state.read(cx).value().to_string();
                this.update_suggestions(q, cx);
            }
            InputEvent::Blur => this.dismiss_suggestions(cx),
        }));
        let app = cx.entity().downgrade();
        subs.push(cx.intercept_keystrokes(move |ev, window, cx| {
            let key = shortcut_key(&ev.keystroke.key);
            if ev.keystroke.modifiers.number_of_modifiers() != 0 || !matches!(key, "up" | "down" | "escape") {
                return;
            }
            let _ = app.update(cx, |this, cx| this.on_suggestion_key(key, window, cx));
        }));
        subs.push(cx.subscribe_in(&dialog_input, window, |this: &mut Self, state, ev: &InputEvent, window, cx| {
            if let InputEvent::PressEnter { .. } = ev {
                let v = state.read(cx).value().to_string();
                if let Some(Dialog::TextPrompt { on_submit, .. }) = this.dialog.take()
                    && !v.trim().is_empty() {
                        on_submit(v.trim().to_string(), window, cx);
                    }
                cx.notify();
            }
        }));
        let p = player(cx);
        // Only re-render the shell when the mini player's video changes; the player
        // views are drawn outside it (see `Shell`) and re-render themselves per frame.
        let player_observer = Self::observe_current_player(&p, cx);
        // The shell is a cached view: it re-renders when it or a view inside it notifies,
        // and when one of the globals it draws from changes.
        subs.push(cx.observe_global::<Pal>(|_, cx| cx.notify()));
        subs.push(cx.observe_global::<UiState>(|_, cx| cx.notify()));
        subs.push(cx.observe_global::<OpenMenu>(|_, cx| cx.notify()));
        subs.push(cx.observe_global::<Toasts>(|_, cx| cx.notify()));
        subs.push(cx.observe_global::<crate::downloads::Downloads>(|_, cx| cx.notify()));
        subs.push(cx.observe_global::<crate::updater::Updates>(|_, cx| cx.notify()));
        subs.push(cx.observe_global::<crate::ui::pip::PipWindow>(|_, cx| cx.notify()));
        subs.push(cx.observe_window_bounds(window, |this: &mut Self, window, _| {
            // persist placement at most twice a second while the user drags/resizes
            if this.last_bounds_save.elapsed() > std::time::Duration::from_millis(500) {
                this.last_bounds_save = std::time::Instant::now();
                crate::save_window_bounds(window);
            }
        }));
        // "Background play" off: pause when the window is minimized, resume when restored
        // a hold-for-2x can't outlive the window losing focus (the key/button release goes elsewhere)
        subs.push(cx.observe_window_activation(window, |this: &mut Self, window, cx| {
            if window.is_window_active() {
                super::history::refresh_current(cx, false);
            } else {
                this.space_down = false;
                player(cx).update(cx, |p, cx| {
                    p.end_boost();
                    cx.notify();
                });
            }
        }));
        subs.push(window.observe_window_visibility({
            let paused_by_us = std::rc::Rc::new(std::cell::RefCell::new(Vec::<WeakEntity<Player>>::new()));
            move |vis, window, cx| {
                if !vis.is_visible() {
                    if store::settings_snapshot().background_play || !window_minimized(window) {
                        return;
                    }
                    let pip = crate::ui::pip::owner(cx);
                    for player in tab_players(cx) {
                        let playback = player.read(cx);
                        if pip.as_ref() == Some(&player) || playback.paused || playback.video.is_none() { continue; }
                        player.update(cx, |p, cx| p.set_paused(true, cx));
                        paused_by_us.borrow_mut().push(player.downgrade());
                    }
                } else {
                    let paused = std::mem::take(&mut *paused_by_us.borrow_mut());
                    for player in paused.into_iter().filter_map(|player| player.upgrade()) {
                        player.update(cx, |p, cx| {
                            if p.video.is_some() { p.set_paused(false, cx); }
                        });
                    }
                }
            }
        }));
        subs.push(cx.observe_window_appearance(window, |_, window, cx| {
            if store::settings_snapshot().theme == "system" {
                apply_theme(Some(window), cx);
            }
        }));
        window.on_window_should_close(cx, |window, _| {
            crate::save_window_bounds(window);
            !hide_to_tray(window)
        });
        let mini_view = cx.new(|cx| PlayerView::new(p.clone(), true, cx));
        super::music::init(cx);
        let music_bar = cx.new(super::music::MusicBar::new);
        subs.push(cx.observe_global::<super::music::MusicMode>(|_, cx| cx.notify()));
        let main_view = cx.new(|cx| PlayerView::new(p.clone(), false, cx));
        let preview_view = cx.new(crate::player::preview::PreviewView::new);
        let images = crate::ui::image_cache::init(cx);
        // re-render (to add or drop the preview layer) only when a preview starts or ends
        subs.push(cx.subscribe(&crate::player::preview::preview(cx), |this, _, event, cx| {
            if matches!(event, crate::player::preview::PreviewEvent::TargetChanged) {
                // Repaint the cached page once so the hovered thumbnail records its bounds.
                App::notify(cx, this.page.entity_id());
            }
            cx.notify();
        }));
        cx.set_global(crate::ui::slot::PlayerSlot::default());
        cx.set_global(crate::ui::slot::MiniSlot::default());
        cx.set_global(crate::ui::slot::PageClip::default());
        // a YouTube link passed on the command line opens directly
        let arg_route = route_from_link(&std::env::args().nth(1).unwrap_or_default());
        let start = arg_route.unwrap_or_else(|| match store::settings_snapshot().start_page.as_str() {
            "subscriptions" => Route::Subscriptions,
            "history" => Route::History,
            _ => Route::Home,
        });
        crate::perf::mark("app shell");
        let page = build_page(&start, window, cx);
        super::history::refresh_current(cx, false);
        cx.spawn(async move |this, cx| loop {
            cx.background_executor().timer(super::history::REFRESH_INTERVAL).await;
            if this.update(cx, |_, cx| super::history::refresh_current(cx, false)).is_err() {
                break;
            }
        }).detach();
        crate::perf::mark("start page");
        crate::updater::check_on_startup(cx);
        if let Route::Search(q) = &start {
            let q = q.clone();
            search.update(cx, |st, cx| st.set_value(q, window, cx));
        }
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        // keep the local subscription list (sidebar, local feed) in step with the
        // account: immediately when it's empty, otherwise once a day
        if crate::api::auth::signed_in() {
            // only the TV sign-in can read the account's searches
            if crate::api::auth::tv_signed_in() {
                cx.spawn(async move |_, _| {
                    let _ = blocking(crate::api::auth::sync_search_history).await;
                }).detach();
            } else if crate::api::web::account().is_some_and(|a| a.avatar.is_none()) {
                // browser sign-ins saved before the picture was kept
                cx.spawn(async move |this, cx| {
                    if blocking(crate::api::web::refresh_account).await.is_ok() {
                        let _ = this.update(cx, |_, cx| cx.notify());
                    }
                }).detach();
            }
            let last = store::kv_get("subs_synced_at").and_then(|s| s.parse::<i64>().ok()).unwrap_or(0);
            if store::subscriptions().is_empty() || crate::api::json::now() - last > 24 * 3600 {
                cx.spawn(async move |this, cx| {
                    let res = blocking(crate::api::auth::sync_subscriptions).await;
                    if res.is_ok() {
                        store::kv_set("subs_synced_at", &crate::api::json::now().to_string());
                    }
                    let _ = this.update(cx, |_, cx| cx.notify());
                })
                .detach();
            }
        }
        let pinned_routes: Vec<Route> = store::kv_get("pinned_tabs")
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default();
        let mut tabs: Vec<Tab> = Vec::new();
        let independent_tab_playback = store::settings_snapshot().independent_tab_playback;
        let mut next_tab_id = 1u64;
        for r in pinned_routes.into_iter().take(MAX_TABS.saturating_sub(1)) {
            tabs.push(Tab::new(next_tab_id, r, true));
            next_tab_id += 1;
        }
        let active_tab = tabs.len();
        let mut first = Tab::new(next_tab_id, start.clone(), false);
        if independent_tab_playback { first.player = Some(p.clone()); }
        tabs.push(first);
        next_tab_id += 1;
        Self {
            tabs,
            active_tab,
            next_tab_id,
            independent_tab_playback,
            had_video: false,
            route: start,
            page,
            history: Vec::new(),
            forward: Vec::new(),
            search,
            suggestions: Vec::new(),
            history_suggestions: Vec::new(),
            show_suggestions: false,
            suggestion_serial: 0,
            suggestion_task: None,
            sel_suggestion: None,
            mini_view,
            music_bar,
            mini_geom: load_mini_geom(),
            mini_drag: None,
            mini_dragged: false,
            main_view,
            player_observer,
            preview_view,
            images,
            shown_video: None,
            sidebar_cache: None,
            last_bounds_save: std::time::Instant::now(),
            dialog: None,
            yt_playlists: None,
            yt_playlist_session: None,
            favorite_membership: None,
            yt_saved: Default::default(),
            dialog_input,
            focus,
            pending_watch_sync: None,
            login: LoginFlow::default(),
            web_login: WebLoginFlow::default(),
            reload_page: false,
            drawer_open: false,
            subs_expanded: false,
            dl_panel: false,
            nav_serial: 0,
            space_down: false,
            _subs: subs,
        }
    }
}

impl Render for AppView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        crate::perf::add(&crate::perf::APP_RENDERS, 1);
        CONTROL_RECTS.with(|r| r.borrow_mut().0.clear());
        {
            static FIRST: std::sync::Once = std::sync::Once::new();
            FIRST.call_once(|| crate::perf::mark("first frame"));
        }
        if std::mem::take(&mut self.reload_page) {
            // account changed: feeds that depend on it are rebuilt (the watch page keeps playing)
            if matches!(self.route, Route::Home | Route::Subscriptions | Route::Channels) {
                self.page = build_page(&self.route, window, cx);
            }
        }
        self.sync_account_playlists(cx);
        self.sync_favorite_membership(cx);
        if let Some(id) = self.pending_watch_sync.take()
            && let Route::Watch { id: cur, playlist, .. } = &self.route
                && *cur != id {
                    self.nav_serial += 1;
                    crate::ui::image_cache::on_navigate(cx);
                    let r = Route::Watch { id, playlist: playlist.clone(), start: None };
                    let page = build_page(&r, window, cx);
                    let old = std::mem::replace(&mut self.route, r);
                    let old_page = std::mem::replace(&mut self.page, page);
                    self.history.push((old, old_page));
                    if self.history.len() > 40 {
                        self.history.remove(0);
                    }
                    self.forward.clear();
                    window.set_window_title(&format!("{} - Aspectus", self.route.title()));
                }
        let p = pal(cx);
        let scale = store::settings_snapshot().ui_scale.clamp(0.75, 1.5);
        if (f32::from(window.rem_size()) - 16.0 * scale).abs() > 0.01 {
            window.set_rem_size(px(16.0 * scale));
        }
        let is_watch = matches!(self.route, Route::Watch { .. });
        let is_shorts = matches!(self.route, Route::Shorts(_));
        // only on a change: writing a global notifies its observers, this view among them
        let vp = window.viewport_size();
        let ui = *cx.global::<UiState>();
        if ui.viewport != vp || ui.shorts != is_shorts {
            let ui = cx.global_mut::<UiState>();
            ui.viewport = vp;
            ui.shorts = is_shorts;
        }
        let fullscreen = ui.fullscreen && (is_watch || is_shorts);
        let mut root = div()
            .image_cache(self.images.clone())
            .id("app-root")
            .track_focus(&self.focus)
            .key_context("Aspectus")
            .size_full()
            .relative()
            .flex()
            .flex_col()
            .bg(p.bg)
            .text_color(p.text)
            .font_family(".SystemUIFont")
            .capture_key_down(cx.listener(Self::capture_fullscreen_escape))
            .on_key_down(cx.listener(Self::on_key))
            .on_key_up(cx.listener(Self::on_key_up))
            .on_mouse_down(
                MouseButton::Navigate(NavigationDirection::Back),
                cx.listener(|this, _, window, cx| this.back(window, cx)),
            )
            .on_mouse_down(
                MouseButton::Navigate(NavigationDirection::Forward),
                cx.listener(|this, _, window, cx| this.forward(window, cx)),
            );
        if !is_shorts {
            crate::player::shorts_preload::clear();
        }
        let page_id = self.page.entity_id();
        let clip = cx.global::<crate::ui::slot::PageClip>().0.clone();
        let page_area = div()
            .relative()
            .overflow_hidden()
            // the players drawn over this area (by `Shell`) are clipped to it
            .child(canvas(move |b, _, _| clip.set(Some(b)), |_, _, _, _| {}).absolute().size_full())
            // Measure inside the page's px_6 gutters before the cached page lays out its cards.
            .child(
                canvas(
                    move |bounds, _, cx| {
                        let width = bounds.size.width;
                        if cx.global::<UiState>().content_width != width {
                            cx.global_mut::<UiState>().content_width = width;
                            cx.notify(page_id);
                        }
                    },
                    |_, _, _, _| {},
                )
                .absolute()
                .left_6()
                .right_6()
                .top_0()
                .h_0(),
            )
            .child(
                // each newly shown page fades in; the animation stops after 160 ms
                div()
                    .size_full()
                    .child(self.page.clone().cached(StyleRefinement::default().size_full()))
                    .with_animation(
                        SharedString::from(format!("page-in-{}", self.page.entity_id())),
                        Animation::new(std::time::Duration::from_millis(160)).with_easing(ease_out_quint()),
                        |d, t| d.opacity(0.35 + 0.65 * t),
                    ),
            );
        if fullscreen {
            root = root.child(page_area.size_full());
        } else {
            let sidebar = if is_watch {
                // on watch pages the sidebar is an overlay drawer (like YouTube)
                None
            } else {
                Some(self.render_sidebar(cx))
            };
            root = root.child(self.render_topbar(window, cx)).children(self.render_tabs(cx)).child(
                div()
                    .flex()
                    .flex_1()
                    .min_h_0()
                    .children(sidebar)
                    .child(page_area.flex_1().min_w_0().h_full()),
            );
            // Shorts keep their own player
            if super::music::on(cx) && !is_shorts {
                root = root.child(self.music_bar.clone());
            }
            {
                // a smaller window keeps the mini player on screen
                let vp = window.viewport_size();
                self.mini_geom = clamp_mini(self.mini_geom, vp.width.into(), vp.height.into());
            }
            root = root.children(self.render_mini_player(cx)).children(self.render_mini_drag(cx));
            // deferred: drawn above the player, which `Shell` draws over this view
            root = root.children(self.render_drawer(cx).map(deferred));
        }
        root = root.children(self.render_dl_panel(cx));
        root = root.children(self.render_menu(cx)).children(self.render_dialog(cx)).child(deferred(self.render_toasts(cx)).with_priority(5));
        root
    }
}

/// Maximizes, or restores a maximized window.
pub fn toggle_maximize(window: &mut Window) {
    if cfg!(target_os = "linux") || !window.is_maximized() {
        window.zoom_window();
        return;
    }
    #[cfg(windows)]
    {
        use raw_window_handle::{HasWindowHandle, RawWindowHandle};
        #[link(name = "user32")]
        unsafe extern "system" {
            fn ShowWindowAsync(hwnd: isize, cmd: i32) -> i32;
        }
        if let Ok(h) = HasWindowHandle::window_handle(&*window)
            && let RawWindowHandle::Win32(w) = h.as_raw() {
                const SW_RESTORE: i32 = 9;
                unsafe { ShowWindowAsync(w.hwnd.get(), SW_RESTORE) };
            }
    }
}

/// Release notes without their "Download" section (the app installs the update itself).
fn strip_download_section(notes: &str) -> String {
    let mut out = Vec::new();
    let mut skipping = false;
    for line in notes.lines() {
        if line.starts_with("## ") {
            skipping = line.trim_start_matches('#').trim().eq_ignore_ascii_case("download");
        }
        if !skipping {
            out.push(line);
        }
    }
    out.join("\n").trim().to_string()
}

fn hide_to_tray(window: &Window) -> bool {
    #[cfg(windows)]
    { crate::tray::hide(window) }
    #[cfg(not(windows))]
    { let _ = window; false }
}

/// Brings a minimized window back (leaves maximized/normal windows as they are).
pub fn restore_window(window: &mut Window) {
    #[cfg(windows)]
    if crate::tray::restore(window) {
        return;
    }
    if !window_minimized(window) {
        return;
    }
    #[cfg(windows)]
    {
        use raw_window_handle::{HasWindowHandle, RawWindowHandle};
        #[link(name = "user32")]
        unsafe extern "system" {
            fn ShowWindowAsync(hwnd: isize, cmd: i32) -> i32;
        }
        if let Ok(h) = HasWindowHandle::window_handle(&*window)
            && let RawWindowHandle::Win32(w) = h.as_raw() {
                const SW_RESTORE: i32 = 9;
                unsafe { ShowWindowAsync(w.hwnd.get(), SW_RESTORE) };
            }
    }
}

/// Empty top-bar space that moves the window (with snap and double-click maximize).
fn drag_gap(id: &'static str) -> Stateful<Div> {
    let gap = div()
        .id(id)
        .relative()
        .h(px(56.))
        .window_control_area(WindowControlArea::Drag)
        .child(control_rect(WindowControlArea::Drag));
    #[cfg(target_os = "linux")]
    let gap = gap.on_mouse_down(MouseButton::Left, |event, window, cx| {
        if event.click_count == 2 {
            toggle_maximize(window);
            cx.stop_propagation();
        }
    });
    gap
}

/// Minimize / maximize / close, drawn in the top bar. The OS handles the clicks
/// (WindowControlArea), so Snap Layouts on the maximize button work as usual.
fn window_controls(maximized: bool, cx: &App) -> impl IntoElement {
    let p = pal(cx);
    let btn = |id: &'static str, icon_name: &'static str, area: WindowControlArea, close: bool| {
        div()
            .id(id)
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .w(px(46.))
            .h(px(56.))
            .relative()
            .text_color(p.text)
            .window_control_area(area)
            .child(control_rect(area))
            .when(close, |d| d.hover(|s| s.bg(rgb(0xc42b1c)).text_color(white())))
            .when(!close, move |d| d.hover(move |s| s.bg(p.hover)))
            .child(icon(icon_name).size_4().text_color(p.text))
            // Handle the click ourselves too: Windows only routes it to the caption button
            // when its hit test caught up with the cursor, which isn't always the case.
            // Stopping propagation keeps Windows from acting on it a second time.
            .on_click(move |_, window, cx| {
                cx.stop_propagation();
                match area {
                    WindowControlArea::Min => {
                        if !hide_to_tray(window) {
                            window.minimize_window();
                        }
                    }
                    WindowControlArea::Max => toggle_maximize(window),
                    WindowControlArea::Close => {
                        crate::save_window_bounds(window);
                        if !hide_to_tray(window) {
                            window.remove_window();
                        }
                    }
                    WindowControlArea::Drag => {}
                }
            })
    };
    div()
        .flex()
        .h_full()
        .self_start()
        .child(btn("win-min", "minus", WindowControlArea::Min, false))
        .child(btn("win-max", if maximized { "copy" } else { "square" }, WindowControlArea::Max, false))
        .child(btn("win-close", "x", WindowControlArea::Close, true))
}

fn build_page(route: &Route, window: &mut Window, cx: &mut App) -> AnyView {
    match route {
        Route::Home => cx.new(|cx| home::HomePage::new(0, window, cx)).into(),
        Route::Explore(i) => cx.new(|cx| home::HomePage::new(i + 1, window, cx)).into(),
        Route::Shorts(id) => cx.new(|cx| shorts::ShortsPage::new(id.clone(), window, cx)).into(),
        Route::Subscriptions => cx.new(|cx| subscriptions::FeedPage::new(window, cx)).into(),
        Route::Channels => cx.new(|cx| subscriptions::ChannelsPage::new(window, cx)).into(),
        Route::History => cx.new(|cx| library::HistoryPage::new(window, cx)).into(),
        Route::Library => cx.new(|cx| library::LibraryPage::new(window, cx)).into(),
        Route::LocalPlaylist(id) => cx.new(|cx| playlist::PlaylistPage::local(*id, window, cx)).into(),
        Route::Playlist(id) => cx.new(|cx| playlist::PlaylistPage::remote(id.clone(), window, cx)).into(),
        Route::Search(q) => cx.new(|cx| search::SearchPage::new(q.clone(), window, cx)).into(),
        Route::Channel(id) => cx.new(|cx| channel::ChannelPage::new(id.clone(), window, cx)).into(),
        Route::Watch { id, playlist, start } => {
            cx.new(|cx| watch::WatchPage::new(id.clone(), playlist.clone(), *start, window, cx)).into()
        }
        Route::Settings => cx.new(|cx| settings::SettingsPage::new(window, cx)).into(),
        Route::Downloads => cx.new(|cx| downloads::DownloadsPage::new(window, cx)).into(),
    }
}

/// Shows a download in the system file manager.
pub fn reveal_in_folder(path: &str, cx: &mut App) {
    let path = std::path::Path::new(path);
    if !path.exists() {
        toast(cx, t("File not found (moved or deleted)"));
        return;
    }
    if path.is_dir() {
        let _ = open::that(path);
        return;
    }
    #[cfg(windows)]
    {
        // SHOpenFolderAndSelectItems can block and run its own message loop (it shows
        // an error dialog when Explorer can't open the folder). That must not happen on
        // GPUI's thread, so it runs on its own thread with its own COM apartment.
        let path = path.to_path_buf();
        let _ = std::thread::Builder::new().name("reveal-in-folder".into()).spawn(move || {
            if !select_in_explorer(&path)
                && let Some(folder) = path.parent() {
                    let _ = open::that(folder);
                }
        });
    }
    #[cfg(not(windows))]
    if let Some(folder) = path.parent() {
        let _ = open::that(folder);
    }
}

#[cfg(windows)]
fn select_in_explorer(path: &std::path::Path) -> bool {
    use std::os::windows::ffi::OsStrExt;
    use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx, CoUninitialize};
    use windows::Win32::UI::Shell::{ILCreateFromPathW, ILFree, SHOpenFolderAndSelectItems};
    use windows::core::PCWSTR;

    let Ok(path) = std::path::absolute(path) else { return false };
    let wide: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
    unsafe {
        let com = CoInitializeEx(None, COINIT_APARTMENTTHREADED).is_ok();
        let item = ILCreateFromPathW(PCWSTR(wide.as_ptr()));
        let ok = !item.is_null() && {
            let result = SHOpenFolderAndSelectItems(item, None, 0);
            ILFree(Some(item));
            result.is_ok()
        };
        if com {
            CoUninitialize();
        }
        ok
    }
}

/// Redraws every built page (current, back and forward history). Pages are cached
/// views, so a settings change (density, corners, columns, accent...) only shows
/// after their entities are notified.
pub fn refresh_all_pages(cx: &mut App) {
    let Some(app) = cx.try_global::<AppHandle>().and_then(|h| h.0.upgrade()) else { return };
    let ids: Vec<EntityId> = {
        let a = app.read(cx);
        [a.page.entity_id(), a.mini_view.entity_id()].into_iter()
            .chain(a.history.iter().map(|(_, v)| v.entity_id()))
            .chain(a.forward.iter().map(|(_, v)| v.entity_id()))
            .chain(a.tabs.iter().flat_map(|t| {
                t.page
                    .iter()
                    .map(|v| v.entity_id())
                    .chain(t.history.iter().map(|(_, v)| v.entity_id()))
                    .chain(t.forward.iter().map(|(_, v)| v.entity_id()))
            }))
            .collect()
    };
    for id in ids {
        cx.notify(id);
    }
    app.update(cx, |_, cx| cx.notify());
    cx.refresh_windows();
}

/// True when the window is minimized (iconic). Elsewhere a hidden window counts as minimized.
fn window_minimized(window: &Window) -> bool {
    #[cfg(windows)]
    {
        if crate::tray::is_hidden(window) {
            return true;
        }
        use raw_window_handle::{HasWindowHandle, RawWindowHandle};
        #[link(name = "user32")]
        unsafe extern "system" {
            fn IsIconic(hwnd: isize) -> i32;
        }
        if let Ok(h) = HasWindowHandle::window_handle(window)
            && let RawWindowHandle::Win32(w) = h.as_raw() {
                return unsafe { IsIconic(w.hwnd.get()) } != 0;
            }
        false
    }
    #[cfg(not(windows))]
    {
        let _ = window;
        true
    }
}

struct MiniDrag {
    resize: bool,
    start: Point<Pixels>,
    right: f32,
    bottom: f32,
    w: f32,
    moved: bool,
}

const MINI_MIN_W: f32 = 260.0;
const MINI_MAX_W: f32 = 960.0;

/// Keeps the mini player (right, bottom, width) inside a vw x vh window.
fn clamp_mini((right, bottom, w): (f32, f32, f32), vw: f32, vh: f32) -> (f32, f32, f32) {
    let w = w.clamp(MINI_MIN_W, MINI_MAX_W).min((vw - 16.0).max(MINI_MIN_W));
    // video plus the title strip
    let h = w * 9.0 / 16.0 + 52.0;
    let right = right.clamp(8.0, (vw - w - 8.0).max(8.0));
    let bottom = bottom.clamp(8.0, (vh - h - 8.0).max(8.0));
    (right, bottom, w)
}

fn load_mini_geom() -> (f32, f32, f32) {
    store::kv_get("mini_geom")
        .and_then(|s| {
            let v: Vec<f32> = s.split(',').filter_map(|x| x.parse().ok()).collect();
            (v.len() == 3).then(|| (v[0], v[1], v[2]))
        })
        .map(|(r, b, w)| (r.max(8.0), b.max(8.0), w.clamp(MINI_MIN_W, MINI_MAX_W)))
        .unwrap_or((16.0, 16.0, 400.0))
}

/// youtube.com's player menu: dark and translucent, rounded, 40 px rows with a
/// 24 px icon, and a switch-like checkbox at the end of on/off rows.
fn player_menu(pos: Point<Pixels>, items: Vec<MenuItem>) -> AnyElement {
    let text = hsla(0., 0., 0.933, 1.);
    let rows = items.into_iter().enumerate().map(move |(i, it)| {
        let act = it.action.clone();
        div()
            .when(it.divider, |d| d.child(div().mx_0().my_1().h(px(1.)).bg(hsla(0., 0., 1., 0.2))))
            .child(
                div()
                    .id(SharedString::from(format!("pm-{i}")))
                    .flex()
                    .items_center()
                    .h(px(40.))
                    .pr(px(15.))
                    .cursor_pointer()
                    .text_size(px(13.))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(text)
                    .hover(|s| s.bg(hsla(0., 0., 1., 0.1)))
                    .child(div().w(px(44.)).flex_none().flex().justify_center().child(icon(it.icon).size(px(20.)).text_color(text)))
                    .child(div().flex_1().pr_4().child(it.label.clone()))
                    .when_some(it.checked, |d, on| d.child(menu_checkbox(on)))
                    .on_click(move |_, window, cx| {
                        cx.set_global(OpenMenu(None));
                        act(window, cx);
                        cx.refresh_windows();
                    }),
            )
    });
    deferred(
        anchored().position(pos).snap_to_window_with_margin(px(8.)).child(
            div()
                .id("ctx-menu")
                .occlude()
                .w(px(270.))
                .py_2()
                .rounded(px(12.))
                // youtube.com blurs what's behind its 60% black; without a blur, a darker fill keeps it readable
                .bg(hsla(0., 0., 0.08, 0.9))
                .on_mouse_down_out(|_, _, cx| {
                    cx.set_global(OpenMenu(None));
                    cx.refresh_windows();
                })
                .children(rows),
        ),
    )
    .with_priority(3)
    .into_any_element()
}

/// youtube.com's on/off checkbox in its menus: a small pill with a knob.
fn menu_checkbox(on: bool) -> impl IntoElement {
    div()
        .flex_none()
        .w(px(34.))
        .h(px(14.))
        .rounded_full()
        .bg(if on { hsla(0., 0., 1., 0.45) } else { hsla(0., 0., 1., 0.3) })
        .relative()
        .child(
            div()
                .absolute()
                .top(px(-3.))
                .when(on, |d| d.right(px(-2.)))
                .when(!on, |d| d.left(px(-2.)))
                .size(px(18.))
                .rounded_full()
                .bg(if on { hsla(0., 0., 1., 1.) } else { hsla(0., 0., 0.75, 1.) })
                .shadow_sm(),
        )
}
