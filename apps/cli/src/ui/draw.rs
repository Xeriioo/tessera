//! Drawing the view, and noting where each clickable thing landed.

use std::time::SystemTime;

use ratatui::{
    Frame,
    layout::{Position, Rect},
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{Paragraph, Wrap},
};
use unicode_width::UnicodeWidthChar as _;

use super::{
    app::{
        App, Ask, Button, Compose, ComposeField, Confirm, Field, Form, Hit, Menu, Modal, Prompt,
        SETTINGS, Setting, SignIn, Tab, Tone, Transfer, tilde,
    },
    dots,
    files::{Marked, Row},
    icons::Mark,
    keys::Action,
    panel,
    stage::Shown,
    theme::{self, accent, muted as dim, strong as bold},
};
use crate::style::{SPINNER, bytes};

const TRACK: usize = 8;

fn cursor() -> Style {
    theme::secondary().add_modifier(Modifier::BOLD)
}

fn fill(frame: &mut Frame<'_>, area: Rect, colour: Color) {
    panel::fill(frame.buffer_mut(), area, colour);
}

/// A list with nothing in it: `note`, under `mark` where there is room.
fn empty(frame: &mut Frame<'_>, area: Rect, note: &str, mark: Mark) {
    let art = area.height >= ART + 4;
    let rows = if art { ART + 2 } else { 1 };
    let at = Rect {
        y: area.y + area.height.saturating_sub(rows) / 2,
        height: rows.min(area.height),
        ..area
    };
    if art {
        dots::still(
            frame.buffer_mut(),
            Rect { height: ART, ..at },
            dots::icon(mark),
            (theme::grey(0.5), theme::raised_rgb()),
        );
    }
    frame.render_widget(
        Line::styled(note.to_owned(), dim()).centered(),
        panel::row(at, rows - 1),
    );
}

/// Cells, from a count that fits in any terminal.
fn cells(count: usize) -> u16 {
    u16::try_from(count).unwrap_or(u16::MAX)
}

fn width_of(text: &str) -> usize {
    text.chars().map(|c| c.width().unwrap_or(0)).sum()
}

/// `text` cut to `width` cells, with `…` where it was cut.
fn fit(text: &str, width: usize) -> String {
    if width_of(text) <= width {
        return text.to_owned();
    }
    let mut out = String::new();
    let mut used = 0;
    for c in text.chars() {
        let w = c.width().unwrap_or(0);
        if used + w + 1 > width {
            break;
        }
        out.push(c);
        used += w;
    }
    out.push('…');
    out
}

/// `text` cut from the left, for paths, whose end is what matters.
fn fit_left(text: &str, width: usize) -> String {
    if width_of(text) <= width {
        return text.to_owned();
    }
    let mut kept: Vec<char> = Vec::new();
    let mut used = 1;
    for c in text.chars().rev() {
        let w = c.width().unwrap_or(0);
        if used + w > width {
            break;
        }
        kept.push(c);
        used += w;
    }
    std::iter::once('…').chain(kept.into_iter().rev()).collect()
}

/// How long ago, coarsely: `now`, `5m`, `3h`, `2d`, or a date.
fn ago(when: SystemTime) -> String {
    let Ok(age) = SystemTime::now().duration_since(when) else {
        return "now".to_owned();
    };
    let seconds = age.as_secs();
    match seconds {
        0..60 => "now".to_owned(),
        60..3_600 => format!("{}m", seconds / 60),
        3_600..86_400 => format!("{}h", seconds / 3_600),
        86_400..2_592_000 => format!("{}d", seconds / 86_400),
        _ => {
            let date = time::OffsetDateTime::from(when).date();
            format!(
                "{}-{:02}-{:02}",
                date.year(),
                u8::from(date.month()),
                date.day()
            )
        }
    }
}

/// An expiry as this machine's clock reads it, `2026-10-26 09:56`; nothing
/// for a share that never expires.
fn when(expires_at: Option<&str>, offset: time::UtcOffset) -> String {
    use time::format_description::well_known::Rfc3339;

    let Some(at) = expires_at.and_then(|at| time::OffsetDateTime::parse(at, &Rfc3339).ok()) else {
        return String::new();
    };
    let at = at.to_offset(offset);
    format!(
        "{}-{:02}-{:02} {:02}:{:02}",
        at.year(),
        u8::from(at.month()),
        at.day(),
        at.hour(),
        at.minute()
    )
}

/// Rows `offset` must move to so `cursor` is among `height` rows.
const fn scrolled(offset: usize, cursor: usize, height: usize) -> usize {
    if height == 0 {
        return 0;
    }
    if cursor < offset {
        cursor
    } else if cursor >= offset + height {
        cursor + 1 - height
    } else {
        offset
    }
}

/// Where the parts of the view go on a screen of some size.
#[derive(Debug, Clone, Copy)]
struct Layout {
    header: Rect,
    /// The panel with the list, and the one laid on it that holds the rows.
    /// None on a small screen, where the list goes from edge to edge.
    panels: Option<(Rect, Rect)>,
    /// What the list is of: a path, a search, the names of its columns.
    label: Rect,
    list: Rect,
    footer: Rect,
    /// Beside the list, on a wide screen: what is picked, and sending it.
    side: Option<Rect>,
}

/// Rows of the panel beside the list, and of its picture.
const SIDE_ROWS: u16 = 18;
const ART: u16 = 7;

impl Layout {
    fn of(area: Rect) -> Self {
        let padding = if area.width >= 84 {
            3
        } else {
            u16::from(area.width >= 50)
        };
        let bounds = panel::inset(area, padding);
        if area.height < 18 {
            return Self {
                header: panel::row(bounds, 0),
                panels: None,
                label: panel::row(bounds, 1),
                list: Rect {
                    y: bounds.y + 2,
                    height: bounds.height - 3,
                    ..bounds
                },
                footer: panel::row(bounds, bounds.height - 1),
                side: None,
            };
        }
        // Tall enough, the sea shows under the panels.
        let sea = if area.height >= 28 {
            area.height / 6
        } else {
            0
        };
        let body = Rect {
            y: bounds.y + 3,
            height: bounds.height - 3 - sea,
            ..bounds
        };
        let side = (area.width >= 104 && body.height >= SIDE_ROWS).then(|| {
            let width = (area.width / 3).clamp(34, 44);
            Rect {
                x: body.right() - width,
                width,
                height: SIDE_ROWS,
                ..body
            }
        });
        let outer = Rect {
            width: side.map_or(body.width, |side| body.width - side.width - 2),
            ..body
        };
        let inner = panel::inset(panel::within(outer), 1);
        let raised = Rect {
            y: inner.y + 1,
            height: inner.height - 2,
            ..inner
        };
        Self {
            header: panel::row(bounds, 1),
            panels: Some((outer, raised)),
            label: panel::row(inner, 0),
            list: panel::within(raised),
            footer: panel::row(inner, inner.height - 1),
            side,
        }
    }
}

pub(crate) fn draw(app: &mut App, frame: &mut Frame<'_>) {
    let area = frame.area();
    fill(frame, area, theme::page());
    let mut hits = Vec::new();
    if area.width < 30 || area.height < 8 {
        frame.render_widget(
            Paragraph::new("Make the terminal larger").wrap(Wrap { trim: true }),
            area,
        );
        app.hits = hits;
        return;
    }
    set_stage(app);
    let layout = Layout::of(area);
    if let Some((outer, raised)) = layout.panels {
        let horizon = area.height * 2 / 5;
        app.stage.draw_sea(
            frame.buffer_mut(),
            Rect {
                y: area.y + horizon,
                height: area.height - horizon,
                ..area
            },
        );
        panel::card(frame.buffer_mut(), outer, theme::base());
        panel::card(frame.buffer_mut(), raised, theme::raised());
    } else {
        fill(frame, layout.list, theme::raised());
    }
    draw_header(app, frame, layout.header, &mut hits);
    match app.tab {
        Tab::Files if app.finder.is_some() => draw_finder(app, frame, &layout, &mut hits),
        Tab::Files => draw_files(app, frame, &layout, &mut hits),
        Tab::Shares => draw_shares(app, frame, &layout, &mut hits),
    }
    if let Some(side) = layout.side {
        draw_side(app, frame, side, &mut hits);
    }
    draw_footer(app, frame, layout.footer, layout.side.is_some(), &mut hits);
    if app.modal.is_some() {
        for cell in &mut frame.buffer_mut().content {
            cell.fg = theme::behind(cell.fg);
            cell.bg = theme::behind(cell.bg);
        }
        draw_modal(app, frame, area, &mut hits);
    }
    if let Some(selection) = app.selection {
        selection.highlight(frame.buffer_mut());
    }
    app.hits = hits;
}

/// `overall` of `all`, from 0 to 1; nothing while there is no telling.
fn part_of(done: u64, all: Option<u64>) -> Option<f32> {
    let all = all.filter(|all| *all > 0)?;
    #[expect(
        clippy::cast_precision_loss,
        clippy::as_conversions,
        reason = "a fraction for drawing, where a few bits of a byte count are no loss"
    )]
    let part = done as f32 / all as f32;
    Some(part.clamp(0.0, 1.0))
}

fn percent_of(part: f32) -> u8 {
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        clippy::as_conversions,
        reason = "a percentage between 0 and 100"
    )]
    let percent = (part.clamp(0.0, 1.0) * 100.0) as u8;
    percent
}

/// How far `transfer` has got as a whole, or its file when the whole is not
/// known.
fn part_done(transfer: &Transfer) -> Option<f32> {
    let progress = transfer.progress.borrow();
    part_of(progress.overall(), progress.all)
        .or_else(|| part_of(progress.done, Some(progress.total)))
}

/// Tells the panels what to show, and moves them on to this frame.
fn set_stage(app: &mut App) {
    // Long enough to see what is being sent before its dots become a number.
    const BEFORE_COUNTING: std::time::Duration = std::time::Duration::from_millis(450);

    let front = match &app.modal {
        Some(Modal::Send(form)) => Some((Shown::Icon(form.icon), 0.0)),
        Some(Modal::Sending(id)) => app
            .transfers
            .iter()
            .find(|transfer| transfer.id == *id)
            .map(|transfer| {
                let part = part_done(transfer).unwrap_or(0.0);
                let counts = transfer.progress.borrow().all.is_some_and(|all| all > 0)
                    && transfer.started.elapsed() > BEFORE_COUNTING;
                let shown = if counts {
                    // As far as the surface has risen, which follows on evenly
                    // where the news of it comes in steps.
                    Shown::Percent(percent_of(app.stage.front.level()))
                } else {
                    Shown::Icon(transfer.mark)
                };
                (shown, part)
            }),
        Some(Modal::Landed { .. }) => Some((Shown::Icon(Mark::Tick), 1.0)),
        Some(Modal::Welcome) => Some((Shown::Icon(Mark::Cloud), 0.0)),
        _ => None,
    };
    let moves = app.stage.moves();
    match front {
        Some((shown, level)) => {
            app.stage.front.show(shown, moves);
            app.stage.front.fill(level);
        }
        None => app.stage.front.clear(),
    }
    let fidgets = app.stage.fidgets();
    let mark = picked(app).mark;
    app.stage.side.show(Shown::Icon(mark), fidgets);
    let sending = !app.transfers.is_empty();
    app.stage.advance(sending);
}

/// What the panel beside the list says of what is picked.
struct Picked {
    mark: Mark,
    name: String,
    detail: String,
    button: (String, Action),
}

fn picked(app: &App) -> Picked {
    let button = |label: &str, action: Action| {
        let hint = app.keymap.hint(action).unwrap_or_default();
        (format!("{label} {hint}"), action)
    };
    if app.tab == Tab::Shares {
        return app.shares.current().map_or_else(
            || Picked {
                mark: Mark::Files,
                name: String::new(),
                detail: String::new(),
                button: button("Copy link", Action::Copy),
            },
            |share| Picked {
                mark: match share.kind.as_deref() {
                    Some("link") => Mark::Link,
                    Some("text") => Mark::Note,
                    _ => match share.files.as_slice() {
                        [one] => Mark::of(one.filename.as_deref().unwrap_or_default()),
                        _ => Mark::Files,
                    },
                },
                name: crate::shares::name(share),
                detail: spaced(&share.code),
                button: button("Copy link", Action::Copy),
            },
        );
    }
    let send = button("Send", Action::Send);
    let mut marked = app.browser.marked();
    match (marked.next(), app.browser.marked_count()) {
        (Some((path, kind)), 1) => {
            return Picked {
                mark: match kind {
                    Marked::Folder => Mark::Folder,
                    Marked::File(_) => Mark::of(&path.to_string_lossy()),
                },
                name: path
                    .file_name()
                    .unwrap_or(path.as_os_str())
                    .to_string_lossy()
                    .into_owned(),
                detail: match kind {
                    Marked::Folder => "Folder".to_owned(),
                    Marked::File(size) => bytes(size),
                },
                button: send,
            };
        }
        (Some(_), count) => {
            return Picked {
                mark: Mark::Files,
                name: format!("{count} selected"),
                detail: marked_parts(app).join(" + "),
                button: send,
            };
        }
        (None, _) => {}
    }
    let entry = app
        .finder
        .is_none()
        .then(|| app.browser.current())
        .flatten()
        .and_then(|row| app.browser.entry(row));
    let Some(entry) = entry else {
        return Picked {
            mark: Mark::Cloud,
            name: "Pick a file or a folder".to_owned(),
            detail: String::new(),
            button: send,
        };
    };
    Picked {
        mark: if entry.is_dir {
            Mark::Folder
        } else {
            Mark::of(&entry.name)
        },
        name: entry.name.clone(),
        detail: if entry.is_dir {
            "Folder".to_owned()
        } else {
            entry.size.map(bytes).unwrap_or_default()
        },
        button: send,
    }
}

/// A code in two halves, as the site spaces it, to read out or type.
fn spaced(code: &str) -> String {
    match (code.len(), code.is_ascii()) {
        (8, true) => {
            let (left, right) = code.split_at(4);
            format!("{left} {right}")
        }
        _ => code.to_owned(),
    }
}

/// Two layers over `area`, the upper one down to and with row `upper`; gives
/// what is inside each.
fn layers(frame: &mut Frame<'_>, area: Rect, upper: u16) -> (Rect, Rect) {
    let top = Rect {
        height: upper,
        ..area
    };
    panel::card(frame.buffer_mut(), area, theme::base());
    panel::card(frame.buffer_mut(), top, theme::raised());
    let lower = Rect {
        y: top.bottom(),
        height: area.height - upper - 1,
        ..area
    };
    (panel::within(top), lower)
}

/// What is picked and a button to send it, beside the list.
fn draw_side(app: &App, frame: &mut Frame<'_>, area: Rect, hits: &mut Hits) {
    let picked = picked(app);
    let (upper, lower) = layers(frame, area, SIDE_ROWS - 4);
    app.stage.draw_surface(
        &app.stage.side,
        frame.buffer_mut(),
        upper,
        theme::raised_rgb(),
    );
    app.stage.side.draw(
        frame.buffer_mut(),
        Rect {
            y: upper.y + 1,
            height: ART,
            ..upper
        },
        (theme::grey(0.86), theme::raised_rgb()),
    );
    let text = panel::inset(upper, 2);
    let width = usize::from(text.width);
    label_on(
        frame,
        panel::row(text, ART + 2),
        &fit(&picked.name, width),
        bold(),
    );
    label_on(
        frame,
        panel::row(text, ART + 3),
        &fit(&picked.detail, width),
        dim(),
    );
    let (label, action) = picked.button;
    let at = panel::inset(Rect { height: 3, ..lower }, 1);
    let style = if picked.name.is_empty() || picked.mark == Mark::Cloud {
        dim().bg(theme::tile())
    } else {
        theme::primary()
    };
    big_button(frame, at, &label, style);
    hits.push((at, Hit::Button(Button::Footer(action))));
}

/// `text` in the middle of `area`, with nothing of a surface showing through
/// or right beside it.
fn label_on(frame: &mut Frame<'_>, area: Rect, text: &str, style: Style) {
    let width = cells(width_of(text));
    if width == 0 || area.is_empty() {
        return;
    }
    let taken = (width + 2).min(area.width);
    let at = Rect {
        x: area.x + (area.width - taken) / 2,
        width: taken,
        ..area
    };
    fill(frame, at, theme::raised());
    frame.render_widget(Line::styled(text.to_owned(), style).centered(), at);
}

/// The one thing to do, two rows tall.
fn big_button(frame: &mut Frame<'_>, area: Rect, label: &str, style: Style) {
    let colour = style.bg.unwrap_or_default();
    panel::card(frame.buffer_mut(), area, colour);
    frame.render_widget(
        Line::styled(label.to_owned(), style).centered(),
        panel::row(area, 1),
    );
}

fn draw_header(app: &App, frame: &mut Frame<'_>, area: Rect, hits: &mut Hits) {
    let mark = if area.width >= 48 {
        " ⣶⠶⡆ tessera   "
    } else {
        " ⣶⠶⡆ "
    };
    let mut x = area.x + cells(width_of(mark));
    let mut spans = vec![Span::styled(mark, bold().fg(accent()))];
    let track = Style::new().bg(theme::base());
    for (tab, label) in [(Tab::Files, "  Files  "), (Tab::Shares, "  Shares  ")] {
        let style = if app.tab == tab {
            cursor()
        } else {
            dim().patch(track)
        };
        let width = cells(width_of(label));
        hits.push((Rect::new(x, area.y, width, 1), Hit::Tab(tab)));
        x = x.saturating_add(width);
        spans.push(Span::styled(label, style));
    }
    frame.render_widget(Line::from(spans), area);

    let area = Rect::new(x + 1, area.y, area.right().saturating_sub(x + 1), 1);
    let brief = area.width < 23;
    let instance = match &app.client {
        Some(client) if app.unreachable.is_some() => {
            let host = client.server().host_str().unwrap_or("instance");
            let line = Line::styled(
                fit_left(
                    &format!("{host} · offline · F5 retry "),
                    usize::from(area.width),
                ),
                theme::wrong(),
            );
            frame.render_widget(line.right_aligned(), area);
            return;
        }
        Some(client) => {
            let host = client.server().host_str().unwrap_or("instance");
            let status = if client.signed_in() {
                "signed in"
            } else {
                "guest"
            };
            if brief {
                format!("{status} ")
            } else {
                format!("{host} · {status} ")
            }
        }
        None if brief => "offline ".to_owned(),
        None => "no instance yet ".to_owned(),
    };
    frame.render_widget(
        Line::styled(fit_left(&instance, usize::from(area.width)), dim()).right_aligned(),
        area,
    );
}

/// The folder as a row of names, each a way back to it.
fn draw_crumbs(app: &App, frame: &mut Frame<'_>, area: Rect, hits: &mut Hits) {
    let dir = app.browser.dir();
    let mut crumbs: Vec<(String, std::path::PathBuf)> = Vec::new();
    let home = std::env::home_dir().filter(|home| dir.starts_with(home));
    let mut walked = std::path::PathBuf::new();
    for part in dir.components() {
        walked.push(part);
        if home
            .as_ref()
            .is_some_and(|home| home.starts_with(&walked) && *home != walked)
        {
            continue;
        }
        let label = if home.as_ref() == Some(&walked) {
            "~".to_owned()
        } else {
            match part {
                std::path::Component::RootDir => "/".to_owned(),
                other => other.as_os_str().to_string_lossy().into_owned(),
            }
        };
        crumbs.push((label, walked.clone()));
    }
    // Leave out the first ones until the rest fit.
    let separator = " / ";
    let total = |from: usize| -> usize {
        crumbs
            .iter()
            .skip(from)
            .map(|(label, _)| width_of(label) + separator.len())
            .sum::<usize>()
            + 2
    };
    let order = match app.browser.sort() {
        crate::config::Sort::Name => "by name",
        crate::config::Sort::Modified => "newest first",
        crate::config::Sort::Size => "largest first",
    };
    let label = format!(" ↕ {order} ");
    let sort_width = cells(width_of(&label));
    let available = usize::from(area.width.saturating_sub(sort_width));
    let skip = (0..crumbs.len())
        .find(|from| total(*from) <= available)
        .unwrap_or_else(|| crumbs.len().saturating_sub(1));
    let mut spans = vec![Span::raw(" ")];
    let mut x = area.x + 1;
    if skip > 0 {
        spans.push(Span::styled("…/", dim()));
        x += 2;
    }
    let last = crumbs.len().saturating_sub(1);
    for (index, (label, path)) in crumbs.into_iter().enumerate().skip(skip) {
        let label = fit_left(
            &label,
            available.saturating_sub(usize::from(x - area.x) + 1),
        );
        let width = cells(width_of(&label));
        hits.push((Rect::new(x, area.y, width, 1), Hit::Crumb(path)));
        x = x.saturating_add(width);
        let style = if index == last { bold() } else { Style::new() };
        let joins = label != "/" && index != last;
        spans.push(Span::styled(label, style));
        if joins {
            spans.push(Span::styled(" / ", dim()));
            x = x.saturating_add(3);
        }
    }
    frame.render_widget(Line::from(spans), area);
    hits.push((
        Rect::new(
            area.right().saturating_sub(sort_width),
            area.y,
            sort_width,
            1,
        ),
        Hit::Button(Button::Footer(Action::Sort)),
    ));
    frame.render_widget(Line::styled(label, dim()).right_aligned(), area);
}

fn draw_files(app: &mut App, frame: &mut Frame<'_>, layout: &Layout, hits: &mut Hits) {
    let mut list = layout.list;
    draw_crumbs(app, frame, layout.label, hits);
    let filter_shown = app.filtering || !app.browser.filter().is_empty();
    list.height = list.height.saturating_sub(u16::from(filter_shown));
    let height = usize::from(list.height);
    app.page = height.saturating_sub(1).max(1);

    if let Some(error) = &app.browser.error {
        frame.render_widget(
            Paragraph::new(format!(" Cannot read this folder: {error}"))
                .style(theme::wrong())
                .wrap(Wrap { trim: true }),
            list,
        );
    } else if app.browser.rows().iter().all(|row| *row == Row::Parent) {
        let below = Rect {
            y: list.y + cells(app.browser.rows().len()),
            height: list.height.saturating_sub(cells(app.browser.rows().len())),
            ..list
        };
        if app.browser.filter().is_empty() {
            empty(frame, below, "Empty folder", Mark::Folder);
        } else {
            let note = format!(" Nothing here matches “{}”", app.browser.filter());
            frame.render_widget(Line::styled(note, dim()), below);
        }
    }

    app.offsets.files = scrolled(app.offsets.files, app.browser.cursor(), height);
    draw_file_rows(app, frame, list, hits);

    if filter_shown {
        let filter_area = Rect {
            y: list.bottom(),
            height: 1,
            ..list
        };
        let count = app
            .browser
            .rows()
            .iter()
            .filter(|row| **row != Row::Parent)
            .count();
        frame.render_widget(
            Line::from(vec![
                Span::styled(" Filter ", dim()),
                Span::styled(app.browser.filter().to_owned(), bold()),
                Span::styled(format!("   {count} shown · Esc clears"), dim()),
            ]),
            filter_area,
        );
        if app.filtering && app.modal.is_none() {
            frame.set_cursor_position(Position::new(
                filter_area.x + 8 + cells(width_of(app.browser.filter())),
                filter_area.y,
            ));
        }
    }
}

/// The rows of the folder that fit in `list`, from the first on screen.
fn draw_file_rows(app: &App, frame: &mut Frame<'_>, list: Rect, hits: &mut Hits) {
    let height = usize::from(list.height);
    let width = usize::from(list.width);
    for (shown, row) in app
        .browser
        .rows()
        .iter()
        .enumerate()
        .skip(app.offsets.files)
        .take(height)
    {
        let y = list.y + cells(shown - app.offsets.files);
        let line_area = Rect::new(list.x, y, list.width, 1);
        hits.push((line_area, Hit::FileRow(shown)));
        let entry = app.browser.entry(*row);
        let marked = entry.is_some_and(|entry| app.browser.is_marked(&entry.path));
        let mark = match (row, marked) {
            (Row::Parent, _) => " ↑  ",
            (_, true) => " ✓  ",
            (_, false) => " □  ",
        };
        if *row != Row::Parent {
            hits.push((Rect::new(list.x, y, 3, 1), Hit::FileMark(shown)));
        }
        let (name, style, size, when) = match entry {
            None => (
                "Parent folder".to_owned(),
                dim(),
                String::new(),
                String::new(),
            ),
            Some(entry) => (
                if entry.is_dir {
                    format!("{}/", entry.name)
                } else {
                    entry.name.clone()
                },
                if entry.is_dir {
                    bold().fg(accent())
                } else {
                    Style::new()
                },
                entry.size.map(bytes).unwrap_or_default(),
                entry.modified.map(ago).unwrap_or_default(),
            ),
        };
        let date_width = if width >= 55 { 12 } else { 0 };
        let name_width = width.saturating_sub(4 + 11 + date_width);
        let name = fit(&name, name_width);
        let pad = name_width.saturating_sub(width_of(&name));
        let focused = shown == app.browser.cursor() && app.modal.is_none();
        let style = if marked { theme::done() } else { style };
        let mut spans = vec![
            Span::styled(
                mark,
                if marked {
                    theme::done()
                } else if focused {
                    bold()
                } else {
                    theme::faint()
                },
            ),
            Span::styled(name, style),
            Span::raw(" ".repeat(pad)),
            Span::styled(format!("{size:>10} "), dim()),
        ];
        if date_width > 0 {
            spans.push(Span::styled(format!("{when:>11} "), dim()));
        }
        if focused {
            frame.buffer_mut().set_style(line_area, cursor());
        }
        frame.render_widget(Line::from(spans), line_area);
    }
}

fn draw_finder(app: &mut App, frame: &mut Frame<'_>, layout: &Layout, hits: &mut Hits) {
    let Some(finder) = &app.finder else {
        return;
    };
    let (top, list) = (layout.label, layout.list);
    let root = tilde(finder.root());
    let prompt = format!(" Find under {} ", fit_left(&root, 30));
    let state = if finder.walking() {
        let frame_index = finder.total() / 256 % SPINNER.len();
        format!(
            "{} {} files…",
            SPINNER.get(frame_index).copied().unwrap_or(' '),
            finder.total()
        )
    } else if finder.capped() {
        format!("{} files (stopped there)", finder.total())
    } else {
        format!("{} files", finder.total())
    };
    frame.render_widget(
        Line::from(vec![
            Span::styled(prompt.clone(), dim()),
            Span::styled(finder.query().to_owned(), bold()),
        ]),
        top,
    );
    frame.render_widget(
        Line::styled(format!("{state} "), dim()).right_aligned(),
        top,
    );
    if app.modal.is_none() {
        frame.set_cursor_position(Position::new(
            top.x + cells(width_of(&prompt) + width_of(finder.query())),
            top.y,
        ));
    }

    let height = usize::from(list.height);
    app.page = height.saturating_sub(1).max(1);
    app.offsets.found = scrolled(app.offsets.found, finder.cursor(), height);
    if finder.matches() == 0 && !finder.walking() {
        frame.render_widget(
            Line::styled(" Nothing matches", dim()),
            Rect { height: 1, ..list },
        );
    }
    for (shown, found) in finder
        .shown()
        .enumerate()
        .skip(app.offsets.found)
        .take(height)
    {
        let y = list.y + cells(shown - app.offsets.found);
        let line_area = Rect::new(list.x, y, list.width, 1);
        hits.push((line_area, Hit::FoundRow(shown)));
        hits.push((Rect::new(list.x, y, 3, 1), Hit::FoundMark(shown)));
        let marked = app.browser.is_marked(&finder.absolute(found));
        let (folder, name) = match found.path.rsplit_once('/') {
            Some((folder, name)) => (format!("{folder}/"), name.to_owned()),
            None => (String::new(), found.path.clone()),
        };
        let name = if found.is_dir {
            format!("{name}/")
        } else {
            name
        };
        let space = usize::from(list.width).saturating_sub(4 + width_of(&name));
        let style = if found.is_dir {
            bold().fg(accent())
        } else if marked {
            theme::done()
        } else {
            bold()
        };
        let line = Line::from(vec![
            Span::styled(
                if marked { " ✓  " } else { " □  " },
                if marked {
                    theme::done().add_modifier(Modifier::BOLD)
                } else {
                    dim()
                },
            ),
            Span::styled(fit_left(&folder, space), dim()),
            Span::styled(name, style),
        ]);
        let line_style = if shown == finder.cursor() && app.modal.is_none() {
            cursor()
        } else {
            Style::new()
        };
        frame.render_widget(line.style(line_style), line_area);
    }
}

fn draw_shares(app: &mut App, frame: &mut Frame<'_>, layout: &Layout, hits: &mut Hits) {
    let (header, rows) = (layout.label, layout.list);
    let area = rows;
    let list = match &app.shares.list {
        None => {
            frame.render_widget(Line::styled(" Loading your shares…", dim()), area);
            return;
        }
        Some(Err(problem)) => {
            frame.render_widget(
                Paragraph::new(format!(" {problem}")).wrap(Wrap { trim: true }),
                area,
            );
            return;
        }
        Some(Ok(list)) => list,
    };
    if list.is_empty() {
        empty(frame, area, "No shares yet", Mark::Files);
        return;
    }
    let now = time::OffsetDateTime::now_utc();
    let wide = area.width >= 70;
    let left_column = area.width >= 46;
    let code_width = list
        .iter()
        .map(|share| share.code.len())
        .max()
        .unwrap_or(4)
        .clamp(4, 12);
    let name_width = usize::from(area.width)
        .saturating_sub(code_width + 13 + 18 * usize::from(wide) + 8 * usize::from(left_column));
    let line = |name: &str, code: &str, date: &str, expires: &str, left: &str, style: Style| {
        let name = fit(name, name_width);
        let pad = " ".repeat(name_width.saturating_sub(width_of(&name)));
        let code = fit(code, code_width);
        let mut spans = vec![
            Span::styled(format!(" {name}{pad}  "), style),
            Span::styled(format!("{code:<code_width$}  "), dim()),
        ];
        if wide {
            spans.push(Span::styled(format!("{date:<16}  "), dim()));
        }
        spans.push(Span::styled(format!("{expires:>7} "), dim()));
        if left_column {
            spans.push(Span::styled(format!("{left:>7} "), dim()));
        }
        Line::from(spans)
    };
    frame.render_widget(
        line(
            "Name",
            "Code",
            "Expires",
            if wide { "In" } else { "Expires" },
            "Left",
            dim(),
        ),
        header,
    );
    let height = usize::from(rows.height);
    app.page = height.saturating_sub(1).max(1);
    app.offsets.shares = scrolled(app.offsets.shares, app.shares.cursor, height);
    for (index, share) in list
        .iter()
        .enumerate()
        .skip(app.offsets.shares)
        .take(height)
    {
        let y = rows.y + cells(index - app.offsets.shares);
        let line_area = Rect::new(rows.x, y, rows.width, 1);
        hits.push((line_area, Hit::ShareRow(index)));
        let left = share
            .uses_remaining
            .map_or_else(|| "-".to_owned(), |left| left.to_string());
        if index == app.shares.cursor && app.modal.is_none() {
            frame.buffer_mut().set_style(line_area, cursor());
        }
        frame.render_widget(
            line(
                &crate::shares::name(share),
                &share.code,
                &when(share.expires_at.as_deref(), app.local_offset),
                &crate::shares::expires(share.expires_at.as_deref(), now),
                &left,
                bold(),
            ),
            line_area,
        );
    }
}

/// What can be done here; the first of them is left to the panel beside the
/// list when that is there.
fn draw_footer(app: &App, frame: &mut Frame<'_>, area: Rect, beside: bool, hits: &mut Hits) {
    let actions: &[(&str, Action)] = match app.tab {
        Tab::Files if app.finder.is_some() => &[("Send", Action::Send), ("Keys", Action::Help)],
        Tab::Files => &[
            ("Send", Action::Send),
            ("New", Action::New),
            ("Find", Action::Find),
            ("Download", Action::Get),
            ("Settings", Action::Settings),
            ("Keys", Action::Help),
        ],
        Tab::Shares => &[
            ("Copy", Action::Copy),
            ("Delete", Action::Delete),
            ("Reload", Action::Refresh),
            ("Settings", Action::Settings),
            ("Keys", Action::Help),
        ],
    };
    let texts: Vec<(String, Action)> = actions
        .iter()
        .skip(usize::from(beside))
        .map(|(label, action)| {
            let hint = app.keymap.hint(*action).unwrap_or_default();
            (format!(" {label} {hint} "), *action)
        })
        .collect();
    // Keep the main action visible, then help, then as many other buttons as fit.
    let (wanted, _) = footer_note(app, usize::from(area.width).saturating_sub(14));
    let wanted = wanted.width();
    let mut shown = texts;
    let taken = |shown: &[(String, Action)]| -> usize {
        shown.iter().map(|(text, _)| width_of(text) + 1).sum()
    };
    while shown.len() > 2 && taken(&shown) + wanted > usize::from(area.width) {
        shown.remove(shown.len() - 2);
    }
    if taken(&shown) + wanted > usize::from(area.width) && shown.len() == 2 {
        shown.pop();
    }
    let mut spans = Vec::new();
    let mut width = 0;
    let mut placed = Vec::new();
    for (text, action) in shown {
        let text_width = width_of(&text);
        placed.push((width, text_width, action));
        width += text_width + 1;
        spans.push(Span::styled(
            text,
            if placed.len() == 1 && !beside {
                theme::primary()
            } else {
                theme::secondary()
            },
        ));
        spans.push(Span::raw(" "));
    }
    let start = area.right().saturating_sub(cells(width));
    for (offset, text_width, action) in placed {
        hits.push((
            Rect::new(start + cells(offset), area.y, cells(text_width), 1),
            Hit::Button(Button::Footer(action)),
        ));
    }
    frame.render_widget(Line::from(spans).right_aligned(), area);

    let left = Rect {
        width: area.width.saturating_sub(cells(width)),
        ..area
    };
    let (line, transfer) = footer_note(app, usize::from(left.width));
    if transfer {
        hits.push((left, Hit::Button(Button::Footer(Action::Transfers))));
    }
    frame.render_widget(line, left);
}

fn fit_marked(parts: &[String], count: usize, width: usize) -> String {
    let full = format!(" {} marked", parts.join(" + "));
    if width_of(&full) <= width {
        full
    } else {
        format!(" {count} selected")
    }
}

/// How many files and folders are marked, and what the files weigh.
fn marked_parts(app: &App) -> Vec<String> {
    let (files, folders, size) = app.browser.marked().fold(
        (0_usize, 0_usize, 0_u64),
        |(files, folders, size), (_, kind)| match kind {
            Marked::File(bytes) => (files + 1, folders, size + bytes),
            Marked::Folder => (files, folders + 1, size),
        },
    );
    let mut parts = Vec::new();
    if files > 0 {
        parts.push(format!("{files} file{} · {}", plural(files), bytes(size)));
    }
    if folders > 0 {
        parts.push(format!("{folders} folder{}", plural(folders)));
    }
    parts
}

/// What the left of the footer says, in `width` cells: a message, the oldest
/// transfer under way, or what is marked. True when it is a transfer, which a
/// click opens the list of.
fn footer_note(app: &App, width: usize) -> (Line<'static>, bool) {
    if let Some((message, tone, _)) = &app.status {
        let style = match tone {
            Tone::Info => Style::new(),
            Tone::Done => theme::done(),
            Tone::Problem => theme::wrong(),
        };
        (Line::styled(format!(" {message}"), style), false)
    } else if let Some(transfer) = app.transfers.first() {
        // Under way in the background: the oldest, and how many more.
        let progress = transfer.progress.borrow();
        let percent = progress
            .overall()
            .saturating_mul(100)
            .checked_div(progress.all.unwrap_or(progress.total))
            .unwrap_or(0);
        let more = app.transfers.len() - 1;
        let watch = app.keymap.hint(Action::Transfers).unwrap_or_default();
        let more = if more > 0 {
            format!(" · {more} more")
        } else {
            String::new()
        };
        let rest = format!(" {percent}%{more} · {watch}");
        let room = width.saturating_sub(width_of(&rest) + 2 + TRACK + 1);
        let text = format!(" {}{rest}", fit(&transfer.title, room));
        // A short bar, filled as far as the transfer has got.
        let filled = usize::try_from(percent).map_or(TRACK, |percent| percent * TRACK / 100);
        let spans = vec![
            Span::raw(" "),
            Span::styled("━".repeat(filled.min(TRACK)), Style::new().fg(accent())),
            Span::styled("─".repeat(TRACK.saturating_sub(filled)), dim()),
            Span::styled(text, Style::new().fg(accent())),
        ];
        (Line::from(spans), true)
    } else if app.tab == Tab::Files && app.finder.is_some() {
        (
            Line::styled(" Tab marks · Enter goes there · Esc closes", dim()),
            false,
        )
    } else if app.tab == Tab::Files && app.browser.marked_count() > 0 {
        let parts = marked_parts(app);
        (
            Line::styled(
                fit_marked(&parts, app.browser.marked_count(), width),
                theme::done().add_modifier(Modifier::BOLD),
            ),
            false,
        )
    } else if app.tab == Tab::Files && app.keymap.type_to_filter {
        (
            Line::styled(
                if width < 30 {
                    " Space marks"
                } else {
                    " Type to filter · Space marks"
                },
                dim(),
            ),
            false,
        )
    } else {
        (Line::default(), false)
    }
}

const fn plural(count: usize) -> &'static str {
    if count == 1 { "" } else { "s" }
}

// --- dialogs ---

/// A panel in the middle of `area` with a picture on its upper layer and
/// `lower` rows under it, for the steps of sending: all the same size, so
/// that one takes over from the other in place. Gives the lower one back;
/// None when the screen has no room for it.
fn picture_dialog(
    app: &App,
    frame: &mut Frame<'_>,
    area: Rect,
    what: &str,
    hits: &mut Hits,
) -> Option<Rect> {
    const WIDTH: u16 = 60;
    // Edges, the picture with a row over and under it, and what it is.
    const UPPER: u16 = ART + 5;
    const LOWER: u16 = 8;
    let height = UPPER + LOWER + 1;
    if area.height < height || area.width < WIDTH + 2 {
        return None;
    }
    let outer = middle_of(area, WIDTH, height);
    hits.push((outer, Hit::Dialog));
    let (upper, lower) = layers(frame, outer, UPPER);
    let panel = &app.stage.front;
    app.stage
        .draw_surface(panel, frame.buffer_mut(), upper, theme::raised_rgb());
    let colour = match app.modal {
        Some(Modal::Landed { .. }) => theme::done_rgb(),
        Some(Modal::Sending(_)) => theme::accent_rgb(),
        _ => theme::grey(0.86),
    };
    panel.draw(
        frame.buffer_mut(),
        Rect {
            y: upper.y + 1,
            height: ART,
            ..upper
        },
        (colour, theme::raised_rgb()),
    );
    let text = panel::inset(upper, 2);
    label_on(
        frame,
        panel::row(text, ART + 2),
        &fit(what, usize::from(text.width) - 2),
        bold(),
    );
    Some(panel::inset(lower, 2))
}

/// `width` by `height` in the middle of `area`.
fn middle_of(area: Rect, width: u16, height: u16) -> Rect {
    let (width, height) = (width.min(area.width), height.min(area.height));
    Rect::new(
        area.x + (area.width - width) / 2,
        area.y + (area.height - height) / 2,
        width,
        height,
    )
}

/// A panel in the middle of `area` for `height` less two rows under its
/// title; gives back where they go.
fn dialog(
    frame: &mut Frame<'_>,
    area: Rect,
    width: u16,
    height: u16,
    title: &str,
    hits: &mut Hits,
) -> Rect {
    let width = width.min(area.width.saturating_sub(2));
    // Round edges and air under the title, where there is room for them.
    let roomy = height + 2 <= area.height;
    let outer = middle_of(area, width, if roomy { height + 2 } else { height });
    hits.push((outer, Hit::Dialog));
    let (heading, content) = if roomy {
        panel::card(frame.buffer_mut(), outer, theme::base());
        (1, 3)
    } else {
        fill(frame, outer, theme::base());
        (0, 1)
    };
    let inside = panel::inset(outer, 2);
    frame.render_widget(
        Line::styled(fit(title, usize::from(inside.width)), bold()),
        panel::row(inside, heading),
    );
    Rect {
        y: outer.y + content,
        height: outer.height.saturating_sub(content + 1),
        ..inside
    }
}

/// Buttons along the bottom of `inner`, right-aligned.
fn buttons(frame: &mut Frame<'_>, inner: Rect, list: &[(&str, Button, bool)], hits: &mut Hits) {
    let row = Rect {
        y: inner.bottom().saturating_sub(1),
        height: 1,
        ..inner
    };
    let room = usize::from(row.width);
    let labels: usize = list.iter().map(|(label, _, _)| width_of(label)).sum();
    let padding = if labels + list.len() * 5 <= room {
        "  "
    } else if labels + list.len() * 3 <= room {
        " "
    } else {
        ""
    };
    let extra = padding.len() * 2 + 1;
    let limit = if labels + list.len() > room {
        (room / list.len().max(1)).saturating_sub(1)
    } else {
        room
    };
    let total: usize = list
        .iter()
        .map(|(label, _, _)| width_of(&fit(label, limit)) + extra)
        .sum();
    let mut x = row.right().saturating_sub(cells(total));
    let mut spans = Vec::new();
    for (label, button, focused) in list {
        let text = format!("{padding}{}{padding}", fit(label, limit));
        let width = cells(width_of(&text));
        hits.push((Rect::new(x, row.y, width, 1), Hit::Button(*button)));
        x = x.saturating_add(width + 1);
        let style = if *focused {
            theme::primary()
        } else {
            theme::secondary()
        };
        spans.push(Span::styled(text, style));
        spans.push(Span::raw(" "));
    }
    frame.render_widget(Line::from(spans).right_aligned(), row);
}

/// Rows `text` takes wrapped to `width`, roughly as `Paragraph` wraps it.
fn rows_for(text: &str, width: u16) -> u16 {
    let width = usize::from(width.max(1));
    let rows: usize = text
        .lines()
        .map(|line| width_of(line).div_ceil(width).max(1))
        .sum();
    cells(rows.max(1))
}

type Hits = Vec<(Rect, Hit)>;

fn draw_modal(app: &App, frame: &mut Frame<'_>, area: Rect, hits: &mut Hits) {
    let Some(modal) = &app.modal else {
        return;
    };
    match modal {
        Modal::Send(form) => draw_form(app, form, frame, area, hits),
        Modal::Compose(compose) => draw_compose(compose, frame, area, hits),
        Modal::Share { share, qr } => draw_share(app, share, *qr, frame, area, hits),
        Modal::Transfers(row) => draw_transfers(app, *row, frame, area, hits),
        Modal::Sending(id) => {
            if let Some(transfer) = app.transfers.iter().find(|transfer| transfer.id == *id) {
                draw_sending(app, transfer, frame, area, hits);
            }
        }
        Modal::Landed { what, .. } => draw_landed(app, what, frame, area, hits),
        Modal::Sent {
            link,
            what,
            skipped,
            qr,
        } => {
            let copy = app.keymap.hint(Action::Copy).unwrap_or_default();
            let code = qr.then(|| app.qr_code(link, theme::print())).flatten();
            draw_sent(
                frame,
                area,
                hits,
                (link, what, *skipped, code.as_deref()),
                (
                    &copy,
                    app.choice,
                    app.sent_at.map(|at| at.elapsed()).unwrap_or_default(),
                ),
            );
        }
        Modal::Got { dir, files } => draw_got(frame, area, hits, dir, files),
        Modal::Note(text) => draw_note(frame, area, hits, text, app.choice),
        Modal::Failed { title, message } => {
            let width = 64.min(area.width);
            let rows = rows_for(message, width.saturating_sub(4));
            let inner = dialog(frame, area, width, rows + 4, title, hits);
            frame.render_widget(
                Paragraph::new(message.clone()).wrap(Wrap { trim: false }),
                inner,
            );
            buttons(frame, inner, &[("Close", Button::Close, true)], hits);
        }
        Modal::Prompt(prompt) => draw_prompt(app, prompt, frame, area, hits),
        Modal::Confirm(confirm) => draw_confirm(confirm, app.choice, frame, area, hits),
        Modal::Menu(menu) => draw_menu(menu, frame, area, hits),
        Modal::Help { scroll } => draw_help(app, *scroll, frame, area, hits),
        Modal::Settings(row) => draw_settings(app, *row, frame, area, hits),
        Modal::Welcome => draw_welcome(app, frame, area, hits),
        Modal::NeedSignIn { title, message } => {
            let text = format!(
                "{message}\n\nSigning in opens a link to approve this machine, on any device."
            );
            let width = 64.min(area.width);
            let rows = rows_for(&text, width.saturating_sub(4));
            let inner = dialog(frame, area, width, rows + 4, title, hits);
            frame.render_widget(Paragraph::new(text).wrap(Wrap { trim: false }), inner);
            buttons(
                frame,
                inner,
                &[
                    ("Sign in", Button::SignIn, app.choice == 0),
                    ("Close", Button::Close, app.choice == 1),
                ],
                hits,
            );
        }
        Modal::SignIn(sign_in) => {
            let code = (!sign_in.link.is_empty())
                .then(|| app.qr_code(&sign_in.link, theme::print()))
                .flatten();
            draw_sign_in(sign_in, code.as_deref(), app.choice, frame, area, hits);
        }
    }
}

/// The text of a line, without its styles.
fn plain(line: &Line<'_>) -> String {
    line.spans
        .iter()
        .map(|span| span.content.as_ref())
        .collect()
}

/// A dialog of `lines`, with a QR code of `qr` when there is one: beside the
/// text when the screen is wide enough, under it when it is tall enough, and
/// otherwise a line saying so, since a code cut short does not scan. Gives
/// the inside of the dialog, for its buttons along the bottom.
fn with_qr(
    frame: &mut Frame<'_>,
    area: Rect,
    hits: &mut Hits,
    (title, width): (&str, u16),
    mut lines: Vec<Line<'static>>,
    qr: Option<(&super::qr::Drawn, f32)>,
) -> Rect {
    // Around the text: a border and a column of space on each side, and below
    // it, a blank row, the buttons and the border.
    const SIDES: u16 = 4;
    const ENDS: u16 = 4;
    let room = (area.width.saturating_sub(2), area.height.saturating_sub(2));
    let rows = |lines: &[Line<'_>], width: u16| -> u16 {
        lines.iter().map(|line| rows_for(&plain(line), width)).sum()
    };
    let natural = lines
        .iter()
        .map(|line| cells(width_of(&plain(line))))
        .max()
        .unwrap_or(0);
    let narrow = width.min(room.0).saturating_sub(SIDES);
    let Some((drawn, printed)) = qr else {
        let height = rows(&lines, narrow) + ENDS;
        let inner = dialog(frame, area, width, height, title, hits);
        frame.render_widget(Paragraph::new(lines).wrap(Wrap { trim: false }), inner);
        return inner;
    };
    let (qr_width, qr_height) = (drawn.width, drawn.height);
    let beside = room
        .0
        .saturating_sub(SIDES + 2 + qr_width)
        .min(natural.max(narrow.min(48)));
    let beside_height = rows(&lines, beside).max(qr_height) + ENDS;
    if beside >= 30 && beside_height <= room.1 {
        let inner = dialog(
            frame,
            area,
            beside + 2 + qr_width + SIDES,
            beside_height,
            title,
            hits,
        );
        frame.render_widget(
            Paragraph::new(lines).wrap(Wrap { trim: false }),
            Rect {
                width: beside,
                ..inner
            },
        );
        let at = Rect::new(
            inner.right().saturating_sub(qr_width),
            inner.y,
            qr_width,
            qr_height,
        );
        drawn.render(frame, at, printed);
        return inner;
    }
    let text_rows = rows(&lines, narrow);
    let below_height = text_rows + 1 + qr_height + ENDS;
    if below_height <= room.1 && qr_width <= room.0.saturating_sub(SIDES) {
        let inner = dialog(
            frame,
            area,
            width.max(qr_width + SIDES),
            below_height,
            title,
            hits,
        );
        frame.render_widget(
            Paragraph::new(lines).wrap(Wrap { trim: false }),
            Rect {
                height: text_rows,
                ..inner
            },
        );
        let at = Rect::new(
            inner.x + inner.width.saturating_sub(qr_width) / 2,
            inner.y + text_rows + 1,
            qr_width,
            qr_height,
        );
        drawn.render(frame, at, printed);
        return inner;
    }
    lines.push(Line::default());
    lines.push(Line::styled(
        "A larger window would show the QR code whole.",
        dim(),
    ));
    let height = rows(&lines, narrow) + ENDS;
    let inner = dialog(frame, area, width, height, title, hits);
    frame.render_widget(Paragraph::new(lines).wrap(Wrap { trim: false }), inner);
    inner
}

fn draw_sent(
    frame: &mut Frame<'_>,
    area: Rect,
    hits: &mut Hits,
    (link, what, skipped, qr): (&str, &str, usize, Option<&super::qr::Drawn>),
    (copy, choice, elapsed): (&str, usize, std::time::Duration),
) {
    let code = link
        .split('#')
        .next()
        .and_then(|link| link.rsplit('/').next())
        .unwrap_or_default();
    let mut lines = vec![
        Line::styled(fit(what, usize::from(area.width.min(48))), bold()),
        Line::styled("✓ Ready to share", theme::done()),
        Line::default(),
        Line::from(vec![
            Span::styled("Code  ", dim()),
            Span::styled(spaced(code), bold()),
        ]),
        Line::from(vec![
            Span::styled("Link  ", dim()),
            Span::styled(
                link.to_owned(),
                Style::new().fg(accent()).add_modifier(Modifier::UNDERLINED),
            ),
        ]),
    ];
    if skipped > 0 {
        lines.push(Line::default());
        lines.push(Line::styled(
            format!("Left out {skipped} empty file{}.", plural(skipped)),
            dim(),
        ));
    }
    let printed = (elapsed.as_secs_f32() / 0.45).min(1.0);
    let inner = with_qr(
        frame,
        area,
        hits,
        ("Sent", 72),
        lines,
        qr.map(|qr| (qr, printed)),
    );
    let label = if inner.width < 34 {
        "Copy".to_owned()
    } else {
        format!("Copy link {copy}")
    };
    buttons(
        frame,
        inner,
        &[
            (&label, Button::CopyLink, choice == 0),
            (
                if qr.is_some() { "Hide QR" } else { "QR code" },
                Button::ToggleQr,
                choice == 1,
            ),
            ("Close", Button::Close, choice == 2),
        ],
        hits,
    );
}

fn draw_got(
    frame: &mut Frame<'_>,
    area: Rect,
    hits: &mut Hits,
    dir: &std::path::Path,
    files: &[std::path::PathBuf],
) {
    let shown = files.len().min(12);
    let height = 6 + cells(shown);
    let inner = dialog(frame, area, 64, height, "Downloaded", hits);
    let mut lines = vec![
        Line::from(vec![
            Span::styled("Into ", dim()),
            Span::styled(fit_left(&tilde(dir), 50), bold()),
        ]),
        Line::default(),
    ];
    for file in files.iter().take(shown) {
        let name = file.strip_prefix(dir).unwrap_or(file).display().to_string();
        lines.push(Line::raw(name));
    }
    if files.len() > shown {
        lines.push(Line::styled(
            format!("and {} more", files.len() - shown),
            dim(),
        ));
    }
    frame.render_widget(Paragraph::new(lines), inner);
    buttons(frame, inner, &[("Close", Button::Close, true)], hits);
}

fn draw_note(frame: &mut Frame<'_>, area: Rect, hits: &mut Hits, text: &str, choice: usize) {
    let width = 72.min(area.width);
    let rows = rows_for(text, width.saturating_sub(4)).min(area.height.saturating_sub(8));
    let inner = dialog(frame, area, width, rows + 4, "Note", hits);
    frame.render_widget(
        Paragraph::new(text.to_owned()).wrap(Wrap { trim: false }),
        Rect {
            height: inner.height.saturating_sub(2),
            ..inner
        },
    );
    buttons(
        frame,
        inner,
        &[
            ("Copy", Button::CopyLink, choice == 0),
            ("Close", Button::Close, choice == 1),
        ],
        hits,
    );
}

fn draw_prompt(app: &App, prompt: &Prompt, frame: &mut Frame<'_>, area: Rect, hits: &mut Hits) {
    let (title, question) = match &prompt.ask {
        Ask::GoTo => (
            "Go to",
            "A folder or a file, absolute, relative or from ~".to_owned(),
        ),
        Ask::Link => (
            "Download",
            format!(
                "A link or a code, to download into {}",
                fit_left(&tilde(app.browser.dir()), 30)
            ),
        ),
        Ask::Password { .. } => ("Password", "This share has a password".to_owned()),
        Ask::Target => (
            "Link",
            "A web address; the share sends its visitors there".to_owned(),
        ),
        Ask::Instance => (
            "Sign in",
            "The instance's address, like share.example.com".to_owned(),
        ),
    };
    let height = 7 + u16::from(prompt.error.is_some());
    let inner = dialog(frame, area, 68, height, title, hits);
    frame.render_widget(Line::styled(question, dim()), Rect { height: 1, ..inner });
    let field = Rect {
        y: inner.y + 2,
        height: 1,
        ..inner
    };
    let shown = prompt.input.shown();
    let before: String = shown.chars().take(prompt.input.caret()).collect();
    let visible = fit_left(&before, usize::from(field.width.saturating_sub(2)));
    let after: String = shown.chars().skip(prompt.input.caret()).collect();
    frame.render_widget(
        Line::from(vec![
            Span::styled("› ", Style::new().fg(accent())),
            Span::raw(visible.clone()),
            Span::raw(after),
        ]),
        field,
    );
    frame.set_cursor_position(Position::new(
        field.x + 2 + cells(width_of(&visible)),
        field.y,
    ));
    if let Some(error) = &prompt.error {
        frame.render_widget(
            Line::styled(error.clone(), theme::wrong()),
            Rect {
                y: field.y + 1,
                ..field
            },
        );
    }
    buttons(
        frame,
        inner,
        &[("OK", Button::Ok, true), ("Cancel", Button::Close, false)],
        hits,
    );
}

fn draw_confirm(
    confirm: &Confirm,
    choice: usize,
    frame: &mut Frame<'_>,
    area: Rect,
    hits: &mut Hits,
) {
    let (title, text, yes, no) = match confirm {
        Confirm::Delete { code, name } => (
            "Delete",
            format!("Delete {code} ({name})? The link stops working for everyone."),
            "Delete",
            "Keep",
        ),
        Confirm::Stop { which, then_quit } => (
            "Stop",
            match (which, then_quit) {
                (None, true) => {
                    "Stop everything under way and quit? Sending the same files \
                                 again picks up where it stopped."
                }
                (None, false) => {
                    "Stop everything under way? Sending the same files again \
                                  picks up where it stopped."
                }
                (Some(_), _) => {
                    "Stop this one? Sending the same files again picks up where \
                                 it stopped."
                }
            }
            .to_owned(),
            "Stop",
            "Go on",
        ),
    };
    let rows = rows_for(&text, 52);
    let inner = dialog(frame, area, 56, rows + 4, title, hits);
    frame.render_widget(Paragraph::new(text).wrap(Wrap { trim: true }), inner);
    buttons(
        frame,
        inner,
        &[
            (&format!("{yes} y"), Button::Yes, choice == 0),
            (&format!("{no} n"), Button::No, choice == 1),
        ],
        hits,
    );
}

fn draw_menu(menu: &Menu, frame: &mut Frame<'_>, area: Rect, hits: &mut Hits) {
    let width = cells(
        menu.items
            .iter()
            .map(|(label, _)| width_of(label))
            .max()
            .unwrap_or(0)
            + 4,
    );
    let height = cells(menu.items.len() + 2);
    let x = menu.at.x.min(area.right().saturating_sub(width));
    let y = menu.at.y.min(area.bottom().saturating_sub(height));
    let outer = Rect::new(x, y, width.min(area.width), height.min(area.height));
    panel::card(frame.buffer_mut(), outer, theme::base());
    let inner = panel::within(outer);
    hits.push((outer, Hit::Dialog));
    for (index, (label, _)) in menu.items.iter().enumerate() {
        let row = Rect::new(inner.x, inner.y + cells(index), inner.width, 1);
        if row.y >= inner.bottom() {
            break;
        }
        hits.push((row, Hit::Button(Button::MenuItem(index))));
        let style = if index == menu.cursor {
            cursor()
        } else {
            Style::new()
        };
        frame.render_widget(Line::styled(format!(" {label} "), style), row);
    }
}

/// The `[ui]` table, a row to a setting, changed with the arrows.
fn draw_settings(app: &App, row: usize, frame: &mut Frame<'_>, area: Rect, hits: &mut Hits) {
    let ui = &app.ui;
    let rows = Setting::ALL.map(|setting| match setting {
        Setting::Keys => (
            "Keys",
            match ui.keys {
                crate::config::Preset::Standard => "standard",
                crate::config::Preset::Vim => "vim",
            }
            .to_owned(),
            "hjkl and letters, or arrows and Ctrl",
        ),
        Setting::Mouse => (
            "Mouse",
            if ui.mouse { "on" } else { "off" }.to_owned(),
            "off: the terminal selects text itself",
        ),
        Setting::Dotfiles => (
            "Dotfiles",
            if ui.show_hidden { "shown" } else { "hidden" }.to_owned(),
            "files whose names start with a dot",
        ),
        Setting::Order => (
            "Order",
            ui.sort.as_str().to_owned(),
            "folders first, then by this",
        ),
        Setting::Colour => (
            "Colour",
            ui.accent.clone().unwrap_or_else(|| "the site's".to_owned()),
            "picking one overrides the site's",
        ),
        Setting::Motion => (
            "Motion",
            if ui.motion { "on" } else { "off" }.to_owned(),
            "the sea, and what is sent",
        ),
        Setting::Account => (
            "Account",
            match &app.client {
                Some(client) if client.signed_in() => "signed in".to_owned(),
                _ => "sign in".to_owned(),
            },
            "approve this machine in a browser",
        ),
    });
    let config = crate::config::default_path()
        .map(|path| tilde(&path))
        .unwrap_or_default();
    let inner = dialog(frame, area, 70, cells(rows.len() + 6), "Settings", hits);
    for (index, (label, value, note)) in rows.into_iter().enumerate() {
        let line_area = Rect::new(inner.x, inner.y + cells(index), inner.width, 1);
        hits.push((line_area, Hit::Button(Button::Setting(index))));
        let focused = index == row;
        let pointer = if focused { "› " } else { "  " };
        let label_style = if focused { bold().fg(accent()) } else { dim() };
        frame.render_widget(
            Line::from(vec![
                Span::styled(format!("{pointer}{label:<10}"), label_style),
                Span::styled("‹ ", Style::new().fg(accent())),
                Span::styled(format!("{value:<10}"), bold()),
                Span::styled(" ›", Style::new().fg(accent())),
                Span::styled(format!("  {note}"), dim()),
            ]),
            line_area,
        );
    }
    frame.render_widget(
        Line::styled(format!("↑↓ picks · ←→ changes · saved to {config}"), dim()),
        Rect::new(inner.x, inner.y + cells(SETTINGS + 1), inner.width, 1),
    );
    buttons(frame, inner, &[("Close", Button::Close, true)], hits);
}

/// What is known of `share`, a line a fact, and its link.
fn share_lines(app: &App, share: &crate::client::OwnShare) -> (Vec<Line<'static>>, String) {
    let row = |label: &'static str, value: String| {
        Line::from(vec![
            Span::styled(format!("{label:<10}"), dim()),
            Span::raw(value),
        ])
    };
    let now = time::OffsetDateTime::now_utc();
    let mut lines = vec![row("Name", crate::shares::name(share))];
    let kind = match (share.kind.as_deref(), share.language.as_deref()) {
        (Some("link"), _) => "a link, sending visitors on".to_owned(),
        (Some("text"), Some(language)) => format!("text, {language}"),
        (Some("text"), None) => "text".to_owned(),
        _ => match share.files.len() {
            1 => "a file".to_owned(),
            count => format!("{count} files"),
        },
    };
    let size = share.size_bytes.map(bytes).unwrap_or_default();
    lines.push(row(
        "Kind",
        if size.is_empty() {
            kind
        } else {
            format!("{kind} · {size}")
        },
    ));
    let names: Vec<&str> = share
        .files
        .iter()
        .filter_map(|file| file.filename.as_deref())
        .collect();
    for (index, name) in names.iter().take(6).enumerate() {
        lines.push(row(
            if index == 0 { "Files" } else { "" },
            (*name).to_owned(),
        ));
    }
    if names.len() > 6 {
        lines.push(row("", format!("and {} more", names.len() - 6)));
    }
    let expires = match share.expires_at.as_deref() {
        Some(at) => format!(
            "{}  ({})",
            when(Some(at), app.local_offset),
            crate::shares::expires(Some(at), now)
        ),
        None => "never".to_owned(),
    };
    if let Some(made) = share.created_at.as_deref() {
        lines.push(row("Made", when(Some(made), app.local_offset)));
    }
    lines.push(row("Expires", expires));
    let left = share
        .uses_remaining
        .map_or_else(|| "no limit".to_owned(), |left| format!("{left} left"));
    let used = share.use_count.unwrap_or(0);
    lines.push(row("Downloads", format!("{used} so far · {left}")));
    if share.has_password {
        lines.push(row("Password", "asked before download".to_owned()));
    }
    let sealed = share.encryption.is_some();
    lines.push(row(
        "Sealed",
        match share.encryption.as_deref() {
            Some("password") => "yes, with a password".to_owned(),
            Some(_) => "yes, with the key in its link".to_owned(),
            None => "no".to_owned(),
        },
    ));
    let link = app
        .client
        .as_ref()
        .map(|client| crate::link::to_share(client.server(), &share.code, None))
        .unwrap_or_default();
    lines.push(Line::default());
    lines.push(Line::styled(
        link.clone(),
        bold().fg(accent()).add_modifier(Modifier::UNDERLINED),
    ));
    if sealed && share.encryption.as_deref() != Some("password") {
        lines.push(Line::styled(
            "Without its key: it opens only with the link it was sent with.",
            dim(),
        ));
    }
    (lines, link)
}

/// One of the account's shares, in full, with its link.
fn draw_share(
    app: &App,
    share: &crate::client::OwnShare,
    qr: bool,
    frame: &mut Frame<'_>,
    area: Rect,
    hits: &mut Hits,
) {
    let (lines, link) = share_lines(app, share);
    let title = format!("Share {}", share.code);
    let code = qr.then(|| app.qr_code(&link, theme::print())).flatten();
    let inner = with_qr(
        frame,
        area,
        hits,
        (&title, 72),
        lines,
        code.as_deref().map(|code| (code, 1.0)),
    );
    buttons(
        frame,
        inner,
        &[
            ("Copy link", Button::CopyLink, app.choice == 0),
            (
                if qr { "Hide QR" } else { "QR code" },
                Button::ToggleQr,
                app.choice == 1,
            ),
            ("Delete", Button::DeleteShare, app.choice == 2),
            ("Close", Button::Close, app.choice == 3),
        ],
        hits,
    );
}

/// A note being written: its title, its language, and what it says.
fn draw_compose(compose: &Compose, frame: &mut Frame<'_>, area: Rect, hits: &mut Hits) {
    let height = area.height.saturating_sub(4).clamp(10, 30);
    let inner = dialog(frame, area, 80, height, "Text", hits);
    let label = |field: ComposeField, text: &'static str| {
        if compose.focus == field {
            Span::styled(format!("› {text:<10}"), bold().fg(accent()))
        } else {
            Span::styled(format!("  {text:<10}"), dim())
        }
    };
    let title_row = Rect { height: 1, ..inner };
    frame.render_widget(
        Line::from(vec![
            label(ComposeField::Title, "Title"),
            Span::raw(compose.title.text().to_owned()),
            Span::styled(
                if compose.title.text().is_empty() {
                    "optional, like notes.md"
                } else {
                    ""
                },
                dim(),
            ),
        ]),
        title_row,
    );
    if compose.focus == ComposeField::Title {
        let before: String = compose
            .title
            .text()
            .chars()
            .take(compose.title.caret())
            .collect();
        frame.set_cursor_position(Position::new(
            title_row.x + LABEL + cells(width_of(&before)),
            title_row.y,
        ));
    }
    let (language, how) = match (compose.picked(), compose.language()) {
        (Some(picked), _) => (picked.label.as_str(), ""),
        (None, Some(found)) => (found.label.as_str(), " auto"),
        (None, None) => ("auto", ""),
    };
    frame.render_widget(
        Line::from(vec![
            label(ComposeField::Language, "Language"),
            Span::styled("‹ ", Style::new().fg(accent())),
            Span::raw(language),
            Span::styled(how, dim()),
            Span::styled(" ›", Style::new().fg(accent())),
        ]),
        Rect {
            y: inner.y + 1,
            height: 1,
            ..inner
        },
    );
    let body = Rect {
        y: inner.y + 3,
        height: inner.height.saturating_sub(5),
        ..inner
    };
    // A body ending in a line break has the caret on the empty line after it.
    let wrapped = rows_for(&compose.body, body.width) + u16::from(compose.body.ends_with('\n'));
    let scroll = wrapped.saturating_sub(body.height);
    let text = if compose.body.is_empty() && compose.focus != ComposeField::Body {
        Paragraph::new(Line::styled("Write or paste here", dim()))
    } else {
        Paragraph::new(compose.body.clone())
            .wrap(Wrap { trim: false })
            .scroll((scroll, 0))
    };
    frame.render_widget(text, body);
    if compose.focus == ComposeField::Body {
        let last = compose.body.rsplit('\n').next().unwrap_or_default();
        let width = usize::from(body.width.max(1));
        let column = width_of(last) % width;
        let row = wrapped.saturating_sub(scroll).saturating_sub(1);
        frame.set_cursor_position(Position::new(
            body.x + cells(column),
            body.y + row.min(body.height.saturating_sub(1)),
        ));
    }
    frame.render_widget(
        Line::styled(
            "Tab moves · Ctrl-S goes on to sending · Esc throws it away",
            dim(),
        ),
        Rect {
            y: inner.bottom().saturating_sub(1),
            height: 1,
            ..inner
        },
    );
}

/// What opens first when there is no instance to send to: the mark, and
/// how to get one.
/// A sign-in waiting on a browser: the code to check, where to go, and the
/// same as a QR code for a phone, when there is room.
fn draw_sign_in(
    sign_in: &SignIn,
    qr: Option<&super::qr::Drawn>,
    choice: usize,
    frame: &mut Frame<'_>,
    area: Rect,
    hits: &mut Hits,
) {
    let title = format!("Sign in to {}", sign_in.host);
    if sign_in.code.is_empty() {
        let inner = dialog(frame, area, 60, 5, &title, hits);
        frame.render_widget(
            Line::styled(format!("Asking {}…", sign_in.host), dim()),
            inner,
        );
        buttons(frame, inner, &[("Cancel", Button::Close, true)], hits);
        return;
    }
    let lines = vec![
        Line::styled(
            "Open the link wherever you are signed in, a phone will do, and check that it \
             shows the same code:",
            dim(),
        ),
        Line::default(),
        Line::from(vec![
            Span::styled("Code  ", dim()),
            Span::styled(sign_in.code.clone(), bold().fg(accent())),
        ]),
        Line::from(vec![
            Span::styled("Link  ", dim()),
            Span::styled(
                sign_in.link.clone(),
                Style::new().fg(accent()).add_modifier(Modifier::UNDERLINED),
            ),
        ]),
        Line::default(),
        Line::from({
            vec![
                Span::styled(
                    SPINNER
                        .get(
                            usize::try_from(sign_in.started.elapsed().as_millis() / 100)
                                .unwrap_or(0)
                                % SPINNER.len(),
                        )
                        .copied()
                        .unwrap_or(' ')
                        .to_string(),
                    Style::new().fg(accent()),
                ),
                Span::styled(" Waiting for approval…", dim()),
            ]
        }),
    ];
    let inner = with_qr(
        frame,
        area,
        hits,
        (&title, 72),
        lines,
        qr.map(|qr| (qr, 1.0)),
    );
    buttons(
        frame,
        inner,
        &[
            ("Copy link", Button::CopyLink, choice == 0),
            ("Cancel", Button::Close, choice == 1),
        ],
        hits,
    );
}

fn draw_welcome(app: &App, frame: &mut Frame<'_>, area: Rect, hits: &mut Hits) {
    let choice = app.choice;
    let text = vec![
        Line::styled("tessera", bold().fg(accent())).centered(),
        Line::styled("Share files and folders by link", dim()).centered(),
        Line::default(),
        Line::from(vec![
            Span::styled("From scripts: ", dim()),
            Span::styled("tess send", bold()),
            Span::styled(", ", dim()),
            Span::styled("tess get", bold()),
            Span::styled(", ", dim()),
            Span::styled("tess --help", bold()),
        ])
        .centered(),
    ];
    let (inner, first) = if let Some(lower) = picture_dialog(app, frame, area, "", hits) {
        (lower, 1)
    } else {
        (
            dialog(frame, area, 64, cells(text.len()) + 4, "Welcome", hits),
            0,
        )
    };
    frame.render_widget(
        Paragraph::new(text),
        Rect {
            y: inner.y + first,
            height: inner.height.saturating_sub(first + 1),
            ..inner
        },
    );
    buttons(
        frame,
        inner,
        &[
            ("Sign in", Button::SignIn, choice == 0),
            ("Browse", Button::Close, choice == 1),
        ],
        hits,
    );
}

/// Cells the send form's labels take, the pointer and a space after included.
const LABEL: u16 = 12;

fn draw_form(app: &App, form: &Form, frame: &mut Frame<'_>, area: Rect, hits: &mut Hits) {
    let (inner, start) = if let Some(lower) = picture_dialog(app, frame, area, &form.summary, hits)
    {
        (lower, 1)
    } else {
        let height = 9 + u16::from(area.height >= 12) + u16::from(form.error.is_some());
        let inner = dialog(frame, area, 64, height, "Send", hits);
        frame.render_widget(
            Line::styled(fit(&form.summary, usize::from(inner.width)), bold()),
            panel::row(inner, 0),
        );
        (inner, if inner.height >= 8 { 2 } else { 1 })
    };
    // The pointer shows where the keys go; the label keeps to LABEL cells either
    // way, which the field positions below count on.
    let label = |field: Field, text: &'static str| {
        if form.focus == field {
            Span::styled(format!("› {text:<10}"), bold().fg(accent()))
        } else {
            Span::styled(format!("  {text:<10}"), dim())
        }
    };
    let row = |offset: u16| Rect {
        y: inner.y + offset,
        height: 1,
        ..inner
    };

    draw_encrypt(
        form,
        frame,
        row(start),
        label(Field::Encrypt, "Encrypt"),
        hits,
    );
    draw_password(
        form,
        frame,
        row(start + 1),
        label(Field::Password, "Password"),
        hits,
    );

    draw_expires(
        form,
        frame,
        row(start + 2),
        label(Field::Expires, "Expires"),
        hits,
    );

    let uses = row(start + 3);
    hits.push((uses, Hit::Button(Button::Field(Field::Uses))));
    frame.render_widget(
        Line::from(vec![
            label(Field::Uses, "Downloads"),
            Span::raw(form.uses.text().to_owned()),
            Span::styled(
                if form.uses.text().is_empty() {
                    "no limit"
                } else {
                    "  then it stops working"
                },
                dim(),
            ),
        ]),
        uses,
    );
    if form.focus == Field::Uses {
        frame.set_cursor_position(Position::new(
            uses.x + LABEL + cells(form.uses.caret()),
            uses.y,
        ));
    }

    if let Some(error) = &form.error {
        let offset = if inner.height < 7 { 0 } else { start + 4 };
        fill(frame, row(offset), theme::base());
        frame.render_widget(
            Line::styled(error.clone(), theme::wrong().bg(theme::base())),
            row(offset),
        );
    }
    buttons(
        frame,
        inner,
        &[
            (
                "Send",
                Button::Field(Field::Send),
                form.focus == Field::Send,
            ),
            (
                "Cancel",
                Button::Field(Field::Cancel),
                form.focus == Field::Cancel,
            ),
        ],
        hits,
    );
}

fn draw_encrypt(
    form: &Form,
    frame: &mut Frame<'_>,
    encrypt: Rect,
    label: Span<'static>,
    hits: &mut Hits,
) {
    hits.push((encrypt, Hit::Button(Button::Field(Field::Encrypt))));
    frame.render_widget(
        Line::from(vec![
            label,
            Span::styled(
                if form.encrypt { "● On " } else { "○ Off" },
                if form.encrypt {
                    theme::done().add_modifier(Modifier::BOLD)
                } else {
                    Style::new()
                },
            ),
            Span::styled(
                if encrypt.width < 45 {
                    if form.encryption { "" } else { "  N/A" }
                } else if form.encryption {
                    "  Encrypt before upload"
                } else {
                    "  Unavailable for this share"
                },
                dim(),
            ),
        ]),
        encrypt,
    );
}

fn draw_password(
    form: &Form,
    frame: &mut Frame<'_>,
    password: Rect,
    label: Span<'static>,
    hits: &mut Hits,
) {
    hits.push((password, Hit::Button(Button::Field(Field::Password))));
    let shown = form.password.shown();
    let typed = form.password.text().chars().count();
    let note = if typed == 0 {
        "none".to_owned()
    } else if form.encrypt && typed < tessera_crypto::MIN_PASSWORD_CHARS {
        format!(
            "  {typed}/{}: the key comes from it",
            tessera_crypto::MIN_PASSWORD_CHARS
        )
    } else if form.encrypt {
        "  the key comes from it".to_owned()
    } else {
        "  asked before download".to_owned()
    };
    frame.render_widget(
        Line::from(vec![
            label,
            Span::raw(shown.clone()),
            Span::styled(note, dim()),
        ]),
        password,
    );
    if form.focus == Field::Password {
        let before: String = shown.chars().take(form.password.caret()).collect();
        frame.set_cursor_position(Position::new(
            password.x + LABEL + cells(width_of(&before)),
            password.y,
        ));
    }
}

/// The expiry row of the send form, with arrows to click through the choices.
fn draw_expires(
    form: &Form,
    frame: &mut Frame<'_>,
    expires: Rect,
    label: Span<'static>,
    hits: &mut Hits,
) {
    let choice = form
        .expiries
        .get(form.expiry)
        .map_or("", |(_, label)| label.as_str());
    hits.push((
        Rect {
            width: LABEL + 2,
            ..expires
        },
        Hit::Button(Button::Field(Field::Expires)),
    ));
    hits.push((
        Rect::new(expires.x + LABEL, expires.y, 2, 1),
        Hit::Button(Button::ExpiresPrevious),
    ));
    let next_at = expires.x + LABEL + 2 + cells(width_of(choice)) + 1;
    hits.push((
        Rect::new(next_at, expires.y, 2, 1),
        Hit::Button(Button::ExpiresNext),
    ));
    frame.render_widget(
        Line::from(vec![
            label,
            Span::styled("‹ ", Style::new().fg(accent())),
            Span::raw(choice.to_owned()),
            Span::styled(" ›", Style::new().fg(accent())),
            Span::styled(
                if form.expiry == 0 && expires.width >= 45 && choice != "Default" {
                    "  Instance default"
                } else {
                    ""
                },
                dim(),
            ),
        ]),
        expires,
    );
}

/// How far `transfer` has got: its file, a bar, and bytes and speed.
fn transfer_lines(transfer: &Transfer, width: usize) -> [Line<'static>; 2] {
    let progress = transfer.progress.borrow();
    let (filled, empty) = crate::style::bar(progress.done, progress.total, width.saturating_sub(7));
    let percent = progress
        .done
        .saturating_mul(100)
        .checked_div(progress.total)
        .unwrap_or(0);
    let overall = progress.overall();
    let elapsed = transfer.started.elapsed().as_millis().max(1);
    let rate = if elapsed > 500 && overall > 0 {
        // Whole bytes are all a rate needs.
        let per_second = u64::try_from(u128::from(overall) * 1000 / elapsed).unwrap_or(u64::MAX);
        format!(" · {}/s", bytes(per_second))
    } else {
        String::new()
    };
    let total = match progress.all {
        Some(all) => format!("{} of {}{rate}", bytes(overall), bytes(all)),
        None => format!("{}{rate}", bytes(overall)),
    };
    let name = if progress.name.is_empty() {
        "Starting…".to_owned()
    } else {
        progress.name.clone()
    };
    [
        Line::from(vec![
            Span::styled(filled, Style::new().fg(accent())),
            Span::styled(empty, dim()),
            Span::raw(format!(" {percent:>3}%")),
        ]),
        Line::styled(
            format!("{} · {total}", fit(&name, width.saturating_sub(30))),
            dim(),
        ),
    ]
}

/// A transfer being watched: how far it has got in dots, a bar, and its
/// speed.
fn draw_sending(
    app: &App,
    transfer: &Transfer,
    frame: &mut Frame<'_>,
    area: Rect,
    hits: &mut Hits,
) {
    let (verb, what) = transfer
        .title
        .split_once(' ')
        .unwrap_or((&transfer.title, ""));
    let (inner, first) = watched_dialog(app, frame, area, (verb, what), hits);
    dots::bar(
        frame.buffer_mut(),
        panel::row(inner, first),
        app.stage.front.level(),
        (theme::accent_rgb(), theme::base_rgb()),
    );
    let [_, detail] = transfer_lines(transfer, usize::from(inner.width));
    frame.render_widget(detail, panel::row(inner, first + 1));
    buttons(
        frame,
        inner,
        &[
            ("Hide", Button::Close, app.choice == 0),
            ("Stop", Button::Stop, app.choice == 1),
        ],
        hits,
    );
}

/// The same once it is through, for a moment.
fn draw_landed(app: &App, what: &str, frame: &mut Frame<'_>, area: Rect, hits: &mut Hits) {
    let (inner, first) = watched_dialog(app, frame, area, ("Done", what), hits);
    dots::bar(
        frame.buffer_mut(),
        panel::row(inner, first),
        1.0,
        (theme::done_rgb(), theme::base_rgb()),
    );
}

/// The dialog of a transfer, and the row its bar goes on.
fn watched_dialog(
    app: &App,
    frame: &mut Frame<'_>,
    area: Rect,
    (verb, what): (&str, &str),
    hits: &mut Hits,
) -> (Rect, u16) {
    if let Some(lower) = picture_dialog(app, frame, area, what, hits) {
        return (lower, 1);
    }
    let inner = dialog(frame, area, 64, 8, verb, hits);
    frame.render_widget(
        Line::styled(fit(what, usize::from(inner.width)), bold()),
        panel::row(inner, 0),
    );
    (inner, 1)
}

/// The transfers under way, each with its progress; the keys pick one to stop.
fn draw_transfers(app: &App, row: usize, frame: &mut Frame<'_>, area: Rect, hits: &mut Hits) {
    let shown = app
        .transfers
        .len()
        .min(usize::from(area.height.saturating_sub(6)) / 4)
        .max(1);
    let inner = dialog(frame, area, 72, cells(shown * 4 + 3), "Under way", hits);
    let first = row.saturating_sub(shown - 1);
    for (index, transfer) in app.transfers.iter().enumerate().skip(first).take(shown) {
        let y = inner.y + cells((index - first) * 4);
        let focused = index == row;
        let pointer = if focused { "› " } else { "  " };
        let title_style = if focused { bold().fg(accent()) } else { bold() };
        frame.render_widget(
            Line::styled(
                format!(
                    "{pointer}{}",
                    fit(&transfer.title, usize::from(inner.width) - 2)
                ),
                title_style,
            ),
            Rect::new(inner.x, y, inner.width, 1),
        );
        let [bar, detail] = transfer_lines(transfer, usize::from(inner.width).saturating_sub(2));
        frame.render_widget(
            Paragraph::new(vec![bar, detail]),
            Rect::new(inner.x + 2, y + 1, inner.width.saturating_sub(2), 2),
        );
    }
    frame.render_widget(
        Line::styled(
            "↑↓ picks · Del stops it · Esc hides; they keep going",
            dim(),
        ),
        Rect::new(inner.x, inner.bottom().saturating_sub(2), inner.width, 1),
    );
    buttons(
        frame,
        inner,
        &[
            ("Stop", Button::Stop, app.choice == 0),
            ("Hide", Button::Close, app.choice == 1),
        ],
        hits,
    );
}

fn draw_help(app: &App, scroll: usize, frame: &mut Frame<'_>, area: Rect, hits: &mut Hits) {
    let mut lines = Vec::new();
    lines.push(
        Line::from(vec![
            Span::styled("tess ", bold().fg(accent())),
            Span::styled(crate::VERSION, dim()),
        ])
        .centered(),
    );
    lines.push(Line::default());
    for action in Action::ALL {
        let keys: Vec<String> = app.keymap.keys(action).map(|key| key.to_string()).collect();
        if keys.is_empty() {
            continue;
        }
        lines.push(Line::from(vec![
            Span::styled(format!("{:<20}", keys.join(" ")), bold()),
            Span::raw(action.describe()),
            Span::styled(format!("  {}", action.name()), dim()),
        ]));
    }
    lines.push(Line::default());
    for (what, does) in [
        ("Drag", "Select text; letting go copies it"),
        ("Click", "Pick a row; on its box, mark it"),
        ("Ctrl-click", "Mark a row"),
        ("Double-click", "Open a folder; on a file, send"),
        ("Right-click", "What can be done there"),
        ("Paste a link", "Download it into this folder"),
    ] {
        lines.push(Line::from(vec![
            Span::styled(format!("{what:<20}"), bold()),
            Span::raw(does),
        ]));
    }
    lines.push(Line::default());
    let config = crate::config::default_path()
        .map(|path| tilde(&path))
        .unwrap_or_default();
    lines.push(Line::styled(
        "Change keys by the names on the right, under [ui.bindings] in",
        dim(),
    ));
    lines.push(Line::styled(config, dim()));
    let height = cells(lines.len() + 4).min(area.height.saturating_sub(2));
    let inner = dialog(frame, area, 76, height, "Keys", hits);
    let visible = usize::from(inner.height.saturating_sub(1));
    let scroll = scroll.min(lines.len().saturating_sub(visible));
    frame.render_widget(
        Paragraph::new(lines).scroll((cells(scroll), 0)),
        Rect {
            height: inner.height.saturating_sub(1),
            ..inner
        },
    );
    buttons(frame, inner, &[("Close", Button::Close, true)], hits);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_marked_folder_can_be_sent_in_a_small_or_large_terminal() {
        use ratatui::{Terminal, backend::TestBackend};

        use crate::{
            client::Client,
            config::Ui,
            ui::{files::Browser, keys::Keymap},
        };

        let temp = tempfile::tempdir().expect("temporary folder");
        let dir = temp.path().join("trip");
        std::fs::create_dir(&dir).expect("folder");
        std::fs::write(dir.join("lake.jpg"), b"one").expect("first file");
        std::fs::write(dir.join("pier.jpg"), b"two").expect("second file");
        let ui = Ui::default();
        let keys = Keymap::new(ui.keys, &ui.bindings).expect("default keys");
        let browser = Browser::new(temp.path().to_owned(), false, ui.sort);
        let client = Client::new("http://localhost".parse().expect("url"), None).expect("client");
        let mut app = App::new(keys, true, browser, Some(client));
        app.browser.select("trip");
        app.act(Action::Mark);
        app.act(Action::Send);
        for (width, height) in [(30, 8), (40, 14), (80, 24), (120, 35)] {
            let mut terminal = Terminal::new(TestBackend::new(width, height)).expect("terminal");
            let screen = terminal.draw(|frame| draw(&mut app, frame)).expect("frame");
            let text = screen
                .buffer
                .content()
                .iter()
                .map(ratatui::buffer::Cell::symbol)
                .collect::<String>();
            for label in [
                "trip/ · 2 files",
                "Encrypt",
                "Password",
                "Expires",
                "Downloads",
                "Cancel",
            ] {
                assert!(text.contains(label), "{width}x{height}: {label}");
            }
            let send = app
                .hits
                .iter()
                .find(|(_, hit)| matches!(hit, Hit::Button(Button::Field(Field::Send))))
                .expect("send button");
            let label = (send.0.left()..send.0.right())
                .filter_map(|x| screen.buffer.cell((x, send.0.y)))
                .map(ratatui::buffer::Cell::symbol)
                .collect::<String>();
            assert_eq!(label.trim(), "Send");
        }
    }

    #[test]
    fn a_transfer_watched_to_its_end_lands_before_its_link_shows() {
        use ratatui::{Terminal, backend::TestBackend};

        use crate::{
            client::Client,
            config::Ui,
            ui::{files::Browser, keys::Keymap},
        };

        let temp = tempfile::tempdir().expect("temporary folder");
        let ui = Ui::default();
        let keys = Keymap::new(ui.keys, &ui.bindings).expect("default keys");
        let browser = Browser::new(temp.path().to_owned(), false, ui.sort);
        let client = Client::new("http://localhost".parse().expect("url"), None).expect("client");
        let mut app = App::new(keys, true, browser, Some(client));
        let sent = || Modal::Sent {
            link: "http://localhost/s/9PDRJTD7#key".to_owned(),
            what: "lake.jpg · 2 MB".to_owned(),
            skipped: 0,
            qr: true,
        };
        app.modal = Some(Modal::Landed {
            what: "lake.jpg · 2 MB".to_owned(),
            at: std::time::Instant::now(),
            next: Box::new(sent()),
        });
        let text = |app: &mut App, width, height| {
            let mut terminal = Terminal::new(TestBackend::new(width, height)).expect("terminal");
            let screen = terminal.draw(|frame| draw(app, frame)).expect("frame");
            screen
                .buffer
                .content()
                .iter()
                .map(ratatui::buffer::Cell::symbol)
                .collect::<String>()
        };
        for (width, height) in [(30, 8), (80, 24), (120, 35)] {
            assert!(text(&mut app, width, height).contains("lake.jpg"));
        }
        // Any key goes straight on.
        app.handle(crossterm::event::Event::Key(
            crossterm::event::KeyCode::Enter.into(),
        ));
        assert!(matches!(app.modal, Some(Modal::Sent { .. })));
        let text = text(&mut app, 80, 24);
        assert!(text.contains("9PDR JTD7"), "the code without the key");
    }

    #[test]
    fn long_names_are_cut_where_they_stop_mattering() {
        assert_eq!(fit("report.pdf", 20), "report.pdf");
        assert_eq!(fit("quarterly-report.pdf", 10), "quarterly…");
        assert_eq!(fit("報告書.pdf", 5), "報告…");
        assert_eq!(fit_left("/home/me/projects/tessera", 12), "…cts/tessera");
    }

    #[test]
    fn an_expiry_reads_as_the_local_clock_does() {
        let taipei = time::UtcOffset::from_hms(8, 0, 0).expect("an offset");
        assert_eq!(
            when(Some("2026-10-26T01:56:00Z"), taipei),
            "2026-10-26 09:56"
        );
        assert_eq!(
            when(Some("2026-10-25T23:30:00Z"), taipei),
            "2026-10-26 07:30"
        );
        assert_eq!(when(None, taipei), "");
    }

    #[test]
    fn the_list_scrolls_only_as_far_as_the_cursor_needs() {
        assert_eq!(scrolled(0, 3, 10), 0);
        assert_eq!(scrolled(0, 12, 10), 3);
        assert_eq!(scrolled(5, 2, 10), 2);
        assert_eq!(scrolled(5, 9, 10), 5);
    }
}
