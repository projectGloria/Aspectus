use crate::api::innertube;
use crate::i18n::{t, tf};
use crate::api::types::*;
use crate::store;
use crate::ui::app::{MenuItem, open_menu};
use crate::ui::cards::*;
use crate::ui::widgets::*;
use crate::ui::*;
use gpui_kit::component::input::{Input, InputEvent, InputState};
use std::collections::HashSet;
use std::sync::Arc;

pub struct ChannelPage {
    id: String,
    data: Load<ChannelPage0>,
    tab: usize,
    tab_items: Load<Arc<Vec<Item>>>,
    /// Latest / Popular / Oldest over the grid, like youtube.com
    sort_chips: Vec<crate::api::types::SortChip>,
    continuation: Option<String>,
    consumed_tokens: HashSet<String>,
    loading_more: bool,
    scroll: ListState,
    grid_geometry: (Pixels, usize),
    grid_count: usize,
    grid_source: Option<(Arc<Vec<Item>>, Arc<store::Settings>)>,
    visible_items: Arc<Vec<usize>>,
    search: Entity<InputState>,
    searching: Option<String>,
    serial: u64,
    /// the channel description is shown in full
    about_open: bool,
    _sub: Subscription,
}

#[derive(Clone)]
struct ChannelPage0 {
    info: ChannelItem,
    banner: Option<String>,
    tabs: Vec<ChannelTab>,
}

/// Tabs shown, by kind (see ChannelTab::kind), so channels work in every content language.
const WANTED_TABS: &[&str] = &["featured", "videos", "shorts", "streams", "podcasts", "releases", "playlists", "courses", "shows"];

impl ChannelPage {
    pub fn new(id: String, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let search = cx.new(|cx| InputState::new(window, cx).placeholder(t("Search channel")));
        let sub = cx.subscribe_in(&search, window, |this: &mut Self, st, ev: &InputEvent, _, cx| {
            if let InputEvent::PressEnter { .. } = ev {
                let q = st.read(cx).value().to_string();
                if !q.trim().is_empty() {
                    this.search_channel(q, cx);
                }
            }
        });
        let mut s = Self {
            id,
            data: Load::Loading,
            tab: 0,
            tab_items: Load::Loading,
            sort_chips: Vec::new(),
            continuation: None,
            consumed_tokens: HashSet::new(),
            loading_more: false,
            scroll: ListState::new(1, ListAlignment::Top, px(320.)),
            grid_geometry: (px(0.), 0),
            grid_count: 1,
            grid_source: None,
            visible_items: Arc::default(),
            search,
            searching: None,
            serial: 0,
            about_open: false,
            _sub: sub,
        };
        s.load(cx);
        s
    }

    fn load(&mut self, cx: &mut Context<Self>) {
        let id = self.id.clone();
        cx.spawn(async move |this, cx| {
            // Videos tab first (most useful), header comes with it
            let res = blocking(move || innertube::channel(&id, Some(crate::feed::VIDEOS_TAB))).await;
            let _ = this.update(cx, |this, cx| {
                match res {
                    Ok(cp) => {
                        let tabs: Vec<ChannelTab> = cp
                            .tabs
                            .into_iter()
                            .filter(|t| WANTED_TABS.contains(&t.kind.as_str()))
                            .filter(|t| !(store::settings_snapshot().hide_shorts && t.kind == "shorts"))
                            .collect();
                        this.tab = tabs.iter().position(|t| t.kind == "videos").unwrap_or(0);
                        this.tab_items = Load::Ready(Arc::new(cp.page.items));
                        this.continuation = cp.page.continuation;
                        this.sort_chips = cp.sort_chips;
                        if store::is_subscribed(&cp.info.id) {
                            store::subscribe(&cp.info.id, &cp.info.name, cp.info.avatar.as_deref());
                        }
                        this.data = Load::Ready(ChannelPage0 { info: cp.info, banner: cp.banner, tabs });
                    }
                    Err(e) => this.data = Load::Error(e.to_string()),
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn select_tab(&mut self, idx: usize, cx: &mut Context<Self>) {
        let Some(d) = self.data.ready() else { return };
        let Some(t) = d.tabs.get(idx).cloned() else { return };
        self.tab = idx;
        self.searching = None;
        self.tab_items = Load::Loading;
        self.scroll.scroll_to(ListOffset::default());
        self.sort_chips.clear();
        self.continuation = None;
        self.consumed_tokens.clear();
        self.loading_more = false;
        self.serial += 1;
        let serial = self.serial;
        let id = self.id.clone();
        cx.spawn(async move |this, cx| {
            let res = blocking(move || innertube::channel(&id, t.params.as_deref())).await;
            let _ = this.update(cx, |this, cx| {
                if this.serial != serial {
                    return;
                }
                match res {
                    Ok(cp) => {
                        this.tab_items = Load::Ready(Arc::new(cp.page.items));
                        this.continuation = cp.page.continuation;
                        this.sort_chips = cp.sort_chips;
                    }
                    Err(e) => this.tab_items = Load::Error(e.to_string()),
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    /// Reloads the tab sorted by the chip at `idx`.
    fn select_sort(&mut self, idx: usize, cx: &mut Context<Self>) {
        let Some(token) = self.sort_chips.get(idx).filter(|c| !c.selected).map(|c| c.token.clone()) else { return };
        for (i, c) in self.sort_chips.iter_mut().enumerate() {
            c.selected = i == idx;
        }
        self.tab_items = Load::Loading;
        self.scroll.scroll_to(ListOffset::default());
        self.continuation = None;
        self.consumed_tokens.clear();
        self.loading_more = false;
        self.serial += 1;
        let serial = self.serial;
        let info = self.data.ready().map(|d| d.info.clone());
        cx.spawn(async move |this, cx| {
            let res = blocking(move || innertube::browse_continue(&token)).await;
            let _ = this.update(cx, |this, cx| {
                if this.serial != serial {
                    return;
                }
                match res {
                    Ok(mut p) => {
                        if let Some(info) = &info {
                            for it in p.items.iter_mut() {
                                if let Item::Video(v) = it {
                                    if v.channel_name.is_empty() {
                                        v.channel_name = info.name.clone();
                                    }
                                    v.channel_id.get_or_insert(info.id.clone());
                                    if v.channel_avatar.is_none() {
                                        v.channel_avatar = info.avatar.clone();
                                    }
                                }
                            }
                        }
                        this.tab_items = Load::Ready(Arc::new(p.items));
                        this.continuation = p.continuation;
                    }
                    Err(e) => this.tab_items = Load::Error(e.to_string()),
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    fn search_channel(&mut self, q: String, cx: &mut Context<Self>) {
        self.searching = Some(q.clone());
        self.tab_items = Load::Loading;
        self.scroll.scroll_to(ListOffset::default());
        self.continuation = None;
        self.consumed_tokens.clear();
        self.loading_more = false;
        self.serial += 1;
        let serial = self.serial;
        let id = self.id.clone();
        cx.spawn(async move |this, cx| {
            let res = blocking(move || innertube::channel_search(&id, &q)).await;
            let _ = this.update(cx, |this, cx| {
                if this.serial != serial {
                    return;
                }
                match res {
                    Ok(p) => {
                        this.tab_items = Load::Ready(Arc::new(p.items));
                        this.continuation = p.continuation;
                    }
                    Err(e) => this.tab_items = Load::Error(e.to_string()),
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    fn load_more(&mut self, cx: &mut Context<Self>) {
        let Some(tok) = self.continuation.take() else {
            self.loading_more = false;
            return;
        };
        self.consumed_tokens.insert(tok.clone());
        let serial = self.serial;
        let info = self.data.ready().map(|d| d.info.clone());
        cx.spawn(async move |this, cx| {
            let res = blocking(move || innertube::browse_continue(&tok)).await;
            let _ = this.update(cx, |this, cx| {
                if this.serial != serial {
                    return;
                }
                this.loading_more = false;
                match res {
                    Ok(mut p) => {
                        if let Some(info) = &info {
                            for it in p.items.iter_mut() {
                                if let Item::Video(v) = it {
                                    if v.channel_name.is_empty() {
                                        v.channel_name = info.name.clone();
                                    }
                                    v.channel_id.get_or_insert(info.id.clone());
                                    if v.channel_avatar.is_none() {
                                        v.channel_avatar = info.avatar.clone();
                                    }
                                }
                            }
                        }
                        if let Some(items) = this.tab_items.ready_mut() {
                            this.continuation = append_channel_page(Arc::make_mut(items), p, &this.consumed_tokens);
                        }
                    }
                    Err(_) => this.continuation = None,
                }
                cx.notify();
            });
        })
        .detach();
    }
}

fn append_channel_page(items: &mut Vec<Item>, mut page: Page, consumed_tokens: &HashSet<String>) -> Option<String> {
    fn item_key(item: &Item) -> (std::mem::Discriminant<Item>, &str) {
        let id = match item {
            Item::Video(v) => v.playlist_id.as_deref().unwrap_or(&v.id),
            Item::Channel(c) => &c.id,
            Item::Playlist(p) => &p.id,
        };
        (std::mem::discriminant(item), id)
    }

    let mut seen: HashSet<_> = items.iter().map(item_key).collect();
    // Keep the first occurrence of each item, including overlaps between pages.
    let mut keep = page.items.iter().map(|item| seen.insert(item_key(item))).collect::<Vec<_>>().into_iter();
    page.items.retain(|_| keep.next() == Some(true));
    if page.items.is_empty() {
        return None;
    }
    items.extend(page.items);
    page.continuation.filter(|token| !token.is_empty() && !consumed_tokens.contains(token))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn channel_pagination_keeps_new_items_and_stops_on_repeated_tokens() {
        let video = |id: &str| Item::Video(VideoItem { id: id.into(), ..Default::default() });
        let mut items = vec![video("first")];
        let consumed = HashSet::from(["first-cursor".into(), "current-cursor".into()]);
        let page = Page {
            items: vec![video("first"), video("second"), video("second")],
            continuation: Some("first-cursor".into()),
        };
        assert_eq!(append_channel_page(&mut items, page, &consumed), None);
        assert_eq!(items, vec![video("first"), video("second")]);

        let page = Page { items: vec![video("third")], continuation: Some("new-cursor".into()) };
        assert_eq!(append_channel_page(&mut items, page, &consumed).as_deref(), Some("new-cursor"));

        let page = Page { items: vec![video("third")], continuation: Some("unused-cursor".into()) };
        assert_eq!(append_channel_page(&mut items, page, &consumed), None);
        assert_eq!(items, vec![video("first"), video("second"), video("third")]);
    }
}

impl ChannelPage {
    fn render_header(&self, d: &ChannelPage0, width: Pixels, cx: &mut Context<Self>) -> AnyElement {
        let p = pal(cx);
        let s = store::settings_snapshot();
        let subscribed = store::is_subscribed(&d.info.id);
        let blocked = s.blocked_channels.iter().any(|(i, _)| *i == d.info.id);
        let speed = store::channel_speed(&d.info.id);
        let info2 = d.info.clone();
        let header = div()
            .flex()
            .flex_col()
            .gap_4()
            .when_some(d.banner.clone(), |el, b| {
                el.child(div().w_full().h(width / 6.2).rounded_2xl().overflow_hidden().bg(p.surface).child(img(SharedString::from(b)).size_full().rounded_2xl().object_fit(ObjectFit::Cover)))
            })
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_6()
                    .py_2()
                    .child(avatar(d.info.avatar.as_deref(), px(160.), &d.info.name, cx))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_2()
                            .flex_1()
                            .child(selectable_text(SharedString::from(format!("ch-name-{}", d.info.id)), d.info.name.clone()).text_3xl().font_weight(FontWeight::BOLD).text_color(p.text))
                            .child(
                                selectable_text(
                                    SharedString::from(format!("ch-meta-{}", d.info.id)),
                                    [d.info.handle.clone(), d.info.subscribers_text.clone().filter(|_| !store::settings_snapshot().hide_subscriber_counts), d.info.video_count_text.clone()]
                                        .into_iter()
                                        .flatten()
                                        .collect::<Vec<_>>()
                                        .join(" • "),
                                )
                                .text_sm()
                                .text_color(p.text2),
                            )
                            .when_some(d.info.description.clone().filter(|x| !x.trim().is_empty()), |el, desc| {
                                // two lines unless opened: some channels write pages here
                                let short = clamp_text(desc.trim(), 2, 180);
                                let long = short.is_some();
                                let open = self.about_open;
                                el.child(
                                    div()
                                        .flex()
                                        .flex_col()
                                        .gap_1()
                                        .max_w(px(700.))
                                        .child(div().text_sm().text_color(p.text2).child(if open || !long {
                                            rich_text("ch-about", desc.trim().to_string(), cx)
                                        } else {
                                            selectable_text(SharedString::from(format!("ch-about-short-{}", d.info.id)), short.unwrap_or_default()).into_any_element()
                                        }))
                                        .when(long, |d| {
                                            d.child(
                                                div()
                                                    .id("ch-about-more")
                                                    .text_sm()
                                                    .font_weight(FontWeight::SEMIBOLD)
                                                    .text_color(p.text)
                                                    .cursor_pointer()
                                                    .child(if open { t("Show less") } else { t("Show more") })
                                                    .on_click(cx.listener(|this, _, _, cx| {
                                                        this.about_open ^= true;
                                                        cx.notify();
                                                    })),
                                            )
                                        }),
                                )
                            })
                            .child(
                                div()
                                    .flex()
                                    .gap_2()
                                    .pt_2()
                                    .child(subscribe_button("ch-sub".into(), &d.info, subscribed, cx))
                                    .when_some(speed, |el, sp| el.child(pill("ch-speed", Some("gauge"), tf!("{0}x speed", sp), cx)))
                                    .child(pill("ch-more", Some("ellipsis"), "", cx).w_9().px_0().justify_center().on_click(move |ev, window, cx| {
                                        let info = info2.clone();
                                        let info3 = info2.clone();
                                        let id = info2.id.clone();
                                        let mut items = vec![
                                            MenuItem::new("link", t("Copy channel link"), move |_, cx| {
                                                copy_to_clipboard(format!("https://www.youtube.com/channel/{}", info.id), cx)
                                            }),
                                            MenuItem::new("globe", t("Open on YouTube"), move |_, _| {
                                                let _ = open::that(format!("https://www.youtube.com/channel/{id}"));
                                            }),
                                        ];
                                        if blocked {
                                            items.push(MenuItem::new("circle-check", t("Unblock channel"), move |_, cx| {
                                                let id = info3.id.clone();
                                                store::update_settings(|s| s.blocked_channels.retain(|(i, _)| *i != id));
                                                cx.refresh_windows();
                                            }));
                                        } else {
                                            items.push(MenuItem::new("ban", t("Block channel (hide everywhere)"), move |_, cx| {
                                                let (id, name) = (info3.id.clone(), info3.name.clone());
                                                store::update_settings(|s| s.blocked_channels.push((id, name)));
                                                cx.refresh_windows();
                                            }));
                                        }
                                        if store::speed_reset_available(&info2.id) {
                                            let id = info2.id.clone();
                                            items.push(MenuItem::new("gauge", t("Reset remembered speed"), move |_, cx| {
                                                store::clear_channel_speed(&id);
                                                cx.refresh_windows();
                                            }));
                                        }
                                        open_menu(ev.position(), items, window, cx);
                                    })),
                            ),
                    ),
            );
        let mut tabs = div().flex().items_center().gap_6().border_b_1().border_color(p.border);
        for (i, t) in d.tabs.iter().enumerate() {
            let active = i == self.tab && self.searching.is_none();
            tabs = tabs.child(
                div()
                    .id(SharedString::from(format!("ct-{i}")))
                    .py_3()
                    .text_base()
                    .font_weight(FontWeight::MEDIUM)
                    .cursor_pointer()
                    .text_color(if active { p.text } else { p.text2 })
                    .when(active, |el| el.border_b_2().border_color(p.text))
                    .hover(move |s| s.text_color(p.text))
                    .child(crate::i18n::t(&t.title).to_string())
                    .on_click(cx.listener(move |this, _, _, cx| this.select_tab(i, cx))),
            );
        }
        tabs = tabs.child(
            div()
                .flex()
                .items_center()
                .gap_2()
                .w(px(220.))
                .child(icon("search").size_4().text_color(p.text2))
                .child(Input::new(&self.search).appearance(false).cleanable(true)),
        );
        div().w(width).flex().flex_col().gap_4().pt_4().pb_4().child(header).child(tabs)
            .when(self.searching.is_none() && !self.sort_chips.is_empty(), |d| {
                d.child(div().flex().gap_3().children(self.sort_chips.iter().enumerate().map(|(i, chip_data)| {
                    chip(SharedString::from(format!("ch-sort-{i}")), chip_data.title.clone(), chip_data.selected, cx)
                        .on_click(cx.listener(move |this, _, _, cx| this.select_sort(i, cx)))
                })))
            }).into_any_element()
    }

    fn sync_visible_items(&mut self, shorts: bool) {
        let Some(items) = self.tab_items.ready() else {
            self.grid_source = None;
            self.visible_items = Arc::default();
            return;
        };
        let settings = store::settings_snapshot();
        if self.grid_source.as_ref().is_some_and(|(source, prefs)| Arc::ptr_eq(source, items) && Arc::ptr_eq(prefs, &settings)) {
            return;
        }
        let blocked = settings.blocked_channels.iter().any(|(id, _)| id == &self.id);
        self.visible_items = Arc::new(items.iter().enumerate().filter_map(|(index, item)| {
            let shown = match item {
                Item::Video(video) if blocked && video.channel_id.as_deref() == Some(self.id.as_str()) => {
                    !(settings.hide_shorts && video.is_short)
                        && !(settings.hide_live && video.is_live)
                        && !settings.hidden_videos.iter().any(|(id, _)| id == &video.id)
                }
                Item::Video(video) => !store::is_filtered(video, &settings),
                _ => !shorts,
            };
            shown.then_some(index)
        }).collect());
        self.grid_source = Some((items.clone(), settings));
    }
}

impl Render for ChannelPage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        localize_placeholder(&self.search, "Search channel", window, cx);
        let width = content_width(cx).min(px(1284.));
        let details = match &self.data {
            Load::Loading => return spinner(cx).into_any_element(),
            Load::Error(error) => return error_state(error, cx).into_any_element(),
            Load::Ready(details) => details.clone(),
        };
        let tab_kind = details.tabs.get(self.tab).map(|t| t.kind.as_str()).unwrap_or_default();
        let shorts = tab_kind == "shorts" && self.searching.is_none();
        let show_channel = tab_kind == "featured" || self.searching.is_some();
        self.sync_visible_items(shorts);
        let (columns, card_width) = grid_columns(width, if shorts { 200. } else { 280. }, window.rem_size());
        let row_count = self.visible_items.len().div_ceil(columns);
        let count = row_count + 2;
        let geometry = (width, columns);
        let resized = self.grid_geometry != geometry;
        let previous_count = self.grid_count;
        if previous_count != count {
            let shared = previous_count.min(count).saturating_sub(1);
            self.scroll.splice(shared..previous_count, count - shared);
            self.grid_count = count;
        }
        if resized {
            self.grid_geometry = geometry;
            self.scroll.remeasure();
        } else {
            self.scroll.remeasure_items(0..1);
        }
        if resized || previous_count != count {
            let scroll = self.scroll.clone();
            let entity = cx.entity_id();
            let estimate = card_width * if shorts { 16. / 9. } else { 9. / 16. } + px(110.);
            window.on_next_frame(move |_, cx| {
                scroll.with_uniform_item_height(estimate);
                cx.notify(entity);
            });
        } else {
            let serial = self.serial;
            maybe_load_more(&self.scroll, &mut self.loading_more, self.continuation.is_some(), cx, move |page, cx| {
                if page.serial == serial {
                    page.load_more(cx);
                }
            });
        }
        let items = self.tab_items.ready().cloned();
        let visible = self.visible_items.clone();
        let page = cx.entity().downgrade();
        let status = match &self.tab_items {
            Load::Loading => Load::Loading,
            Load::Error(error) => Load::Error(error.clone()),
            Load::Ready(_) => Load::Ready(()),
        };
        let loading = self.loading_more;
        let scroll = self.scroll.clone();
        let content = list(scroll.clone(), move |index, _, cx| {
            let row = if index == 0 {
                page.update(cx, |page, cx| page.render_header(&details, width, cx))
                    .unwrap_or_else(|_| div().into_any_element())
            } else if index <= row_count {
                let start = (index - 1) * columns;
                let cards = visible[start..(start + columns).min(visible.len())].iter().map(|&index| {
                    let item = &items.as_ref().unwrap()[index];
                    if shorts {
                        shorts_card(item.as_video().unwrap(), card_width, cx)
                    } else {
                        grid_item(item, card_width, show_channel, cx)
                    }
                }).collect();
                grid(cards, width).flex_nowrap().pb(grid_row_gap()).into_any_element()
            } else {
                div().pb_24().child(match &status {
                    Load::Loading => spinner(cx).into_any_element(),
                    Load::Error(error) => error_state(error, cx).into_any_element(),
                    Load::Ready(()) if loading => spinner(cx).into_any_element(),
                    Load::Ready(()) if row_count == 0 => empty_state("video-off", "This channel has no content here", "", cx).into_any_element(),
                    Load::Ready(()) => div().into_any_element(),
                }).into_any_element()
            };
            div().flex().justify_center().px_6().child(div().w(width).child(row)).into_any_element()
        }).absolute().inset_0();
        scroll_viewport("ch-scroll", &scroll, content, window, cx).into_any_element()
    }
}
