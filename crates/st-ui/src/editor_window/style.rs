use super::*;
use crate::state::EditorState;
use st_core::transcript::CueStyle;

fn update_style(ed: &mut EditorState, style: Option<CueStyle>, all: bool) {
    let Some(i) = ed
        .selected_index
        .filter(|&i| i < ed.transcript.segments.len())
    else {
        return;
    };
    if !all && ed.transcript.segments[i].style == style {
        return;
    }
    ed.push_undo();
    if all {
        for seg in &mut ed.transcript.segments {
            seg.style = style.clone();
        }
    } else {
        ed.transcript.segments[i].style = style;
    }
    ed.changed();
}

impl SubtitleEditorWindow {
    pub(super) fn caption_preview(seg: &Segment, width: f32, backdrop: bool) -> Div {
        let style = seg.style.clone().unwrap_or_default();
        let anchor = style.alignment.clamp(1, 9) - 1;
        // Keep text legible on a small monitor while retaining proportional sizes.
        let scale = (width / 1920.).max(0.34);
        let size = (style.size.clamp(8, 240) as f32 * scale).max(12.);
        let content = if let Some(tl) = &seg.translated_text {
            format!("{}\n{tl}", seg.text)
        } else {
            seg.text.clone()
        };
        let text = |color| {
            div()
                .font_family(style.font.clone())
                .text_size(px(size))
                .line_height(px(size * 1.25))
                .text_color(color)
                .when(style.bold, |d| d.font_weight(FontWeight::BOLD))
                .when(style.italic, |d| d.italic())
                .when(style.underline, |d| d.underline())
                .when(anchor % 3 == 1, |d| d.text_center())
                .when(anchor % 3 == 2, |d| d.text_right())
                .child(content.clone())
        };
        let mut caption = div().relative().w_full();
        let shadow = style.shadow.min(16) as f32 * scale;
        if shadow > 0. {
            caption = caption.child(
                text(rgba((style.shadow_color << 8) | 0x99))
                    .absolute()
                    .w_full()
                    .left(px(shadow.max(1.)))
                    .top(px(shadow.max(1.))),
            );
        }
        let stroke = style.outline.min(16) as f32 * scale;
        if stroke > 0. {
            let stroke = stroke.max(1.);
            let d = stroke * 0.707;
            for (x, y) in [
                (-stroke, 0.),
                (stroke, 0.),
                (0., -stroke),
                (0., stroke),
                (-d, -d),
                (-d, d),
                (d, -d),
                (d, d),
            ] {
                caption = caption.child(
                    text(rgb(style.outline_color & 0xffffff))
                        .absolute()
                        .w_full()
                        .left(px(x))
                        .top(px(y)),
                );
            }
        }
        div()
            .flex_1()
            .min_h(px(0.))
            .flex()
            .flex_col()
            .overflow_hidden()
            .px(px(30. * scale))
            .py(px(40. * scale))
            .when(anchor < 3, |d| d.justify_end())
            .when((3..6).contains(&anchor), |d| d.justify_center())
            .when(anchor % 3 == 1, |d| d.items_center())
            .when(anchor % 3 == 2, |d| d.items_end())
            .when(anchor.is_multiple_of(3), |d| d.items_start())
            .child(
                div()
                    .w_full()
                    .when(backdrop, |d| {
                        d.bg(rgba(0x000000ba)).px(px(8.)).py(px(4.)).rounded(px(4.))
                    })
                    .child(caption.child(text(rgb(style.color & 0xffffff)))),
            )
    }

    fn change_style(&mut self, cx: &mut Context<Self>, change: impl FnOnce(&mut CueStyle)) {
        {
            let mut s = self.state.lock();
            let ed = &mut s.editor;
            let Some(seg) = ed
                .selected_index
                .and_then(|i| ed.transcript.segments.get(i))
            else {
                return;
            };
            let mut style = seg.style.clone().unwrap_or_default();
            change(&mut style);
            update_style(ed, Some(style), false);
        }
        cx.notify();
    }

    pub(super) fn style_panel(
        &self,
        content: Div,
        t: FluentTheme,
        tr: &Transcript,
        cx: &mut Context<Self>,
    ) -> Div {
        let idx = self.state.lock().editor.selected_index;
        let Some((i, seg)) = idx.and_then(|i| tr.segments.get(i).map(|s| (i, s))) else {
            return content.child("Select a cue in the timeline to edit its style.");
        };
        let c = seg.style.clone().unwrap_or_default();
        let row = || div().flex().items_center().flex_wrap().gap(px(8.));
        let line = |label: &'static str,
                    val: u16,
                    min: u16,
                    max: u16,
                    step: u16,
                    cx: &mut Context<Self>| {
            row()
                .child(div().w(px(82.)).text_color(t.text_secondary).child(label))
                .children([false, true].into_iter().map(|plus| {
                    let id = format!("{label}-{plus}");
                    let button = fluent_btn(t, false)
                        .id(SharedString::from(id))
                        .h(px(26.))
                        .px(px(10.))
                        .child(if plus { "+" } else { "−" })
                        .on_click(cx.listener(move |a, _, _, cx| {
                            a.change_style(cx, |style| {
                                let v = if plus {
                                    val.saturating_add(step)
                                } else {
                                    val.saturating_sub(step)
                                }
                                .clamp(min, max);
                                match label {
                                    "Size" => style.size = v,
                                    "Outline" => style.outline = v as u8,
                                    _ => style.shadow = v as u8,
                                }
                            })
                        }));
                    div()
                        .flex()
                        .items_center()
                        .when(plus, |d| {
                            d.child(div().w(px(46.)).text_center().child(format!("{val} px")))
                        })
                        .child(button)
                }))
        };
        let current_font = c.font.clone();
        let mut grid = div().flex().flex_col().gap(px(4.));
        for row_id in [6u8, 3, 0] {
            grid = grid.child(div().flex().gap(px(4.)).children((1..=3).map(|col| {
                let n = row_id + col;
                div()
                    .id(("cue-position", n as usize))
                    .w(px(44.))
                    .h(px(28.))
                    .rounded(px(4.))
                    .p(px(5.))
                    .border_1()
                    .border_color(if n == c.alignment {
                        t.accent
                    } else {
                        t.border_control
                    })
                    .cursor_pointer()
                    .bg(t.bg_input)
                    .hover(move |d| d.bg(t.bg_control_hover))
                    .flex()
                    .when(row_id == 0, |d| d.items_end())
                    .when(row_id == 3, |d| d.items_center())
                    .when(col == 2, |d| d.justify_center())
                    .when(col == 3, |d| d.justify_end())
                    .child(
                        div()
                            .w(px(12.))
                            .h(px(3.))
                            .rounded(px(1.))
                            .bg(if n == c.alignment {
                                t.accent
                            } else {
                                t.text_secondary
                            }),
                    )
                    .on_click(cx.listener(move |a, _, _, cx| {
                        a.change_style(cx, |style| style.alignment = n)
                    }))
            })));
        }
        let font_picker = combo_trigger(t, c.font.clone(), false)
            .w(px(198.))
            .id("style-font")
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |a, e: &MouseDownEvent, w, cx| {
                    let mut names = w.text_system().all_font_names();
                    names.sort_unstable();
                    names.dedup();
                    let st = a.state.clone();
                    DropdownPopupWindow::open(
                        st.clone(),
                        DropdownRequest {
                            screen_origin: popup_anchor_below_click(w, e.position, 285.),
                            width: 285.,
                            max_height: 360.,
                            searchable: true,
                            options: names
                                .iter()
                                .map(|n| DropdownOption::simple(n, n, n == &current_font))
                                .collect(),
                            on_select: Arc::new(move |font| {
                                let mut s = st.lock();
                                let ed = &mut s.editor;
                                if let Some(seg) = ed
                                    .transcript
                                    .segments
                                    .get(i)
                                    .filter(|_| ed.selected_index == Some(i))
                                {
                                    let mut style = seg.style.clone().unwrap_or_default();
                                    style.font = font;
                                    update_style(ed, Some(style), false);
                                }
                            }),
                        },
                        cx,
                    );
                }),
            );
        content.child(row().child(section_label(t,"CUE STYLE")).child(div().text_color(t.accent).child(format!("{}    ·    Cue {}",tr.track_name,i+1))))
            .child(row().child(section_label(t,"PRESETS")).children(["Classic","High contrast","Cinema","Karaoke"].into_iter().map(|preset|{
                fluent_btn(t,false).id(preset).child(preset).on_click(cx.listener(move |a,_,_,cx| a.change_style(cx,|style|{
                    let alignment=style.alignment;
                    *style=CueStyle{alignment,..Default::default()};
                    match preset {
                        "High contrast"=>{style.size=62;style.bold=true;style.outline=5;style.shadow=3;}
                        "Cinema"=>{style.font="Georgia".into();style.size=54;style.shadow=3;style.color=0xfff1ce;}
                        "Karaoke"=>{style.bold=true;style.size=60;style.color=0xffdf51;style.outline=4;style.outline_color=0x23243a;}
                        _=>{}
                    }
                })))
            })))
            .child(group_box(t).bg(t.bg_input).flex().flex_col().gap(px(12.))
                .child(row()
                    .child(font_picker)
                    .children([("Bold",c.bold),("Italic",c.italic),("Underline",c.underline)].into_iter().map(|(label,on)|{
                        fluent_btn(t,on).id(label).child(label).on_click(cx.listener(move|a,_,_,cx|a.change_style(cx,|style|match label {
                            "Bold"=>style.bold = !on,"Italic"=>style.italic = !on,_=>style.underline = !on,
                        })))
                    })))
                .children([("Text",c.color),("Outline",c.outline_color),("Shadow",c.shadow_color)].into_iter().map(|(label,selected)| {
                    row().child(div().w(px(82.)).text_color(t.text_secondary).child(label))
                        .children([0x000000,0x23243a,0xffffff,0xffdf51,0xff9c57,0xff8baf,0xc5adff,0x75dfff,0x77edbd].into_iter().map(|color|{
                            div().id(SharedString::from(format!("style-{label}-{color}"))).size(px(22.)).rounded_full().border_2()
                                .flex().items_center().justify_center()
                                .border_color(if selected==color{t.accent}else{t.border_control}).bg(rgb(color)).cursor_pointer()
                                .when(selected==color,|el|el.child(fluent_icon("check",13.,rgb(if color<0x303030{0xffffff}else{0}))))
                                .on_click(cx.listener(move|a,_,_,cx|a.change_style(cx,|style|match label {
                                    "Text"=>style.color=color,"Outline"=>style.outline_color=color,_=>style.shadow_color=color
                                })))
                        }))
                })))
            .child(row().gap(px(30.)).child(div().flex().flex_col().gap(px(10.)).child(section_label(t,"POSITION")).child(grid))
                .child(div().flex().flex_col().gap(px(8.)).child(section_label(t,"APPEARANCE"))
                    .child(line("Size",c.size,8,240,2,cx)).child(line("Outline",c.outline as u16,0,16,1,cx)).child(line("Shadow",c.shadow as u16,0,16,1,cx))))
            .child(div().h(px(1.)).bg(t.border_subtle))
            .child(row().child(fluent_btn(t,false).id("clear-style").child("Clear cue style").on_click(cx.listener(|a,_,_,cx|{
                update_style(&mut a.state.lock().editor,None,false);cx.notify();
            }))).child(fluent_btn(t,false).id("copy-style").child("Apply style to track").on_click(cx.listener(move|a,_,_,cx|{
                update_style(&mut a.state.lock().editor,Some(c.clone()),true);cx.notify();
            }))))
            .child(div().text_color(t.text_secondary).child("Style applies to both linked lines. ASS keeps the full style. WebVTT keeps emphasis and placement. JSON retains editable tracks. SRT, LRC, TXT, CSV and TSV omit styles. Video opacity and caption background affect only the preview."))
    }
}
