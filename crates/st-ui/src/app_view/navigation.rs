use super::*;

impl SpeechTranslateApp {
    pub fn navigate_to_page(&mut self, page: NavPage, cx: &mut Context<Self>) {
        let anim_cfg = {
            let mut s = self.state.lock();
            s.open_dropdown = None;
            s.config.animations.clone()
        };
        if self.active_page != page {
            self.live_drawer_hovered = false;
            self.active_page = page;
            self.animator
                .trigger_page_switch(page.top_slot_index(), &anim_cfg);
        }
        if page == NavPage::Settings {
            self.load_selected_settings_profiles_into_inputs(cx);
        }
        cx.notify();
    }

    pub fn navigate_to_settings_section(
        &mut self,
        section: SettingsSection,
        cx: &mut Context<Self>,
    ) {
        let anim_cfg = {
            let mut s = self.state.lock();
            self.setting_jump = None;
            s.settings_section = section;
            s.open_dropdown = None;
            s.config.animations.clone()
        };
        if self.active_page != NavPage::Settings {
            self.active_page = NavPage::Settings;
            self.animator.trigger_page_switch(None, &anim_cfg);
        }
        if section == SettingsSection::SpeechAsr {
            let tab = self.state.lock().settings_asr_tab;
            pages::settings::refresh_listing(self, tab, false);
        }
        if section == SettingsSection::TtsS2s {
            let tab = self.state.lock().settings_tts_tab;
            pages::settings_more::refresh_tts_listing(self, tab, false);
        }
        self.animator.trigger_settings_switch(&anim_cfg);
        self.load_selected_settings_profiles_into_inputs(cx);
        cx.notify();
    }

    pub fn toggle_dropdown(&mut self, dd: OpenDropdown, cx: &mut Context<Self>) {
        let (opened, anim_cfg) = {
            let mut s = self.state.lock();
            let now_open = if s.open_dropdown == Some(dd) {
                s.open_dropdown = None;
                false
            } else {
                s.open_dropdown = Some(dd);
                true
            };
            (now_open, s.config.animations.clone())
        };
        if opened {
            self.dropdown_search_input
                .update(cx, |inp, cx| inp.set_value("", cx));
            self.animator.trigger_popup_open(&anim_cfg);
        }
        cx.notify();
    }

    pub fn toggle_settings_sidebar(&mut self, cx: &mut Context<Self>) {
        let next = !self.settings_sidebar_collapsed;
        self.settings_sidebar_collapsed = next;
        self.settings_sidebar_manual_pin = Some(next);
        let anim_cfg = self.state.lock().config.animations.clone();
        self.animator
            .set_settings_sidebar_collapsed(next, &anim_cfg);
        cx.notify();
    }

    pub(super) fn render_nav_item(
        &self,
        t: FluentTheme,
        page: NavPage,
        icon_name: &str,
        label: &str,
        show_static_pill: bool,
        show_label: bool,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let active = self.active_page == page;
        let btn = div()
            .id(SharedString::from(format!("nav-{page:?}")))
            .relative()
            .h(px(34.0))
            .px(if !show_label { px(0.0) } else { px(10.0) })
            .rounded(px(5.0))
            .flex()
            .items_center()
            .justify_center()
            .when(show_label, |d| d.justify_start().gap(px(10.0)))
            .cursor_pointer()
            .when(active, |d| d.bg(t.bg_control))
            .when(!active, |d| d.hover(move |s| s.bg(rgba(0xffffff0a))))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.navigate_to_page(page, cx);
            }))
            .child(fluent_icon(
                icon_name,
                16.0,
                if active {
                    t.text_primary
                } else {
                    t.text_secondary
                },
            ))
            .when(show_label, |d| {
                d.child(
                    div()
                        .text_xs()
                        .whitespace_nowrap()
                        .font_weight(if active {
                            FontWeight::SEMIBOLD
                        } else {
                            FontWeight::NORMAL
                        })
                        .text_color(if active {
                            t.text_primary
                        } else {
                            t.text_secondary
                        })
                        .child(label.to_string()),
                )
            })
            .when(show_static_pill && active, |d| {
                d.child(
                    div()
                        .absolute()
                        .left(px(1.0))
                        .top(px(9.0))
                        .w(px(3.0))
                        .h(px(16.0))
                        .rounded(px(999.0))
                        .bg(t.accent),
                )
            });
        if !show_label {
            with_fluent_tooltip(btn, t, label.to_string(), false)
        } else {
            btn
        }
    }
}
