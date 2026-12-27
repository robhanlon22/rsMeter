//! The app and desktop plug-ins use the same GPUI entity.
use crate::Session;
use crate::plot;
use airwindows_gpui::Palette;
use gpui::{
    Context, Div, FontWeight, IntoElement, MouseButton, MouseDownEvent, Render, Role, Window,
    canvas, div, prelude::*, px, rgb,
};
use rs_meter_plot::{Paper, Sweep, TICKS, directions};

const CONTROL_ROW: f32 = 34.;

enum Controls {
    BelowPlot,
    BelowScale,
    Compact { rail: f32, height: f32 },
}

/// The interactive stereo meter. Poll the model on the UI thread at about 30 Hz.
#[derive(Debug)]
pub struct MeterView {
    session: Session,
    sweep: Sweep,
    paused: bool,
    rate: u32,
    accent: Option<u32>,
    footer: f32,
}

impl MeterView {
    /// Open the retained sweep for a single instance.
    pub fn new(session: Session) -> Self {
        let sweep = Sweep::new(&session.monitor);
        Self {
            paused: session.monitor.paused(),
            rate: session.monitor.rate(),
            accent: session.accent(),
            footer: 0.,
            session,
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
        if self.sweep.drain() || paused != self.paused || rate != self.rate || accent != self.accent
        {
            self.paused = paused;
            self.rate = rate;
            self.accent = accent;
            cx.notify();
        }
    }

    /// Clear completed frames and the score, then restore transport following.
    /// The audio-side partial window survives. A WAV stays at its current position.
    pub fn reset(&mut self, cx: &mut Context<'_, Self>) {
        self.session.monitor.clear();
        self.sweep.drain();
        self.session.monitor.follow();
        self.paused = self.session.monitor.paused();
        cx.notify();
    }

    /// Invert transport following. With a free-running source, toggle hold.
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

    fn controls(
        &self,
        width: f32,
        placement: Controls,
        colors: Palette,
        cx: &Context<'_, Self>,
    ) -> Div {
        let stacked = matches!(placement, Controls::BelowScale);
        let score = self.sweep.balance().displayed_score();
        let label = if self.paused { "Resume" } else { "Hold" };
        let value = score.map_or_else(|| "–".to_owned(), |v| v.to_string());
        let button = |id, text: &'static str, width, held| {
            div()
                .id(id)
                .role(Role::Button)
                .aria_label(text)
                .tab_index(if id == "transport" { 0 } else { 1 })
                .cursor_pointer()
                .flex()
                .items_center()
                .justify_center()
                .w(px(width))
                .h(px(28.))
                .when(held, |el| {
                    el.bg(rgb(colors.selected))
                        .text_color(rgb(colors.on_selected))
                })
                .hover(move |style| {
                    if held {
                        style.underline()
                    } else {
                        style.bg(rgb(colors.hover))
                    }
                })
                .focus_visible(move |style| {
                    style
                        .border_2()
                        .border_color(rgb(if held {
                            colors.on_selected
                        } else {
                            colors.focus
                        }))
                        .underline()
                })
                .active(move |style| style.bg(rgb(colors.button)).text_color(rgb(colors.ink)))
        };
        let toggle = |width| {
            button("transport", label, width, self.paused)
                .on_click(cx.listener(|view, _, _, cx| view.toggle(cx)))
                .child(label)
        };
        let reset = |width| {
            button("reset", "Reset", width, false)
                .on_click(cx.listener(|view, _, _, cx| view.reset(cx)))
                .child("Reset")
        };
        // Keep the readout clear of changing signal colors. Both commands
        // remain directly reachable down to the smallest 160 × 80 view.
        if let Controls::Compact { rail, height } = placement {
            let digits = (rail * 0.45).min((height - 48.) * 0.84).max(12.);
            return div()
                .flex_none()
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .w(px(rail))
                .h_full()
                .bg(rgb(colors.rail))
                .font_weight(FontWeight::MEDIUM)
                .text_size(px(13.))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_center()
                        .h(px((height - 48.).min(rail)))
                        .text_color(rgb(colors.accent))
                        .text_size(px(digits))
                        .line_height(px(digits))
                        .font_weight(FontWeight::BOLD)
                        .child(value),
                )
                .child(toggle(rail).h(px(24.)))
                .child(reset(rail).h(px(24.)));
        }
        let mut panel = div()
            .w_full()
            .flex_none()
            .flex()
            .items_center()
            .text_size(px(13.))
            .font_weight(FontWeight::MEDIUM)
            .when(stacked, |el| el.absolute().bottom_0().flex_col())
            .when(!stacked, |el| el.h(px(CONTROL_ROW)).px(px(8.)).gap(px(12.)))
            .child(
                div()
                    .flex()
                    .items_center()
                    .when(stacked, |el| el.w_full().justify_between().px(px(9.)))
                    .when(!stacked, |el| el.gap(px(8.)))
                    .h(px(22.))
                    .child(div().text_color(rgb(colors.secondary)).child("Score"))
                    .child(
                        div()
                            .min_w(px(38.))
                            .text_right()
                            .text_size(px(20.))
                            .font_weight(FontWeight::BOLD)
                            .text_color(rgb(colors.accent))
                            .child(value),
                    ),
            );
        if width >= 400. {
            panel = panel.child(
                div()
                    .when(stacked, |el| el.w_full().pr(px(9.)).text_right())
                    .text_color(rgb(colors.muted))
                    .text_size(px(13.))
                    .line_height(px(16.))
                    .child(format!("{} kHz", self.rate as f32 / 1000.)),
            );
        }
        panel.when(!stacked, |el| el.child(div().flex_1())).child(
            div()
                .flex()
                .child(toggle(66.).when(stacked, |el| el.pl(px(8.)).justify_start()))
                .child(reset(52.).when(stacked, |el| el.pr(px(8.)).justify_end())),
        )
    }

    fn scale(&self, height: f32, width: f32, colors: Palette) -> Div {
        let mut rail = div()
            .flex_none()
            .relative()
            .w(px(width))
            .h_full()
            .border_r_1()
            .border_color(rgb(self.accent.unwrap_or(colors.track)))
            .bg(rgb(colors.rail))
            .overflow_hidden();
        let tone = self.sweep.tone().unwrap_or([1.; 3]);
        let text_size = (height / 49.).clamp(11., 15.);
        let title_size = (height / 46.).clamp(12., 15.);
        for ((lane, title), change) in [(0., "Zero cross"), (200., "Peak"), (400., "Slew")]
            .into_iter()
            .zip(directions(tone))
        {
            let y = lane * height / 600.;
            let sign = match change {
                1 => "+",
                -1 => "−",
                _ => "",
            };
            rail = rail.child(
                div()
                    .absolute()
                    .top(px(y))
                    .left(px(0.))
                    .w_full()
                    .when(lane > 0., |el| {
                        el.border_t_1().border_color(rgb(colors.track))
                    })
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
                            .text_color(rgb(if sign == "+" {
                                colors.accent
                            } else {
                                colors.ink
                            }))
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
                        .text_color(rgb(colors.secondary))
                        .child(label),
                );
            }
        }
        rail
    }
}

impl Render for MeterView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        let colors = Palette::jade(window.appearance());
        let paper = if colors.dark {
            Paper::Dark
        } else {
            Paper::Light
        };
        let viewport = window.viewport_size();
        let width = f32::from(viewport.width);
        let height = f32::from(viewport.height) - self.footer;
        let compact = height < 250. || width < 310.;
        // The last Slew tick with text is at 530/600. When the space below
        // it fits the controls, the plot can use the full height.
        let stacked = width >= 600. && height >= 660.;
        let rail = if compact {
            (width / 3.).round().clamp(66., 122.)
        } else if height >= 580. || width >= 700. {
            122.
        } else {
            98.
        };
        let view = cx.entity();
        let graph = div()
            .id("meter-history")
            .role(Role::Image)
            .aria_label("Zero cross, peak and slew history")
            .aria_value(format!(
                "{} at {} Hz. Score {}",
                if self.paused { "Held" } else { "Running" },
                self.rate,
                self.sweep
                    .balance()
                    .displayed_score()
                    .map_or_else(|| "pending".into(), |score| score.to_string())
            ))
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
                        plot::paint(window, bounds, sweep, compact, paper);
                    },
                )
                .size_full(),
            );
        div()
            .size_full()
            .flex()
            .flex_col()
            .overflow_hidden()
            .bg(rgb(colors.surface))
            .text_color(rgb(colors.ink))
            .child(
                div()
                    .w_full()
                    .flex_1()
                    .flex()
                    .when(compact, |el| {
                        el.child(self.controls(
                            width,
                            Controls::Compact { rail, height },
                            colors,
                            cx,
                        ))
                    })
                    .when(!compact, |el| {
                        let plot_height = if stacked {
                            height
                        } else {
                            height - CONTROL_ROW
                        };
                        el.child(
                            self.scale(plot_height, rail, colors)
                                .when(stacked, |scale| {
                                    scale.child(self.controls(
                                        width,
                                        Controls::BelowScale,
                                        colors,
                                        cx,
                                    ))
                                }),
                        )
                    })
                    .child(graph),
            )
            .when(!compact && !stacked, |el| {
                el.child(self.controls(width, Controls::BelowPlot, colors, cx))
            })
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
            assert!(live.sweep.drain());
        }
        let score = live.sweep.balance().score;
        assert!(score.is_some());
        session.set_size(crate::EditorSize::MIN);
        let mut reopened = MeterView::new(session.clone());
        assert_eq!(reopened.sweep.balance().score, score);
        assert!(!reopened.sweep.drain());
        session.monitor.clear();
        for view in [&mut live, &mut reopened] {
            assert!(view.sweep.drain());
            assert_eq!(view.sweep.sequence(), 0);
            assert_eq!(view.sweep.balance().score, None);
        }
    }
}
