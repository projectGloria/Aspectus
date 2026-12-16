//! The search box: suggestions from history, submitting a query, refreshing the page.
use super::*;

impl AppView {
    pub(super) fn all_suggestions(&self) -> Vec<String> {
        let mut v = self.history_suggestions.clone();
        for s in &self.suggestions {
            if !v.contains(s) {
                v.push(s.clone());
            }
        }
        v.truncate(14);
        v
    }

    pub(super) fn update_suggestions(&mut self, q: String, cx: &mut Context<Self>) {
        self.show_suggestions = true;
        self.sel_suggestion = None;
        self.suggestion_task = None;
        self.suggestions.clear();
        self.history_suggestions.clear();
        self.suggestion_serial += 1;
        let serial = self.suggestion_serial;
        self.suggestion_task = Some(cx.spawn(async move |this, cx| {
            let prefix = q.clone();
            let history = blocking(move || store::search_history(&prefix, if prefix.is_empty() { 10 } else { 4 })).await;
            let applied = this.update(cx, |app, cx| {
                if app.suggestion_serial != serial {
                    return false;
                }
                app.history_suggestions = history;
                cx.notify();
                true
            }).unwrap_or(false);
            if !applied || q.trim().is_empty() || q.contains("youtu") {
                return;
            }
            cx.background_executor().timer(std::time::Duration::from_millis(150)).await;
            let res = blocking_speculative(move || innertube::suggestions(&q).unwrap_or_default()).await;
            let _ = this.update(cx, |app, cx| {
                if app.suggestion_serial == serial {
                    app.suggestions = res;
                    cx.notify();
                }
            });
        }));
        cx.notify();
    }

    pub(super) fn dismiss_suggestions(&mut self, cx: &mut Context<Self>) {
        self.suggestion_task = None;
        self.suggestion_serial += 1;
        self.show_suggestions = false;
        self.sel_suggestion = None;
        cx.notify();
    }

    pub(super) fn select_suggestion(&mut self, index: usize, suggestion: String, window: &mut Window, cx: &mut Context<Self>) {
        self.sel_suggestion = Some(index);
        // set_value leaves the caret at the end without emitting Change, so the
        // current dropdown stays available until the user edits the text.
        self.search.update(cx, |input, cx| input.set_value(suggestion, window, cx));
        cx.notify();
    }

    pub(super) fn on_suggestion_key(&mut self, key: &str, window: &mut Window, cx: &mut Context<Self>) {
        if !self.show_suggestions || !self.search.read(cx).focus_handle(cx).is_focused(window) {
            return;
        }
        let suggestions = self.all_suggestions();
        let n = suggestions.len();
        if n == 0 {
            return;
        }
        if key == "escape" {
            self.dismiss_suggestions(cx);
        } else {
            let index = match (self.sel_suggestion, key) {
                (None, "down") => 0,
                (None, _) => n - 1,
                (Some(i), "down") => (i + 1) % n,
                (Some(i), _) => (i + n - 1) % n,
            };
            self.select_suggestion(index, suggestions[index].clone(), window, cx);
        }
        cx.stop_propagation();
    }

    pub(super) fn submit_search(&mut self, q: String, window: &mut Window, cx: &mut Context<Self>) {
        let q = q.trim().to_string();
        if q.is_empty() {
            return;
        }
        self.dismiss_suggestions(cx);
        self.search.update(cx, |s, cx| s.set_value(q.clone(), window, cx));
        window.focus(&self.focus, cx);
        // Direct links
        if let Some(route) = route_from_link(&q) {
            self.go(route, window, cx);
            return;
        }
        if q.contains("youtube.com/") || q.starts_with('@') {
            let url = if q.starts_with('@') { format!("https://www.youtube.com/{q}") } else { q.clone() };
            let serial = self.nav_serial;
            cx.spawn_in(window, async move |this, cx| {
                let r = blocking(move || innertube::resolve_url(&url)).await;
                let _ = this.update_in(cx, |a, window, cx| {
                    if a.nav_serial != serial {
                        return;
                    }
                    match r {
                        Ok(innertube::ResolvedUrl::Channel(id)) => a.go(Route::Channel(id), window, cx),
                        Ok(innertube::ResolvedUrl::Playlist(id)) => a.go(Route::Playlist(id), window, cx),
                        Ok(innertube::ResolvedUrl::Video(id)) => a.go(Route::Watch { id, playlist: None, start: None }, window, cx),
                        Err(e) => toast(cx, tf!("Could not open link: {0}", crate::ui::friendly_error(&e.to_string()))),
                    }
                });
            })
            .detach();
            return;
        }
        store::search_history_add(&q);
        self.go(Route::Search(q), window, cx);
    }

    /// Reloads the current page (the watch page keeps the player going).
    pub fn refresh(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        cx.set_global(OpenMenu(None));
        if let Route::Watch { id, playlist, .. } = self.route.clone() {
            let t = player(cx).read(cx).time;
            self.route = Route::Watch { id, playlist, start: Some(t) };
        }
        self.page = build_page(&self.route, window, cx);
        cx.notify();
    }

}
