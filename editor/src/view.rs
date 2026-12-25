//! The same GPUI entity is used in every host format and the standalone app.
use crate::Session;
use crate::plot::{self, BLUE, FACE, INK, ORANGE, Plot, TICKS};
use gpui::{
    Context, Div, FontWeight, IntoElement, MouseButton, MouseDownEvent, PathBuilder, Render, Role,
    Window, canvas, div, point, prelude::*, px, rgb,
};
use rs_meter::{Column, HISTORY, Reader, Scorer};
use std::collections::VecDeque;

#[derive(Debug)]
struct Sweep {
    columns: VecDeque<Column>,
    sequence: u64,
    scorer: Scorer,
}

impl Sweep {
    fn clear(&mut self) {
        self.scorer = Scorer::default();
        self.sequence = 0;
        self.columns.clear();
    }

    fn drain(&mut self, reader: &mut Reader) -> bool {
        let mut changed = false;
        reader.drain(|sample| {
            changed = true;
            if let Some(frame) = sample {
                if self.columns.len() == HISTORY {
                    self.columns.pop_front();
                }
                self.columns.push_back(self.scorer.advance(frame));
                self.sequence += 1;
            } else {
                self.clear();
            }
        });
        changed
    }
}

/// The interactive stereo meter. Poll the model on the UI thread at about 30 Hz.
#[derive(Debug)]
pub struct MeterView {
    session: Session,
    reader: Reader,
    sweep: Sweep,
    paused: bool,
    rate: u32,
    accent: Option<u32>,
    footer: f32,
}

impl MeterView {
    /// Open the retained sweep for a single instance.
    pub fn new(session: Session) -> Self {
        let mut reader = session.monitor.reader();
        let mut sweep = Sweep {
            columns: VecDeque::with_capacity(HISTORY),
            sequence: 0,
            scorer: Scorer::default(),
        };
        sweep.drain(&mut reader);
        Self {
            paused: session.monitor.paused(),
            rate: session.monitor.rate(),
            accent: session.accent(),
            footer: 0.,
            session,
            reader,
            sweep,
        }
    }

    /// Reserve space below the plot for standalone input controls.
    pub fn with_footer(mut self, height: f32) -> Self {
        self.footer = height;
        self
    }

    /// Drain complete windows. Static views (including a held display) need no redraw.
    pub fn tick(&mut self, cx: &mut Context<'_, Self>) {
        let paused = self.session.monitor.paused();
        let rate = self.session.monitor.rate();
        let accent = self.session.accent();
        if self.sweep.drain(&mut self.reader)
            || paused != self.paused
            || rate != self.rate
            || accent != self.accent
        {
            self.paused = paused;
            self.rate = rate;
            self.accent = accent;
            cx.notify();
        }
    }

    /// Clear the retained display and follow transport again.
    pub fn reset(&mut self, cx: &mut Context<'_, Self>) {
        self.session.monitor.clear();
        self.sweep.clear();
        self.session.monitor.follow();
        self.paused = self.session.monitor.paused();
        cx.notify();
    }

    /// Toggle the meter's transport override.
    pub fn toggle(&mut self, cx: &mut Context<'_, Self>) {
        self.session.monitor.toggle();
        self.paused = self.session.monitor.paused();
        cx.notify();
    }

    fn meter_click(&mut self, event: &MouseDownEvent, _: &mut Window, cx: &mut Context<'_, Self>) {
        if event.click_count > 1 {
            self.reset(cx);
        } else {
            self.toggle(cx);
        }
    }

    fn header(&self, width: f32, height: f32, cx: &Context<'_, Self>) -> Div {
        let score = self.sweep.scorer.balance().displayed_score();
        let large = width >= 700.;
        let label = if self.paused { "Resume" } else { "Hold" };
        let score_value = score.map_or_else(|| "–".to_owned(), |v| v.to_string());
        let mut row = div()
            .h(px(height))
            .w_full()
            .flex_none()
            .flex()
            .items_center()
            .px(px(if large { 18. } else { 10. }))
            .gap(px(if large { 14. } else { 8. }))
            .border_b_1()
            .border_color(rgb(self.accent.unwrap_or(0xb7baba)))
            .text_size(px(13.))
            .font_weight(FontWeight::MEDIUM);
        if width >= 400. {
            row = row.child(logo());
        }
        row = row.child(
            div()
                .text_size(px(if large { 26. } else { 18. }))
                .font_weight(FontWeight::BOLD)
                .child(rs_meter::NAME),
        );
        if large {
            row = row.child(separator()).child(
                div()
                    .text_size(px(14.))
                    .font_weight(FontWeight::NORMAL)
                    .child(rs_meter::VENDOR),
            );
        }
        row = row.child(div().flex_1());
        if width >= 480. {
            row = row.child(div().text_color(rgb(0xd2d6d6)).child("SCORE"));
        }
        row = row
            .child(
                div()
                    .w(px(if large { 60. } else { 38. }))
                    .text_center()
                    .text_size(px(if large { 25. } else { 18. }))
                    .font_weight(FontWeight::BOLD)
                    .text_color(rgb(ORANGE))
                    .child(score_value),
            )
            .child(div().flex_1());
        if width >= 600. {
            row = row
                .child(
                    div()
                        .text_color(rgb(0xb5bdbf))
                        .child(format!("{} kHz", self.rate as f32 / 1000.)),
                )
                .child(separator());
        }
        let button = |id, text: &'static str, active| {
            div()
                .id(id)
                .role(Role::Button)
                .aria_label(text)
                .tab_stop(true)
                .cursor_pointer()
                .flex()
                .items_center()
                .justify_center()
                .h(px(30.))
                .px(px(6.))
                .text_color(rgb(if active { ORANGE } else { INK }))
                .hover(|style| style.bg(rgb(0x343a3c)))
                .focus_visible(|style| style.bg(rgb(0x405059)))
                .active(|style| style.text_color(rgb(BLUE)))
        };
        row.child(
            button("transport", label, self.paused)
                .on_click(cx.listener(|view, _, _, cx| view.toggle(cx)))
                .child(label),
        )
        .child(
            button("reset", "Reset", false)
                .on_click(cx.listener(|view, _, _, cx| view.reset(cx)))
                .child("Reset"),
        )
    }

    fn scale(&self, height: f32, width: f32) -> Div {
        let mut rail = div()
            .flex_none()
            .relative()
            .w(px(width))
            .h_full()
            .border_r_1()
            .border_color(rgb(0x767d7e))
            .overflow_hidden();
        let tone = self.sweep.columns.back().map_or([1.; 3], |c| c.tone);
        let text_size = (height / 55.).clamp(10., 14.);
        let title_size = (height / 48.).clamp(10., 14.);
        for (lane, title, component) in
            [(0., "ZERO CROSS", 1), (200., "PEAK", 2), (400., "SLEW", 0)]
        {
            let y = lane * height / 600.;
            let sign = direction(tone, component);
            rail = rail.child(
                div()
                    .absolute()
                    .top(px(y))
                    .left(px(0.))
                    .w_full()
                    .when(lane > 0., |el| el.border_t_1().border_color(rgb(0x808687)))
                    .pt(px(5.))
                    .px(px(9.))
                    .flex()
                    .items_center()
                    .justify_between()
                    .text_size(px(title_size))
                    .font_weight(FontWeight::BOLD)
                    .child(title)
                    .child(
                        div()
                            .text_color(rgb(if sign == "+" { BLUE } else { ORANGE }))
                            .child(sign),
                    ),
            );
            let mut previous = y + title_size + 5.;
            for &(tick, label) in TICKS {
                if tick < lane || tick >= lane + 200. || label.is_empty() {
                    continue;
                }
                let here = tick * height / 600.;
                if here - previous < text_size + 1.
                    || here > (lane + 200.) * height / 600. - text_size * 0.5
                {
                    continue;
                }
                previous = here;
                rail = rail.child(
                    div()
                        .absolute()
                        .top(px(here - text_size * 0.6))
                        .right(px(10.))
                        .text_size(px(text_size))
                        .line_height(px(text_size * 1.2))
                        .text_color(rgb(0xcad0d0))
                        .child(label),
                );
            }
        }
        rail
    }
}

fn separator() -> Div {
    div().flex_none().w(px(1.)).h(px(20.)).bg(rgb(0xa7aeae))
}

fn logo() -> impl IntoElement {
    canvas(
        |_, _, _| {},
        |bounds, _, window, _| {
            for x in [0., 9., 18.] {
                let mut path = PathBuilder::fill();
                let p = |x: f32, y: f32| bounds.origin + point(px(x), px(y));
                path.move_to(p(x, 19.));
                path.line_to(p(x + 10., 0.));
                path.line_to(p(x + 15., 0.));
                path.line_to(p(x + 5., 19.));
                path.close();
                if let Ok(shape) = path.build() {
                    window.paint_path(shape, rgb(ORANGE));
                }
            }
        },
    )
    .flex_none()
    .w(px(33.))
    .h(px(19.))
}

fn direction(tone: [f32; 3], index: usize) -> &'static str {
    let v = tone[index];
    let a = tone[(index + 1) % 3];
    let b = tone[(index + 2) % 3];
    if v < a.min(b) {
        "+"
    } else if v > a.max(b) {
        "−"
    } else {
        ""
    }
}

impl Render for MeterView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        let viewport = window.viewport_size();
        let width = f32::from(viewport.width);
        let height = f32::from(viewport.height) - self.footer;
        let compact = height < 250. || width < 310.;
        let header = if width >= 700. { 52. } else { 40. };
        let rail = if width >= 700. { 122. } else { 98. };
        let view = cx.entity();
        let mut graph = div()
            .flex_1()
            .h_full()
            .relative()
            .overflow_hidden()
            .on_mouse_down(MouseButton::Left, cx.listener(Self::meter_click))
            .child(
                canvas(
                    |_, _, _| {},
                    move |bounds, _, window, cx| {
                        let sweep = &view.read(cx).sweep;
                        Plot::paint(
                            window,
                            bounds,
                            &sweep.columns,
                            sweep.sequence,
                            sweep.scorer.balance(),
                            compact,
                        );
                    },
                )
                .size_full(),
            );
        if compact {
            let value = self.sweep.scorer.balance().displayed_score();
            let tone = self
                .sweep
                .columns
                .back()
                .map_or(rgb(plot::PAPER), |c| plot::color(c.tone));
            let shade = if tone.r * 0.21 + tone.g * 0.72 + tone.b * 0.07 > 0.54 {
                0x111517
            } else {
                INK
            };
            if let Some(v) = value {
                graph = graph.child(
                    div()
                        .absolute()
                        .inset_0()
                        .flex()
                        .items_center()
                        .justify_center()
                        .text_color(rgb(shade))
                        .text_size(px((height * 0.84).min(width * 0.48)))
                        .font_weight(FontWeight::BOLD)
                        .child(v.to_string()),
                );
            }
            if self.paused {
                graph = graph.child(
                    div()
                        .absolute()
                        .top(px(6.))
                        .left(px(8.))
                        .text_color(rgb(shade))
                        .text_size(px(11.))
                        .child("HOLD"),
                );
            }
        }
        div()
            .size_full()
            .flex()
            .flex_col()
            .overflow_hidden()
            .bg(rgb(FACE))
            .text_color(rgb(INK))
            .when(!compact, |el| el.child(self.header(width, header, cx)))
            .child(
                div()
                    .w_full()
                    .flex_1()
                    .flex()
                    .when(!compact, |el| el.child(self.scale(height - header, rail)))
                    .child(graph),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn replay_after_resize_recovers_the_same_score_until_reset() {
        use rs_meter::{Meter, Precision, Transport};

        let mut meter = Meter::default();
        meter.prepare(8_000., Precision::Single).unwrap();
        let session = Session::new(meter.monitor());
        let mut live = MeterView::new(session.clone());
        // Vary the period over more than one full reference sweep.
        for window in 0..1300 {
            meter.process(
                Transport::Free,
                (0..342).map(|i| {
                    let sign = if (i / (2 + window % 37)) % 2 == 0 {
                        1.
                    } else {
                        -1.
                    };
                    [sign * 0.5, -sign * 0.25]
                }),
            );
            assert!(live.sweep.drain(&mut live.reader));
        }
        let score = live.sweep.scorer.balance().score;
        assert!(score.is_some());
        session.set_size(crate::EditorSize::MIN);
        let mut reopened = MeterView::new(session.clone());
        assert_eq!(reopened.sweep.scorer.balance().score, score);
        assert!(!reopened.sweep.drain(&mut reopened.reader));
        session.monitor.clear();
        for view in [&mut live, &mut reopened] {
            assert!(view.sweep.drain(&mut view.reader));
            assert_eq!(view.sweep.sequence, 0);
            assert_eq!(view.sweep.scorer.balance().score, None);
        }
    }

    #[test]
    fn balance_indicators_require_a_unique_extreme() {
        assert_eq!(direction([1.; 3], 0), "");
        assert_eq!(direction([0.2, 0.9, 0.3], 1), "−");
        assert_eq!(direction([0.2, 0.9, 0.3], 0), "+");
        assert_eq!(direction([0.2, 0.9, 0.3], 2), "");
    }
}
