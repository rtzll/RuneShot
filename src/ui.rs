use rune::{
    Color, Cursor, Curve, Cx, Drag, Easing, El, Icon, Phase, Shape, SurfaceFit, TextStyle, Tx,
    canvas, col, el, icon, row, spacer, text,
};

use crate::{
    Job, State,
    capture::Mode,
    document::{COLORS, Document, Frame, Mark, Tool, color},
    icons::*,
};

pub const DARK: u32 = 0x141418;
pub const PANEL: u32 = 0x202025;
pub const MUTED: u32 = 0xaaaab4;
pub const ACCENT: u32 = 0xff9868;
const WHITE: u32 = 0xf7f7fa;
const LINE: u32 = 0x39393f;
pub const TITLE: f32 = 46.;
const FOOTER: f32 = 32.;
const PAD: f32 = 14.;

fn type_(value: impl Into<String>, size: f32, weight: f32, rgb: u32) -> El {
    text(value)
        .font(TextStyle::new(size, weight))
        .color(color(rgb))
}
fn label(value: &str) -> El {
    type_(value, 12., 480., WHITE)
}

pub fn button(id: &str, description: &str) -> El {
    row()
        .key(id.to_owned())
        .label(description.to_owned())
        .role("button")
        .focusable(true)
        .cursor(Cursor::Pointer)
        .h(32.)
        .radius(8.)
        .gap(7.)
        .center()
        .hover(Color::WHITE.alpha(0.08))
        .hover_motion(
            Curve::tween(0.10, Easing::EASE),
            Curve::tween(0.14, Easing::EASE),
        )
        .press(Color::BLACK.alpha(0.15))
        .press_motion(Curve::Instant, Curve::tween(0.13, Easing::ENTER))
        .press_scale(0.97)
}

fn symbol(glyph: &'static Icon) -> El {
    icon(glyph, 17.).color(color(WHITE))
}

fn action(id: &str, glyph: &'static Icon, name: &str, help: &str) -> El {
    button(id, name)
        .help(help)
        .px(11.)
        .child(symbol(glyph))
        .child(label(name))
}

fn divider() -> El {
    el().size(1., 20.).fill(color(LINE))
}

fn export_icon(glyph: &'static Icon, complete: bool, size: f32) -> El {
    let glyph = if complete { &CHECK } else { glyph };
    icon(glyph, size)
        .key(glyph.name)
        .color(color(WHITE))
        .transition(rune::Transition::scale(0.94))
        .transition_motion(
            Curve::tween(0.14, Easing::ENTER),
            Curve::tween(0.08, Easing::EASE),
        )
}

fn top(s: &State, inset: f32, w: f32) -> El {
    let bar = row()
        .w_full()
        .h(TITLE)
        .center_y()
        .pl((inset + 9.).max(PAD))
        .pr(12.)
        .gap(4.)
        .window_drag();
    if s.home {
        let mut bar = bar
            .child(icon(&LOGO, 20.).color(color(ACCENT)))
            .child(type_("RuneShot", 14., 650., WHITE))
            .child(spacer());
        if !s.documents.is_empty() {
            bar = bar
                .child(
                    action("recent", &HISTORY, "Recent", "Resume editing")
                        .on_press(|s: &mut State| s.show(false)),
                )
                .child(divider());
        }
        return bar
            .child(
                action("open", &FOLDER, "Open image", "Open a PNG or JPEG  ⌘O")
                    .on_press_tx(State::open),
            )
            .child(
                button("paste", "Paste image")
                    .size(30., 30.)
                    .help("Paste image  ⌘V")
                    .child(symbol(&PASTE))
                    .on_press_tx(State::paste),
            );
    }

    // Only the titlebar takes space away from a single capture.
    let compact = w - inset < 785.;
    let confirmed = s
        .confirmation
        .map(|(job, _)| job)
        .filter(|_| s.busy.is_none());
    let copied = confirmed == Some(Job::Copy);
    let saved = confirmed == Some(Job::Save);
    let mut copy = button("copy", if copied { "Copied" } else { "Copy" })
        .help("Copy image  ⌘C")
        .size(if compact { 32. } else { 76. }, 29.)
        .gap(5.)
        .fill(color(0x36363d))
        .border_gradient(0.5, Color::WHITE.alpha(0.17), Color::WHITE.alpha(0.05))
        .child(export_icon(&COPY, copied, 15.))
        .opacity(if s.busy == Some(Job::Copy) { 0.62 } else { 1. })
        .on_press(State::copy);
    if !compact {
        copy = copy.child(label(if copied { "Copied" } else { "Copy" }));
    }
    bar.child(
        button("new", "New")
            .size(27., 29.)
            .help("New capture  ⌘N")
            .child(symbol(&PLUS))
            .on_press(|s: &mut State| s.show(true)),
    )
    .child(
        button("open", "Open image")
            .size(27., 29.)
            .help("Open image  ⌘O")
            .child(symbol(&FOLDER))
            .on_press_tx(State::open),
    )
    .child(spacer())
    .child(tools(s, w - inset))
    .child(spacer())
    .child(
        button("copy-text", "Copy text")
            .size(30., 29.)
            .help("Copy text  ⇧⌘C · Select words  L · Copy Markdown  ⇧⌘M")
            .child(export_icon(&COPY_TEXT, confirmed == Some(Job::Text), 17.))
            .opacity(if s.busy == Some(Job::Text) { 0.62 } else { 1. })
            .on_press_tx(|s: &mut State, tx| {
                if tx.mods().alt {
                    s.read_words()
                } else {
                    s.copy_text()
                }
            }),
    )
    .child(
        button("save", if saved { "Saved" } else { "Save as PNG" })
            .size(30., 29.)
            .help("Save as PNG  ⌘S")
            .child(export_icon(&SAVE, saved, 17.))
            .opacity(if s.busy == Some(Job::Save) { 0.62 } else { 1. })
            .on_press_tx(State::save),
    )
    .child(copy)
}

fn capture_button(s: &State, mode: Mode, glyph: &'static Icon, title: &'static str) -> El {
    let primary = mode == Mode::Area;
    let desc = if mode == Mode::Screen {
        "Capture the main display"
    } else {
        title
    };
    button(mode.name(), desc)
        .grow(1.)
        .w(0.)
        .h(42.)
        .px(14.)
        .gap(9.)
        .radius(10.)
        .fill(color(if primary { 0x353236 } else { 0x2c2c32 }))
        .border_gradient(0.5, Color::WHITE.alpha(0.17), Color::WHITE.alpha(0.06))
        .on_press(move |s: &mut State| s.capture(mode))
        .child(icon(glyph, 17.).color(color(if primary { ACCENT } else { 0xdadade })))
        .child(type_(title, 13., 490., WHITE))
        .child(spacer())
        .child(type_(
            s.shortcuts.label(match mode {
                Mode::Area => 0,
                Mode::Window => 4,
                _ => 6,
            }),
            12.,
            460.,
            0xc2c2cb,
        ))
}

pub fn marquee(w: f32, h: f32, rect: [f32; 4], size: (u32, u32)) -> El {
    let [x, y, a, b] = rect;
    let tint = color(0x101124).alpha(0.32);
    let mut shape = Shape::new()
        .rect([0., 0., w, y], tint)
        .rect([0., y + b, w, h - y - b], tint)
        .rect([0., y, x, b], tint)
        .rect([x + a, y, w - x - a, b], tint);
    let corners = [[x, y], [x + a, y], [x + a, y + b], [x, y + b]];
    shape = shape.stroke_with(corners, true, 1.3, rune::LineCap::Round, Color::WHITE);
    for [cx, cy] in corners {
        shape = shape
            .rounded_rect([cx - 4.5, cy - 4.5, 9., 9.], 3., Color::BLACK.alpha(0.25))
            .rounded_rect([cx - 3.5, cy - 3.5, 7., 7.], 2., Color::WHITE);
    }
    let badge = el()
        .size(94., 24.)
        .radius(7.)
        .fill(color(DARK).alpha(0.83))
        .center()
        .absolute(
            (x + a / 2. - 47.).clamp(0., (w - 94.).max(0.)),
            (y - 35.).max(4.),
        )
        .child(type_(format!("{} × {}", size.0, size.1), 12., 560., WHITE));
    canvas(shape).absolute(0., 0.).size(w, h).child(badge)
}

fn poster(s: &State, w: f32, h: f32) -> El {
    let (iw, ih) = s.sample.source.size();
    let scale = (w / iw as f32).max(h / ih as f32);
    let left = (w - iw as f32 * scale) * 0.5;
    let top = (h - ih as f32 * scale) * 0.5;
    let mut sample = el()
        .key("sample")
        .size(w, h)
        .radius(15.)
        .clip_rounded(15.)
        .pixels_fit(&s.sample.source, SurfaceFit::Fill)
        .cursor(Cursor::Crosshair)
        .label("Click to edit the sample or drag to crop it")
        .on_drag(move |s: &mut State, d: &mut Drag, _: &mut Tx| {
            if d.cancelled() {
                s.pending = None;
                return;
            }
            let point = [
                ((d.x - left) / scale).clamp(0., iw as f32),
                ((d.y - top) / scale).clamp(0., ih as f32),
            ];
            if d.phase == Phase::Down {
                s.pending = Some(Mark::start(Tool::Crop, 0, 1., point));
            } else if let Some(mark) = &mut s.pending {
                mark.extend(point);
                if d.phase == Phase::Up {
                    let mut doc = s.sample.clone();
                    if d.dx.abs() > 4. && d.dy.abs() > 4. {
                        doc.commit(s.pending.take().unwrap());
                    }
                    s.insert(doc);
                }
            }
        });
    let selected = s
        .pending
        .as_ref()
        .map(Mark::bounds)
        .filter(|r| r.w > 0 && r.h > 0);
    let area = selected.unwrap_or_else(|| {
        let ww = (w * 0.50 / scale).round() as u32;
        let hh = (h * 0.63 / scale).round().min(540.) as u32;
        Frame {
            x: (iw - ww) / 2,
            y: (ih - hh) / 2,
            w: ww,
            h: hh,
        }
    });
    let rect = [
        left + area.x as f32 * scale,
        top + area.y as f32 * scale,
        area.w as f32 * scale,
        area.h as f32 * scale,
    ];
    sample = sample.child(marquee(w, h, rect, (area.w, area.h)));
    if selected.is_none() {
        sample = sample.child(
            action("try", &PEN, "Edit sample", "Open sample in the editor")
                .absolute(w - 130., h - 44.)
                .size(116., 30.)
                .radius(9.)
                .backdrop_blur(8.)
                .fill(color(DARK).alpha(0.63))
                .border_gradient(0.5, Color::WHITE.alpha(0.23), Color::WHITE.alpha(0.08))
                .on_press(|s: &mut State| s.insert(s.sample.clone())),
        );
    }
    sample
}

fn feedback(s: &State) -> Option<El> {
    let value = match s.busy {
        Some(Job::Capture) => "Capturing…",
        Some(Job::Import) => "Opening image…",
        Some(Job::Text) => "Reading text…",
        Some(Job::Save | Job::Copy) => return None,
        None => &s.status,
    };
    (!value.is_empty()).then(|| {
        type_(value, 12., 550., ACCENT)
            .truncate()
            .grow(1.)
            .shrink()
            .help(value)
    })
}

fn home(s: &State, w: f32, h: f32) -> El {
    let modes = row()
        .w_full()
        .gap(9.)
        .child(capture_button(s, Mode::Area, &AREA, "Capture area"))
        .child(capture_button(s, Mode::Window, &WINDOW, "Window"))
        .child(capture_button(s, Mode::Screen, &SCREEN, "Full screen"));
    let mut bottom = row().w_full().h(46.).center_y().gap(8.);
    if let Some(message) = feedback(s) {
        bottom = bottom.child(message)
    } else {
        bottom = bottom
            .child(icon(&DROP, 16.).color(color(MUTED)))
            .child(type_(
                "Drop an image here or paste with ⌘V",
                12.,
                460.,
                MUTED,
            ))
            .child(spacer());
    }
    let options = [0, 3, 5, 10];
    let index = options.iter().position(|&n| n == s.delay).unwrap_or(0);
    let mut delays = row()
        .gap(2.)
        .padding(3.)
        .radius(8.)
        .fill(color(DARK))
        .child(
            el().key("selected-delay")
                .absolute(3. + index as f32 * 38., 3.)
                .size(36., 23.)
                .radius(6.)
                .fill(color(0x3c3c44))
                .frame_motion(Curve::tween(0.17, Easing::ENTER)),
        );
    for n in options {
        let active = s.delay == n;
        let name = if n == 0 {
            "Off".to_string()
        } else {
            format!("{n}s")
        };
        delays = delays.child(
            button(&format!("delay-{n}"), &name)
                .role("radio")
                .checked(active)
                .size(36., 23.)
                .radius(6.)
                .on_press(move |s: &mut State| s.delay = n)
                .child(type_(name, 12., 550., if active { WHITE } else { MUTED })),
        );
    }
    bottom = bottom
        .child(icon(&CLOCK, 16.).color(color(MUTED)))
        .child(type_("Delay", 12., 500., MUTED))
        .child(delays.role("radiogroup").label("Capture delay"));
    col()
        .px(PAD)
        .w_full()
        .child(poster(s, w - 2. * PAD, h - TITLE - 12. - 42. - 46.))
        .child(el().h(12.))
        .child(modes)
        .child(bottom)
}

fn tools(s: &State, available: f32) -> El {
    let (spacing, size, gap) = if available < 746. {
        (0., 21., 2.)
    } else if available < 885. {
        (0., 24., 3.)
    } else {
        (1., 27., 5.)
    };
    let mut strip = row().center().gap(spacing);
    for (tool, glyph) in Tool::ALL.into_iter().zip([
        &ARROW, &NUMBER, &TEXT, &BOX, &OVAL, &PEN, &HIGHLIGHT, &SPOTLIGHT, &PIXELATE, &REDACT,
        &CROP,
    ]) {
        let active = s.tool == tool;
        strip = strip.child(
            button(tool.name(), tool.name())
                .size(size, 30.)
                .fill(if active {
                    color(ACCENT).alpha(0.11)
                } else {
                    Color::TRANSPARENT
                })
                .help(format!(
                    "{} ({}) · {}",
                    tool.name(),
                    tool.shortcut(),
                    tool.hint()
                ))
                .on_press(move |s: &mut State| s.select_tool(tool))
                .child(icon(glyph, 17.).color(color(if active { ACCENT } else { WHITE }))),
        );
    }
    strip = strip.child(el().w(gap)).child(divider()).child(el().w(gap));
    for (i, (name, rgb)) in COLORS.iter().copied().enumerate() {
        let active = s.color == i;
        strip = strip.child(
            button(name, name)
                .size(if available < 746. { 18. } else { 20. }, 20.)
                .radius(13.)
                .help(name)
                .border(
                    1.5,
                    if active {
                        color(rgb)
                    } else {
                        Color::TRANSPARENT
                    },
                )
                .opacity(if s.tool.uses_color() { 1. } else { 0.32 })
                .disabled(!s.tool.uses_color())
                .on_press(move |s: &mut State| s.set_brush(i, s.weight))
                .child(el().size(14., 14.).radius(9.).fill(color(rgb))),
        );
    }
    strip = strip.child(el().w(gap)).child(divider()).child(el().w(gap));
    for (i, name) in ["Thin", "Medium", "Thick"].into_iter().enumerate() {
        let r = [4., 7., 11.][i];
        strip = strip.child(
            button(name, name)
                .size(22., 26.)
                .help(name)
                .opacity(if s.tool.uses_width() { 1. } else { 0.32 })
                .disabled(!s.tool.uses_width())
                .on_press(move |s: &mut State| s.set_brush(s.color, i))
                .fill(if i == s.weight {
                    color(0x38383f)
                } else {
                    Color::TRANSPARENT
                })
                .child(el().size(r, r).radius(r * 0.5).fill(color(WHITE))),
        );
    }
    strip = strip.child(el().w(gap)).child(divider()).child(el().w(gap));
    let doc = s.current();
    for (redo, glyph, name, help, enabled) in [
        (false, &UNDO, "Undo", "Undo  ⌘Z", doc.can_undo()),
        (true, &REDO, "Redo", "Redo  ⇧⌘Z", doc.can_redo()),
    ] {
        strip = strip.child(
            button(name, name)
                .size(27., 28.)
                .disabled(!enabled)
                .help(help)
                .opacity(if enabled { 1. } else { 0.34 })
                .child(symbol(glyph))
                .on_press(move |s: &mut State| {
                    s.edit(if redo { Document::redo } else { Document::undo })
                }),
        );
    }
    strip
}

fn region_controls(s: &State, frame: Frame, scale: f32, w: f32, h: f32) -> Option<El> {
    let selection = &s.selection;
    let hit = selection.adjusting.or(selection.hover);
    let i = hit.map(|hit| hit.index).or(selection.active)?;
    let mark = s.visible_marks().nth(i)?;
    if mark.tool == Tool::Arrow {
        let mut shape = Shape::new();
        for p in &mark.points {
            let [x, y] = frame.map(*p, scale);
            shape = shape
                .rounded_rect([x - 5., y - 5., 10., 10.], 5., Color::WHITE)
                .rounded_rect([x - 3.5, y - 3.5, 7., 7.], 3.5, color(ACCENT));
        }
        return Some(canvas(shape).key("selection").absolute(0., 0.).size(w, h));
    }
    let region = mark.bounds().intersection(frame)?;
    let corners = region.corners().map(|p| frame.map(p, scale));
    let active = selection.active == Some(i);
    let ink = color(ACCENT);
    let mut shape = Shape::new();
    if let Some(x) = selection.guides[0] {
        shape = shape.rect([(x - frame.x as f32) * scale, 0., 1., h], ink)
    }
    if let Some(y) = selection.guides[1] {
        shape = shape.rect([0., (y - frame.y as f32) * scale, w, 1.], ink)
    }
    if !active
        && let Some(index) = selection.active
        && let Some(r) = s.visible_marks().nth(index)?.bounds().intersection(frame)
    {
        // Keep the keyboard target visible when inspecting another region.
        shape = shape.stroke_with(
            r.corners().map(|p| frame.map(p, scale)),
            true,
            1.,
            rune::LineCap::Round,
            ink,
        );
    }
    shape = shape
        .stroke_with(
            corners,
            true,
            2.5,
            rune::LineCap::Round,
            Color::BLACK.alpha(0.35),
        )
        .stroke_with(
            corners,
            true,
            1.,
            rune::LineCap::Round,
            ink.alpha(if active { 1. } else { 0.72 }),
        );
    for (n, [x, y]) in corners.into_iter().enumerate() {
        let radius = if hit.and_then(|hit| hit.corner) == Some(n) {
            5.
        } else if active {
            4.
        } else {
            3.
        };
        for (r, fill) in [
            (radius + 1.5, Color::BLACK.alpha(0.42)),
            (radius + 0.8, Color::WHITE),
            (radius - 0.65, ink),
        ] {
            shape = shape.rounded_rect([x - r, y - r, 2. * r, 2. * r], r, fill);
        }
    }
    Some(canvas(shape).key("selection").absolute(0., 0.).size(w, h))
}

pub fn artwork(s: &State, f: Frame, scale: f32) -> El {
    let doc = s.current();
    let (pw, ph) = (f.w as f32 * scale, f.h as f32 * scale);
    let (iw, ih) = doc.source.size();
    let image = el()
        .pixels(&doc.source)
        .size(iw as f32 * scale, ih as f32 * scale)
        .absolute(-(f.x as f32) * scale, -(f.y as f32) * scale);
    let marks = || s.visible_marks();
    let mut shape = Shape::new();
    let mut layers = Vec::new();
    for (i, m) in marks().enumerate() {
        if s.draft.as_ref().and_then(|d| d.index) == Some(i) {
            continue;
        }
        if let Some(view) = m.label_view(f, scale) {
            layers.push(
                canvas(std::mem::take(&mut shape))
                    .size(pw, ph)
                    .absolute(0., 0.),
            );
            layers.push(view);
        } else {
            shape = m.preview(shape, f, scale)
        }
    }
    for r in crate::effects::shade(f, marks()) {
        let [x, y] = f.map([r.x as f32, r.y as f32], scale);
        shape = shape.rect(
            [x, y, r.w as f32 * scale, r.h as f32 * scale],
            Color::BLACK.alpha(crate::effects::DIM as f32 / 255.),
        );
    }
    let masks = crate::effects::redactions(marks());
    let blocks = marks()
        .filter_map(|m| doc.mosaic(m, f, &masks))
        .map(|(r, grid)| {
            let [x, y] = f.map([r.x as f32, r.y as f32], scale);
            let pixels = rune::Pixels::new();
            pixels.set(grid.width(), grid.height(), grid.into_raw());
            el().pixels(&pixels)
                .image_filter(rune::ImageFilter::Nearest)
                .size(r.w as f32 * scale, r.h as f32 * scale)
                .absolute(x, y)
        });
    el().size(pw, ph)
        .child(image)
        .children(blocks)
        .children(layers)
        .child(canvas(shape).size(pw, ph).absolute(0., 0.))
        .children(s.draft.as_ref().map(|d| d.view(f, scale, pw, ph)))
}
fn editor_menu(s: &mut State, press: rune::PointerPress, tx: &mut Tx) {
    use rune::{PopupItem, PopupMenu};
    if s.busy.is_some() || s.pending.is_some() || s.draft.is_some() {
        return;
    }
    let item = |id, title, key: &str| {
        PopupItem::new(id, title).key_equivalent(key.parse().expect("valid editor shortcut"))
    };
    let menu = PopupMenu::new()
        .item(item("style", "Add Background…", "d"))
        .item(
            item(
                "compare",
                if s.compare.is_some() {
                    "Stop Comparing"
                } else {
                    "Compare with Previous"
                },
                "v",
            )
            .enabled(s.compare.is_some() || s.previous_match().is_some()),
        )
        .separator()
        .item(item("select", "Select Text and Review Redactions", "l"))
        .item(item("text", "Copy All Text", "mod+shift+c"))
        .item(item("markdown", "Copy as Markdown", "mod+shift+m"));
    let generation = s.edit_generation;
    tx.popup_menu(menu, press, move |s: &mut State, picked, tx| {
        if !s.accepts_overlay(generation) {
            return;
        }
        match picked {
            Some("style") => s.begin_style(),
            Some("compare") => s.compare_previous(),
            Some("select") => s.read_words(),
            Some("text") => s.copy_text(),
            Some("markdown") => s.copy_markdown(tx),
            _ => {}
        }
    })
}

fn paper(s: &State, w: f32, h: f32, density: f32) -> El {
    let doc = s.current();
    let f = doc.frame();
    let fit = ((w - 2. * PAD) / f.w as f32).min((h - 2. * PAD) / f.h as f32);
    let scale = fit * s.viewport.zoom;
    let geometry = crate::viewport::Geometry {
        size: [w, h],
        paper: [fit * f.w as f32, fit * f.h as f32],
        actual: 1. / (density * fit),
    };
    let [x, y] = s.viewport.origin(geometry);
    let (pw, ph) = (f.w as f32 * scale, f.h as f32 * scale);
    let mut page = el()
        .key("paper")
        .size(pw, ph)
        .clip_rounded(0.)
        .fill(color(0x34343b))
        .child(artwork(s, f, scale))
        .children(s.compare.as_ref().map(|c| c.view(pw, ph)))
        .children(s.reading.as_ref().map(|r| r.overlay(pw, ph)))
        .cursor(if s.compare.is_some() {
            Cursor::ResizeEw
        } else if s.reading.is_some() {
            Cursor::Text
        } else {
            s.selection.cursor()
        })
        .on_secondary_press(editor_menu)
        .on_pointer_move_local(State::hover_region)
        .on_hover_change(|s: &mut State, over, _| {
            if !over {
                s.selection.hover = None;
            }
        })
        .on_drag(move |s: &mut State, d, tx| {
            if let Some(c) = &mut s.compare {
                c.scrub(d.x, d.w);
                return;
            }
            if let Some(r) = &mut s.reading {
                r.drag(d);
                return;
            }
            if d.clicks == 2 && !d.cancelled() && d.phase == Phase::Up && d.dx.hypot(d.dy) < 4. {
                if let Some(index) = s.selection.active
                    && s.current().edits[index].tool == Tool::Text
                {
                    s.begin_label(s.current().edits[index].clone(), Some(index), tx);
                    return;
                }
                s.clear_selection();
                let zoom = if s.viewport.zoom == 1. {
                    geometry.actual
                } else {
                    1.
                };
                s.viewport.magnify(geometry, [x + d.x, y + d.y], zoom, tx)
            } else {
                s.drag(d, tx)
            }
        });
    if let Some(m) = &s.pending
        && m.tool == Tool::Crop
        && m.valid()
    {
        let Frame { x, y, w, h } = m.bounds();
        let [x, y] = f.map([x as f32, y as f32], scale);
        page = page.child(marquee(
            pw,
            ph,
            [x, y, w as f32 * scale, h as f32 * scale],
            (w, h),
        ));
    }
    el().w_full()
        .h(h)
        .fill(color(DARK))
        .clip_rounded(0.)
        .on_magnify(move |s: &mut State, e, tx| {
            if s.pending.is_some() {
                return false;
            }
            s.viewport
                .magnify(geometry, [e.x, e.y], s.viewport.zoom * (1. + e.delta), tx);
            true
        })
        .on_wheel(move |s: &mut State, e, _| {
            s.pending.is_none() && s.viewport.pan(geometry, [e.dx, e.dy])
        })
        .children(s.viewport.indicator.then(|| {
            el().absolute(w / 2. - 34., h - 44.)
                .paint_order(3)
                .size(68., 26.)
                .center()
                .radius(13.)
                .fill(color(DARK).alpha(0.9))
                .child(label(&format!("{:.0}%", scale * density * 100.)))
        }))
        .child(
            el().absolute(x, y)
                .size(pw, ph)
                .shadow(6., 18., Color::BLACK.alpha(0.38))
                .child(page)
                .children(region_controls(s, f, scale, pw, ph)),
        )
}

fn footer(s: &State) -> Option<El> {
    let n = s.documents.len();
    let message = feedback(s);
    if n == 1 && message.is_none() {
        return None;
    }
    let mut bar = row()
        .w_full()
        .h(FOOTER)
        .px(PAD)
        .center_y()
        .gap(6.)
        .fill(color(DARK));
    if let Some(status) = message {
        bar = bar.child(status)
    } else {
        let doc = s.current();
        let f = doc.frame();
        bar = bar
            .child(type_(
                format!("{}  ·  {} × {} px", doc.label, f.w, f.h),
                11.,
                470.,
                MUTED,
            ))
            .child(spacer());
    }
    if let Some(reading) = &s.reading {
        let count = reading
            .words
            .iter()
            .filter(|w| crate::sensitive::suggest(&w.text))
            .count();
        if count > 0 {
            bar = bar.child(
                button("cover-suggestions", "Redact suggested text")
                    .size(174., 25.)
                    .help("Review orange suggestions first. Detection can miss sensitive text.")
                    .fill(color(ACCENT).alpha(0.14))
                    .child(type_(
                        format!("Redact {count} suggested"),
                        12.,
                        550.,
                        ACCENT,
                    ))
                    .on_press(State::cover_suggestions),
            );
        }
    }
    if n > 1 {
        let nav = |glyph, delta, name, enabled: bool| {
            button(name, name)
                .size(26., 24.)
                .disabled(!enabled)
                .help(name)
                .opacity(if enabled { 1. } else { 0.3 })
                .on_press(move |s: &mut State| s.switch(delta))
                .child(icon(glyph, 14.).color(color(MUTED)))
        };
        bar = bar
            .child(nav(&BACK, 1, "Older capture", s.index + 1 < n))
            .child(
                type_(format!("{} of {n}", n - s.index), 11., 500., MUTED)
                    .help("Browse recent images · V to compare with a matching earlier capture"),
            )
            .child(nav(&NEXT, -1, "Newer capture", s.index > 0));
    }
    Some(bar)
}

pub fn view(s: &State, cx: &mut Cx<State>) -> El {
    let (w, h) = cx.window_size();
    if let Some(style) = s.backdrop {
        return style.view(s, w, h, cx.titlebar_inset());
    }
    let mut root = col()
        .w_full()
        .h_full()
        .fill(color(PANEL))
        .child(top(s, cx.titlebar_inset(), w))
        .on_drop_hover(|s: &mut State, on, _| s.dropping = on)
        .on_drop_files(|s: &mut State, paths, _| {
            s.dropping = false;
            if let Some(path) = paths.first() {
                s.load_path(path.clone());
            }
        });
    root = if s.home {
        root.child(home(s, w, h))
    } else {
        // A temporary message must not resize the canvas under a drawing gesture.
        let history = s.documents.len() > 1;
        let height = h - TITLE - if history { FOOTER } else { 0. };
        let bottom = footer(s).map(|bar| {
            if history {
                bar
            } else {
                bar.absolute(0., h - FOOTER).fill(color(DARK).alpha(0.9))
            }
        });
        root.child(paper(s, w, height, cx.env().scale))
            .children(bottom)
    };
    if s.dropping {
        root = root.child(
            el().absolute(8., 8.)
                .size(w - 16., h - 16.)
                .radius(14.)
                .fill(color(DARK).alpha(0.82))
                .border(2., color(ACCENT))
                .center()
                .child(type_("Drop to edit", 22., 620., WHITE)),
        );
    }
    root
}
