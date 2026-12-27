//! The standalone UI starts after all platform setup has completed.
#![forbid(unsafe_code)]

use crate::input::Input;
use gpui::{
    App, Bounds, Context, Entity, ExternalPaths, FocusHandle, FontWeight, KeyBinding, Menu,
    MenuItem, PathPromptOptions, Render, Role, TitlebarOptions, Window, WindowBounds,
    WindowOptions, actions, div, prelude::*, px, rgb, size,
};
use rs_meter::{Meter, NAME};
use rs_meter_editor::{MeterView, Session};
use std::{path::PathBuf, time::Duration};

const FOOTER: f32 = 42.;

actions!(
    rs_meter,
    [
        /// Open the file picker.
        OpenWav,
        /// Pause or resume measurements.
        Hold,
        /// Clear the display.
        Reset,
        /// Focus the next button.
        Next,
        /// Focus the previous button.
        Previous,
        /// Close the meter window.
        Close,
        /// Exit the standalone app.
        Quit,
    ]
);

struct Standalone {
    focus: FocusHandle,
    view: Entity<MeterView>,
    input: Option<Input>,
    status: String,
    failed: bool,
}

impl Standalone {
    fn new(path: Option<PathBuf>, window: &mut Window, cx: &mut Context<'_, Self>) -> Self {
        let monitor = Meter::default().monitor();
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        cx.observe_window_appearance(window, |app, _, cx| {
            app.view.update(cx, |_, cx| cx.notify());
            cx.notify();
        })
        .detach();
        let mut app = Self {
            focus,
            view: cx.new(|_| MeterView::new(Session::new(monitor)).with_footer(FOOTER)),
            input: None,
            status: "Drop a WAV or start live input".into(),
            failed: false,
        };
        if let Some(path) = path {
            app.start(Input::file(&path), cx);
        }
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(33))
                    .await;
                if this.update(cx, Self::tick).is_err() {
                    break;
                }
            }
        })
        .detach();
        app
    }

    fn tick(&mut self, cx: &mut Context<'_, Self>) {
        self.view.update(cx, |meter, cx| meter.tick(cx));
        if let Some(input) = &self.input
            && let Ok(result) = input.finished.try_recv()
        {
            self.failed = result.is_err();
            self.status = match result {
                Ok(()) => format!("Finished   {}", input.name),
                Err(error) => format!("{error:#}"),
            };
            self.input = None;
            cx.notify();
        }
    }

    fn start(&mut self, input: anyhow::Result<Input>, cx: &mut Context<'_, Self>) {
        self.failed = input.is_err();
        match input {
            Ok(input) => {
                self.status.clone_from(&input.name);
                let session = Session::new(input.monitor.clone());
                self.view = cx.new(|_| MeterView::new(session).with_footer(FOOTER));
                self.input = Some(input);
            }
            Err(error) => self.status = format!("{error:#}"),
        }
        cx.notify();
    }

    fn open(&mut self, cx: &mut Context<'_, Self>) {
        let files = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("Open WAV".into()),
        });
        cx.spawn(async move |this, cx| {
            if let Ok(Ok(Some(paths))) = files.await
                && let Some(path) = paths.first()
            {
                let _ = this.update(cx, |app, cx| app.start(Input::file(path), cx));
            }
        })
        .detach();
    }
}

impl Render for Standalone {
    fn render(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        let colors = airwindows_gpui::Palette::jade(window.appearance());
        let button = |id, text: &'static str| {
            div()
                .id(id)
                .role(Role::Button)
                .aria_label(text)
                .tab_index(if id == "listen" { 2 } else { 3 })
                .cursor_pointer()
                .px(px(6.))
                .h_full()
                .flex()
                .flex_none()
                .items_center()
                .text_color(rgb(colors.ink))
                .font_weight(FontWeight::MEDIUM)
                .hover(move |el| el.text_color(rgb(colors.accent)))
                .focus_visible(move |el| {
                    el.bg(rgb(colors.hover))
                        .text_color(rgb(colors.focus))
                        .underline()
                        .border_2()
                        .border_color(rgb(colors.focus))
                })
                .child(text)
        };
        div()
            .size_full()
            .flex()
            .flex_col()
            .track_focus(&self.focus)
            .on_action(cx.listener(|app, _: &OpenWav, _, cx| app.open(cx)))
            .on_action(cx.listener(|app, _: &Hold, _, cx| app.view.update(cx, MeterView::toggle)))
            .on_action(cx.listener(|app, _: &Reset, _, cx| app.view.update(cx, MeterView::reset)))
            .on_action(|_: &Next, window, cx| window.focus_next(cx))
            .on_action(|_: &Previous, window, cx| window.focus_prev(cx))
            .on_action(|_: &Close, window, _| window.remove_window())
            .on_drop(cx.listener(|app, data: &ExternalPaths, _, cx| {
                if let Some(path) = data.paths().first() {
                    app.start(Input::file(path), cx);
                }
            }))
            .child(div().w_full().flex_1().min_h_0().child(self.view.clone()))
            .child(
                div()
                    .h(px(FOOTER))
                    .w_full()
                    .flex()
                    .flex_none()
                    .items_center()
                    .px(px(12.))
                    .gap(px(12.))
                    .bg(rgb(colors.rail))
                    .border_t_1()
                    .border_color(rgb(colors.track))
                    .text_size(px(13.))
                    .child(
                        button(
                            "listen",
                            if self.input.is_some() {
                                "Stop"
                            } else {
                                "Start input"
                            },
                        )
                        .on_click(cx.listener(|app, _, _, cx| {
                            if let Some(input) = app.input.take() {
                                app.status = format!("Stopped   {}", input.name);
                                app.failed = false;
                                cx.notify();
                            } else {
                                app.start(Input::live(), cx);
                            }
                        })),
                    )
                    .child(
                        button("open", "Open WAV")
                            .on_click(cx.listener(|app, _, _, cx| app.open(cx))),
                    )
                    .child(
                        div()
                            .flex_1()
                            .truncate()
                            .text_color(rgb(if self.failed {
                                colors.error
                            } else {
                                colors.secondary
                            }))
                            .child(self.status.clone()),
                    ),
            )
    }
}

pub(super) fn run(path: Option<PathBuf>) {
    gpui_platform::application().run(move |cx: &mut App| {
        cx.on_action(|_: &Quit, cx| cx.quit());
        let (open, close, quit) = if cfg!(target_os = "macos") {
            ("cmd-o", "cmd-w", "cmd-q")
        } else {
            ("ctrl-o", "ctrl-w", "ctrl-q")
        };
        cx.bind_keys([
            KeyBinding::new(open, OpenWav, None),
            KeyBinding::new(close, Close, None),
            KeyBinding::new(quit, Quit, None),
            KeyBinding::new("h", Hold, None),
            KeyBinding::new("r", Reset, None),
            KeyBinding::new("tab", Next, None),
            KeyBinding::new("shift-tab", Previous, None),
        ]);
        cx.set_menus([
            Menu::new(NAME).items([MenuItem::action("Quit rsMeter", Quit)]),
            Menu::new("File").items([
                MenuItem::action("Open WAV…", OpenWav),
                MenuItem::action("Close", Close),
            ]),
            Menu::new("Meter").items([
                MenuItem::action("Hold or Resume", Hold),
                MenuItem::action("Reset", Reset),
            ]),
        ]);
        cx.on_window_closed(|cx, _| cx.quit()).detach();
        let mut initial = size(px(1280.), px(720. + FOOTER));
        if let Some(screen) = cx.primary_display() {
            let available = screen.visible_bounds().size;
            initial.width = initial.width.min(available.width * 0.95);
            initial.height = initial.height.min(available.height * 0.90);
        }
        let bounds = Bounds::centered(None, initial, cx);
        cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                window_min_size: Some(size(px(360.), px(80. + FOOTER))),
                titlebar: Some(TitlebarOptions {
                    title: Some(crate::title().into()),
                    ..Default::default()
                }),
                ..Default::default()
            },
            move |window, cx| cx.new(|cx| Standalone::new(path, window, cx)),
        )
        .detach_and_log_err(cx);
        cx.activate(true);
    });
}
