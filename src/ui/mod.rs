//! Drawing. Everything here is a pure function of [`App`] state; the only
//! thing written back is the frame's geometry (for paging and the mouse).

pub mod panes;

use ratatui::buffer::Buffer;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, BorderType, Clear, Padding, Paragraph};
use ratatui::Frame;
use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};

use crate::action::Action;
use crate::app::{App, FileSlot, FileView, Geometry, Level, Mode, Pane, TreeRow};
use crate::config::keymap::format_sequence;
use crate::config::{ColorDepth, IconSet, LayoutMode, Rgb, Theme};
use crate::core::{HunkKind, HunkStatus};
use crate::git::blame::relative_time;

/// A theme bound to the terminal's color depth.
pub struct Palette<'a> {
    pub theme: &'a Theme,
    pub depth: ColorDepth,
}

impl Palette<'_> {
    pub fn color(&self, rgb: Rgb) -> Color {
        self.depth.color(rgb)
    }

    pub fn style(&self, fg: Rgb, bg: Rgb) -> Style {
        Style::new().fg(self.color(fg)).bg(self.color(bg))
    }

    fn base(&self) -> Style {
        self.style(self.theme.fg, self.theme.bg)
    }

    fn bar(&self) -> Style {
        self.style(self.theme.fg, self.theme.surface)
    }
}

/// Glyphs for line states and decorations, per [`IconSet`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Symbols {
    pub accepted: &'static str,
    pub rejected: &'static str,
    pub unresolved: &'static str,
    pub modified: &'static str,
    pub superseded: &'static str,
    pub from_source: &'static str,
    pub from_target: &'static str,
    pub bar: &'static str,
    pub no_eol: &'static str,
    pub arrow: &'static str,
    pub dot: &'static str,
    pub minimap: &'static str,
    /// Rule under a pane header.
    pub rule: &'static str,
    /// Vertical divider between panes.
    pub separator: &'static str,
    /// One cell of the progress bar.
    pub progress: &'static str,
    /// Rounded ends of "pill" labels; empty when the font has none.
    pub cap_left: &'static str,
    pub cap_right: &'static str,
    // Decorative icons; empty when the icon set has none.
    pub app: &'static str,
    pub branch: &'static str,
    pub merge: &'static str,
    pub file: &'static str,
    pub folder: &'static str,
    pub keys: &'static str,
    pub info: &'static str,
    pub success: &'static str,
    pub warn: &'static str,
    pub error: &'static str,
    pub save: &'static str,
}

impl Symbols {
    /// Nerd Font icons (Font Awesome, Octicons and Powerline ranges).
    pub const NERD: Symbols = Symbols {
        accepted: "\u{f00c}",
        rejected: "\u{f00d}",
        unresolved: "\u{f128}",
        modified: "\u{f040}",
        superseded: "·",
        from_source: "\u{f0d9}",
        from_target: "\u{f0da}",
        bar: "▎",
        no_eol: "\u{f05e} no newline at end of file",
        arrow: "\u{f061}",
        dot: "\u{f111}",
        minimap: "▐",
        rule: "▔",
        separator: "│",
        progress: "━",
        cap_left: "\u{e0b6}",
        cap_right: "\u{e0b4}",
        app: "\u{e727}",
        branch: "\u{e0a0}",
        merge: "\u{f419}",
        file: "\u{f15c}",
        folder: "\u{f07c}",
        keys: "\u{f11c}",
        info: "\u{f05a}",
        success: "\u{f058}",
        warn: "\u{f071}",
        error: "\u{f057}",
        save: "\u{f0c7}",
    };

    pub const UNICODE: Symbols = Symbols {
        accepted: "✓",
        rejected: "✗",
        unresolved: "?",
        modified: "~",
        superseded: "·",
        from_source: "◀",
        from_target: "▶",
        bar: "▎",
        no_eol: "⊘ no newline at end of file",
        arrow: "→",
        dot: "●",
        minimap: "▐",
        rule: "▔",
        separator: "│",
        progress: "━",
        cap_left: "",
        cap_right: "",
        app: "",
        branch: "",
        merge: "",
        file: "",
        folder: "▾",
        keys: "",
        info: "",
        success: "✓",
        warn: "!",
        error: "✗",
        save: "",
    };

    pub const ASCII: Symbols = Symbols {
        accepted: "+",
        rejected: "x",
        unresolved: "?",
        modified: "~",
        superseded: ".",
        from_source: "<",
        from_target: ">",
        bar: "|",
        no_eol: "\\ no newline at end of file",
        arrow: "->",
        dot: "*",
        minimap: "|",
        rule: "-",
        separator: "|",
        progress: "=",
        success: "+",
        error: "x",
        folder: "",
        ..Symbols::UNICODE
    };

    pub fn for_config(icons: IconSet) -> &'static Symbols {
        match icons {
            IconSet::Nerd => &Symbols::NERD,
            IconSet::Unicode => &Symbols::UNICODE,
            IconSet::Ascii => &Symbols::ASCII,
        }
    }
}

/// `icon` followed by a space, or nothing when the icon set has no glyph.
pub(crate) fn icon(glyph: &str) -> String {
    if glyph.is_empty() {
        String::new()
    } else {
        format!("{glyph} ")
    }
}

pub(crate) fn border_type(icons: IconSet) -> BorderType {
    match icons {
        IconSet::Ascii => BorderType::Plain,
        _ => BorderType::Rounded,
    }
}

/// A rounded label: `text` on a `color` background.
fn pill<'a>(text: String, color: Rgb, on: Rgb, p: &Palette, symbols: &Symbols) -> Vec<Span<'a>> {
    let cap = p.style(color, on);
    vec![
        Span::styled(symbols.cap_left, cap),
        Span::styled(
            text,
            p.style(p.theme.bg, color).add_modifier(Modifier::BOLD),
        ),
        Span::styled(symbols.cap_right, cap),
    ]
}

/// Rows a pane spends on its header strip and the rule under it.
const PANE_HEADER: u16 = 2;

/// Draw one frame.
pub fn draw(frame: &mut Frame, app: &mut App) {
    let area = frame.area();
    let theme = app.theme().clone();
    let palette = Palette {
        theme: &theme,
        depth: app.depth,
    };
    let symbols = Symbols::for_config(app.config.ui.icons);
    frame.buffer_mut().set_style(area, palette.base());

    // The tree replaces the tabs; a narrow terminal keeps its width for text.
    let show_tree = app.file_tree && area.width >= TREE_MIN_SCREEN;
    let [title, tabs, body, status] = Layout::vertical([
        Constraint::Length(1),
        Constraint::Length(u16::from(!show_tree)),
        Constraint::Min(PANE_HEADER + 1),
        Constraint::Length(1),
    ])
    .areas(area);
    let tree = app.tree();
    let tree_width = if show_tree {
        tree_width(&tree, area.width)
    } else {
        0
    };
    let [sidebar, body] =
        Layout::horizontal([Constraint::Length(tree_width), Constraint::Min(0)]).areas(body);

    let minimap_width = u16::from(app.config.ui.minimap);
    let [body, minimap] =
        Layout::horizontal([Constraint::Min(0), Constraint::Length(minimap_width)]).areas(body);
    let outer = pane_areas(app, body);

    // Headers first: what is left below them defines this frame's geometry.
    let mut inner = [Rect::default(); 3];
    for pane in Pane::ALL {
        inner[pane.index()] =
            draw_pane_header(frame, outer[pane.index()], app, pane, &palette, symbols);
    }
    let height = inner.iter().map(|r| r.height).min().unwrap_or(0) as usize;
    let (tree_list, tree_scroll) = if show_tree {
        draw_file_tree(frame, sidebar, app, &tree, &palette, symbols)
    } else {
        (Rect::default(), 0)
    };
    app.geometry = Geometry {
        panes: inner,
        height,
        tree: tree_list,
        tree_scroll,
    };
    let scrolloff = app.config.ui.scrolloff as usize;
    if let Some(view) = app.files[app.current].view.as_mut() {
        view.ensure_visible(height, scrolloff);
    }

    // A quiet divider in the one-column gap between neighbouring panes.
    let neighbours: &[(Pane, Pane)] = match app.layout {
        LayoutMode::Columns => &[(Pane::Source, Pane::Result), (Pane::Result, Pane::Target)],
        LayoutMode::Stacked => &[(Pane::Source, Pane::Target)],
    };
    for (left, right) in neighbours {
        let (left, right) = (inner[left.index()], inner[right.index()]);
        if left.right() < right.x {
            for y in left.y..left.bottom() {
                frame.buffer_mut().set_string(
                    left.right(),
                    y,
                    symbols.separator,
                    palette.style(theme.surface, theme.bg),
                );
            }
        }
    }

    if let Some(view) = app.view() {
        for pane in Pane::ALL {
            let widget = panes::PaneWidget {
                view,
                pane,
                focused: app.focus == pane,
                palette: &palette,
                symbols,
                line_numbers: app.config.ui.line_numbers,
                tab_width: app.config.ui.tab_width as usize,
                italic: app.config.ui.italic,
            };
            frame.render_widget(widget, inner[pane.index()]);
        }
        if minimap.width > 0 {
            let track = Rect {
                y: minimap.y + PANE_HEADER.min(minimap.height),
                height: minimap.height.saturating_sub(PANE_HEADER),
                ..minimap
            };
            draw_minimap(frame.buffer_mut(), track, view, &palette, symbols);
        }
    }

    draw_title(frame, title, app, &palette, symbols);
    if !show_tree {
        draw_tabs(frame, tabs, app, &palette, symbols);
    }
    draw_status(frame, status, app, &palette, symbols);
    if app.mode == Mode::Normal {
        draw_blame(frame, body, app, &palette, symbols);
    }

    match app.mode {
        Mode::Normal => {}
        Mode::Help { scroll } => draw_help(frame, area, app, &palette, symbols, scroll),
        // With the tree on screen the selection is shown there.
        Mode::Files { .. } if show_tree => {}
        Mode::Files { selected } => draw_files(frame, area, app, &palette, symbols, selected),
        Mode::ConfirmQuit => draw_confirm(frame, area, app, &palette, symbols),
    }
}

/// Outer rectangles of the source, result and target panes.
fn pane_areas(app: &App, body: Rect) -> [Rect; 3] {
    let [s, r, t] = app.ratio;
    match app.layout {
        LayoutMode::Columns => Layout::horizontal([
            Constraint::Fill(s),
            Constraint::Fill(r),
            Constraint::Fill(t),
        ])
        .spacing(1)
        .areas(body),
        LayoutMode::Stacked => {
            let percent = app.config.ui.stacked_result_percent.clamp(10, 90);
            let [top, bottom] = Layout::vertical([
                Constraint::Percentage(100 - percent),
                Constraint::Percentage(percent),
            ])
            .areas(body);
            let [source, target] = Layout::horizontal([Constraint::Fill(s), Constraint::Fill(t)])
                .spacing(1)
                .areas(top);
            [source, bottom, target]
        }
    }
}

/// What a pane is called, what it shows and its identity color.
struct PaneIdentity {
    name: &'static str,
    detail: String,
    /// The pane's role in git's terms.
    role: &'static str,
    color: Rgb,
}

fn pane_identity(app: &App, pane: Pane, theme: &Theme) -> PaneIdentity {
    match pane {
        Pane::Source => PaneIdentity {
            name: "SOURCE",
            detail: app.context.source_label.clone(),
            role: "theirs",
            color: theme.source,
        },
        Pane::Result => PaneIdentity {
            name: "RESULT",
            detail: app.current_path().to_owned(),
            role: "merged",
            color: theme.accent,
        },
        Pane::Target => PaneIdentity {
            name: "TARGET",
            detail: app.context.target_label.clone(),
            role: "ours",
            color: theme.target,
        },
    }
}

/// Draw a pane's header strip and the rule under it; returns the area left
/// for the pane's text.
fn draw_pane_header(
    frame: &mut Frame,
    area: Rect,
    app: &App,
    pane: Pane,
    p: &Palette,
    symbols: &Symbols,
) -> Rect {
    let theme = p.theme;
    let focused = app.focus == pane;
    let id = pane_identity(app, pane, theme);
    let glyph = match pane {
        Pane::Result => symbols.merge,
        _ => symbols.branch,
    };
    let on = |color: Rgb| p.style(color, theme.bg);

    if area.height >= 1 {
        let strip = Rect { height: 1, ..area };
        let role = Span::styled(format!("{} ", id.role), on(theme.muted));
        let role_width = (role.width() as u16).min(strip.width);
        let [left, right] =
            Layout::horizontal([Constraint::Min(0), Constraint::Length(role_width)]).areas(strip);
        let title = Line::from(vec![
            Span::styled(
                format!(" {}{} ", icon(glyph), id.name),
                on(id.color).add_modifier(Modifier::BOLD),
            ),
            Span::styled(
                format!(" {}  ", id.detail),
                on(if focused { theme.fg } else { theme.muted }),
            ),
        ]);
        frame.render_widget(Paragraph::new(title).style(p.base()), left);
        frame.render_widget(Paragraph::new(role).style(p.base()), right);
    }
    if area.height >= 2 {
        // The focused pane is underlined in its own color.
        let color = if focused { id.color } else { theme.border };
        frame.buffer_mut().set_string(
            area.x,
            area.y + 1,
            symbols.rule.repeat(area.width as usize),
            on(color),
        );
    }
    Rect {
        y: area.y + PANE_HEADER.min(area.height),
        height: area.height.saturating_sub(PANE_HEADER),
        ..area
    }
}

/// Overview of the whole file: where the changes and open conflicts are.
fn draw_minimap(buf: &mut Buffer, area: Rect, view: &FileView, p: &Palette, symbols: &Symbols) {
    let theme = p.theme;
    let total = view.rows.total().max(1);
    let track = area;
    let cells = track.height as usize;
    if cells == 0 {
        return;
    }
    // Scale the file onto the track; a file shorter than the track maps 1:1.
    let cells = cells.min(total);
    let cell_of = |row: usize| (row * cells / total).min(cells - 1);
    let mut marks: Vec<Option<(u8, Rgb)>> = vec![None; cells];
    for (hunk, h) in view.session.hunks().iter().enumerate() {
        if h.kind == HunkKind::Unchanged {
            continue;
        }
        let mark = match view.session.status(hunk) {
            HunkStatus::Unresolved | HunkStatus::Partial => (3, theme.conflict),
            HunkStatus::Modified => (2, theme.modified),
            HunkStatus::Resolved => (1, theme.accepted),
            HunkStatus::Auto | HunkStatus::Unchanged => (0, theme.muted),
        };
        let start = view.rows.start(hunk);
        let (first, last) = (cell_of(start), cell_of(start + view.rows.height(hunk) - 1));
        for slot in &mut marks[first..=last] {
            if slot.is_none_or(|(priority, _)| priority < mark.0) {
                *slot = Some(mark);
            }
        }
    }
    let viewport =
        cell_of(view.scroll)..=cell_of((view.scroll + track.height as usize).saturating_sub(1));
    for (cell, mark) in marks.iter().enumerate() {
        let bg = if viewport.contains(&cell) {
            theme.cursor
        } else {
            theme.bg
        };
        let (symbol, fg) = match mark {
            Some((_, color)) => (symbols.minimap, *color),
            None => (" ", theme.muted),
        };
        buf.set_string(area.x, track.y + cell as u16, symbol, p.style(fg, bg));
    }
}

fn draw_title(frame: &mut Frame, area: Rect, app: &App, p: &Palette, symbols: &Symbols) {
    const BAR_WIDTH: usize = 20;
    let theme = p.theme;
    let bar = p.bar();
    let on_bar = |color: Rgb| p.style(color, theme.surface);
    let bold = Modifier::BOLD;

    let mut left = pill(
        format!(" {}mcr ", icon(symbols.app)),
        theme.accent,
        theme.surface,
        p,
        symbols,
    );
    left.extend([
        Span::styled(
            format!("  {}  ", app.context.operation),
            on_bar(theme.muted),
        ),
        Span::styled(
            format!("{}{}", icon(symbols.branch), app.context.source_label),
            on_bar(theme.source).add_modifier(bold),
        ),
        Span::styled(format!("  {}  ", symbols.arrow), on_bar(theme.muted)),
        Span::styled(
            format!("{}{}", icon(symbols.branch), app.context.target_label),
            on_bar(theme.target).add_modifier(bold),
        ),
    ]);

    let mut right = Vec::new();
    if let Some(view) = app.view() {
        let (text, color) = match (view.is_dirty(), view.last_save) {
            (true, _) => (format!("{} unsaved", symbols.dot), theme.unresolved),
            (false, Some(save)) if save.staged => (
                format!("{}saved · staged", icon(symbols.save)),
                theme.accepted,
            ),
            (false, Some(_)) => (format!("{}saved", icon(symbols.save)), theme.muted),
            (false, None) => (String::new(), theme.muted),
        };
        if !text.is_empty() {
            right.push(Span::styled(format!("{text}   "), on_bar(color)));
        }
        // Progress of this file: resolved conflicts out of all conflicts;
        // hunks git merged on its own were never in question.
        let stats = view.session.stats();
        let resolved = stats.conflicts.saturating_sub(stats.open);
        let filled = (resolved * BAR_WIDTH)
            .checked_div(stats.conflicts)
            .unwrap_or(BAR_WIDTH);
        let done = stats.open == 0;
        right.push(Span::styled(
            symbols.progress.repeat(filled),
            on_bar(theme.accepted),
        ));
        right.push(Span::styled(
            symbols.progress.repeat(BAR_WIDTH - filled),
            on_bar(theme.border),
        ));
        right.push(Span::styled(
            format!("  {resolved}/{} conflicts ", stats.conflicts),
            on_bar(if done { theme.accepted } else { theme.fg }).add_modifier(bold),
        ));
    }

    let right = Line::from(right);
    let right_width = (right.width() as u16).min(area.width);
    let [left_area, right_area] =
        Layout::horizontal([Constraint::Min(0), Constraint::Length(right_width)]).areas(area);
    frame.buffer_mut().set_style(area, bar);
    frame.render_widget(Paragraph::new(Line::from(left)).style(bar), left_area);
    frame.render_widget(Paragraph::new(right).style(bar), right_area);
}

/// One tab per conflicted file, with what is left to do in it.
fn draw_tabs(frame: &mut Frame, area: Rect, app: &App, p: &Palette, symbols: &Symbols) {
    let theme = p.theme;
    frame.buffer_mut().set_style(area, p.bar());

    let mut tabs: Vec<Vec<Span>> = Vec::new();
    for (index, file) in app.files.iter().enumerate() {
        let current = index == app.current;
        let bg = if current { theme.bg } else { theme.surface };
        let mut name = p.style(if current { theme.fg } else { theme.muted }, bg);
        if current {
            name = name.add_modifier(Modifier::BOLD);
        }
        let mut tab = vec![Span::styled(
            format!(" {}{} ", icon(symbols.file), file.entry.path),
            name,
        )];
        let open = file.view.as_ref().map(|view| view.session.stats().open);
        tab.push(match (&file.entry.unsupported, open) {
            (Some(_), _) => {
                Span::styled(format!("{} ", symbols.rejected), p.style(theme.muted, bg))
            }
            (None, None) if file.entry.resolved => Span::styled(
                format!("{} ", symbols.accepted),
                p.style(theme.accepted, bg),
            ),
            (None, None) => Span::styled(
                format!("{} ", symbols.unresolved),
                p.style(theme.unresolved, bg),
            ),
            (None, Some(0)) => Span::styled(
                format!("{} ", symbols.accepted),
                p.style(theme.accepted, bg),
            ),
            (None, Some(n)) if current => Span::styled(
                format!(" {n} "),
                p.style(theme.bg, theme.conflict)
                    .add_modifier(Modifier::BOLD),
            ),
            (None, Some(n)) => Span::styled(format!(" {n} "), p.style(theme.conflict, bg)),
        });
        tab.push(Span::styled(" ", p.style(theme.fg, bg)));
        tabs.push(tab);
    }

    // Keep the current tab on screen: drop tabs from the left until it fits.
    let tab_width = |tab: &Vec<Span>| tab.iter().map(Span::width).sum::<usize>();
    let mut first = 0;
    while first < app.current
        && tabs[first..=app.current]
            .iter()
            .map(tab_width)
            .sum::<usize>()
            + 1
            > area.width as usize
    {
        first += 1;
    }
    let mut spans = vec![Span::styled(" ", p.bar())];
    spans.extend(tabs.into_iter().skip(first).flatten());
    frame.render_widget(Paragraph::new(Line::from(spans)).style(p.bar()), area);
}

/// "Hunk 2/5 · conflict · 3 lines pending" for the hunk under the cursor.
fn hunk_summary(view: &FileView) -> (String, HunkStatus) {
    let (hunk, _) = view.position();
    let session = &view.session;
    if session.hunks().is_empty() {
        return ("Empty file".to_owned(), HunkStatus::Unchanged);
    }
    let status = session.status(hunk);
    let kind = session.hunk(hunk).kind;
    if kind == HunkKind::Unchanged && status == HunkStatus::Unchanged {
        return ("Unchanged in both branches".to_owned(), status);
    }
    let changes = session
        .hunks()
        .iter()
        .filter(|h| h.kind != HunkKind::Unchanged)
        .count();
    let ordinal = session.hunks()[..=hunk]
        .iter()
        .filter(|h| h.kind != HunkKind::Unchanged)
        .count();
    let kind_text = match kind {
        HunkKind::Unchanged => "unchanged",
        HunkKind::SourceOnly => "changed in source only",
        HunkKind::TargetOnly => "changed in target only",
        HunkKind::BothSame => "same change in both",
        HunkKind::Conflict => "conflict",
    };
    let pending = session.pending(hunk);
    let lines = if pending == 1 { "" } else { "s" };
    let status_text = match status {
        HunkStatus::Unchanged => "unchanged".to_owned(),
        HunkStatus::Auto => "merged automatically".to_owned(),
        HunkStatus::Unresolved => format!("{pending} line{lines} pending"),
        HunkStatus::Partial => format!("partial, {pending} line{lines} pending"),
        HunkStatus::Resolved => "resolved".to_owned(),
        HunkStatus::Modified => "edited by hand".to_owned(),
    };
    let position = if kind == HunkKind::Unchanged {
        String::new()
    } else {
        format!("Hunk {ordinal}/{changes} · ")
    };
    (format!("{position}{kind_text} · {status_text}"), status)
}

/// Bottom line: the focused pane, then the latest feedback or key hints.
fn draw_status(frame: &mut Frame, area: Rect, app: &App, p: &Palette, symbols: &Symbols) {
    let theme = p.theme;
    let bar = p.bar();
    frame.buffer_mut().set_style(area, bar);

    let mut right = Vec::new();
    if !app.pending.is_empty() {
        right.push(Span::styled(
            format!("{} …  ", format_sequence(&app.pending)),
            p.style(theme.accent, theme.surface)
                .add_modifier(Modifier::BOLD),
        ));
    }
    if let Some(view) = app.view() {
        let total = view.rows.total().max(1);
        let (summary, status) = hunk_summary(view);
        let color = match status {
            HunkStatus::Unresolved | HunkStatus::Partial => theme.unresolved,
            HunkStatus::Resolved => theme.accepted,
            HunkStatus::Modified => theme.modified,
            HunkStatus::Auto | HunkStatus::Unchanged => theme.muted,
        };
        right.push(Span::styled(
            format!("{summary}  "),
            p.style(color, theme.surface),
        ));
        right.extend(pill(
            format!(" {}:{} ", view.cursor + 1, total),
            theme.accent,
            theme.surface,
            p,
            symbols,
        ));
    }
    let right = Line::from(right);
    let right_width = (right.width() as u16).min(area.width);
    let [left_area, right_area] =
        Layout::horizontal([Constraint::Min(0), Constraint::Length(right_width)]).areas(area);
    frame.render_widget(Paragraph::new(right).style(bar), right_area);

    let id = pane_identity(app, app.focus, theme);
    let mut left = pill(
        format!(" {} ", id.name),
        id.color,
        theme.surface,
        p,
        symbols,
    );
    left.push(Span::styled(" ", bar));
    let used: usize = left.iter().map(Span::width).sum();
    let room = (left_area.width as usize).saturating_sub(used);
    match &app.message {
        Some(message) => {
            let (glyph, color) = match message.level {
                Level::Info => (symbols.info, theme.fg),
                Level::Success => (symbols.success, theme.accepted),
                Level::Warn => (symbols.warn, theme.unresolved),
                Level::Error => (symbols.error, theme.rejected),
            };
            let mut style = p.style(color, theme.surface);
            if message.level != Level::Info {
                style = style.add_modifier(Modifier::BOLD);
            }
            left.push(Span::styled(
                format!("{}{}", icon(glyph), message.text),
                style,
            ));
        }
        None => left.extend(hints(app, p, room)),
    }
    frame.render_widget(Paragraph::new(Line::from(left)).style(bar), left_area);
}

/// A tooltip under (or above) the cursor row: for the source and the
/// target line of that row, the commit that last changed it.
fn draw_blame(frame: &mut Frame, body: Rect, app: &App, p: &Palette, symbols: &Symbols) {
    let Some(commits) = app.cursor_blame() else {
        return;
    };
    let Some(view) = app.view() else { return };
    let theme = p.theme;
    let now = chrono::Utc::now().timestamp();
    let muted = p.style(theme.muted, theme.surface);
    let mut lines = Vec::new();
    for (pane, commit) in [Pane::Source, Pane::Target].into_iter().zip(commits) {
        let id = pane_identity(app, pane, theme);
        let label = Span::styled(
            format!("{:<8}", id.name),
            p.style(id.color, theme.surface)
                .add_modifier(Modifier::BOLD),
        );
        let Some(commit) = commit else {
            lines.push(Line::from(vec![
                label,
                Span::styled("no line on this row", muted),
            ]));
            continue;
        };
        lines.push(Line::from(vec![
            label,
            Span::styled(
                commit.short_sha().to_owned(),
                p.style(theme.accent, theme.surface)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::styled(format!("  {}", commit.author), p.bar()),
            Span::styled(
                format!(
                    "  {} ({})",
                    commit.author_date(),
                    relative_time(commit.author_time, now)
                ),
                muted,
            ),
        ]));
        lines.push(Line::from(vec![
            Span::raw(" ".repeat(8)),
            Span::styled(commit.summary.clone(), p.bar()),
        ]));
    }

    // Border and padding take two columns on each side, one row above and below.
    let content = lines.iter().map(Line::width).max().unwrap_or(0) as u16;
    let width = (content + 4).min(body.width);
    let height = (lines.len() as u16 + 2).min(body.height);
    let pane = app.geometry.panes[app.focus.index()];
    let row = pane.y + view.cursor.saturating_sub(view.scroll) as u16;
    let y = if row + 1 + height <= body.bottom() {
        row + 1
    } else {
        row.saturating_sub(height).max(body.y)
    };
    let x = pane.x.min(body.right().saturating_sub(width));
    let rect = Rect {
        x,
        y,
        width,
        height,
    };
    let title = format!("{}Blame", icon(symbols.info));
    let inner = framed(frame, rect, title, app, p);
    frame.render_widget(Paragraph::new(lines).style(p.bar()), inner);
}

/// Key hints, as many whole ones as fit into `room` columns.
fn hints<'a>(app: &App, p: &Palette, room: usize) -> Vec<Span<'a>> {
    let theme = p.theme;
    const HINTS: &[(Action, &str)] = &[
        (Action::ToggleAcceptLine, "accept"),
        (Action::ToggleRejectLine, "reject"),
        (Action::TakeHunk, "take hunk"),
        (Action::TakeBoth, "both"),
        (Action::NextConflict, "next"),
        (Action::Undo, "undo"),
        (Action::Save, "save"),
        (Action::Help, "help"),
        (Action::Quit, "quit"),
    ];
    let mut spans = Vec::new();
    let mut used = 0;
    for (action, label) in HINTS {
        let Some(key) = app.config.keymap.hint(*action) else {
            continue;
        };
        let width = key.chars().count() + label.len() + 4;
        if used + width > room {
            break;
        }
        used += width;
        spans.push(Span::styled(
            key,
            p.style(theme.accent, theme.surface)
                .add_modifier(Modifier::BOLD),
        ));
        spans.push(Span::styled(
            format!(" {label}   "),
            p.style(theme.muted, theme.surface),
        ));
    }
    spans
}

/// A centered popup of at most `width` × `height` cells.
fn popup(
    frame: &mut Frame,
    area: Rect,
    width: u16,
    height: u16,
    title: String,
    app: &App,
    p: &Palette,
) -> Rect {
    let width = width.min(area.width.saturating_sub(2)).max(1);
    let height = height.min(area.height.saturating_sub(2)).max(1);
    let rect = Rect {
        x: area.x + (area.width.saturating_sub(width)) / 2,
        y: area.y + (area.height.saturating_sub(height)) / 2,
        width,
        height,
    };
    framed(frame, rect, title, app, p)
}

/// Clear `rect` and draw a titled box in it; returns the area inside.
fn framed(frame: &mut Frame, rect: Rect, title: String, app: &App, p: &Palette) -> Rect {
    let theme = p.theme;
    let block = Block::bordered()
        .border_type(border_type(app.config.ui.icons))
        .border_style(p.style(theme.accent, theme.surface))
        .style(p.bar())
        .padding(Padding::horizontal(1))
        .title(Span::styled(
            format!(" {title} "),
            p.style(theme.accent, theme.surface)
                .add_modifier(Modifier::BOLD),
        ));
    let inner = block.inner(rect);
    frame.render_widget(Clear, rect);
    frame.render_widget(block, rect);
    inner
}

fn draw_help(
    frame: &mut Frame,
    area: Rect,
    app: &App,
    p: &Palette,
    symbols: &Symbols,
    scroll: usize,
) {
    let theme = p.theme;
    let key_style = p
        .style(theme.accent, theme.surface)
        .add_modifier(Modifier::BOLD);
    let heading = p
        .style(theme.target, theme.surface)
        .add_modifier(Modifier::BOLD);
    let mut lines: Vec<Line> = Vec::new();
    let mut group = "";
    for action in Action::ALL {
        if action.group() != group {
            group = action.group();
            if !lines.is_empty() {
                lines.push(Line::default());
            }
            lines.push(Line::styled(group, heading));
        }
        let keys = app.config.keymap.keys_for(*action);
        let keys = if keys.is_empty() {
            "(unbound)".to_owned()
        } else {
            keys.join(", ")
        };
        lines.push(Line::from(vec![
            Span::styled(format!("  {keys:<18} "), key_style),
            Span::styled(action.description(), p.style(theme.fg, theme.surface)),
        ]));
    }
    lines.push(Line::default());
    lines.push(Line::styled("Markers", heading));
    for (symbol, color, meaning) in [
        (
            symbols.accepted,
            theme.accepted,
            "accepted — the line is part of the result",
        ),
        (
            symbols.rejected,
            theme.rejected,
            "rejected — the line is left out",
        ),
        (
            symbols.unresolved,
            theme.unresolved,
            "unresolved — still needs a decision",
        ),
        (
            symbols.modified,
            theme.modified,
            "modified — edited by hand",
        ),
        (
            symbols.from_source,
            theme.source,
            "result line taken from the source branch",
        ),
        (
            symbols.from_target,
            theme.target,
            "result line taken from the target branch",
        ),
    ] {
        lines.push(Line::from(vec![
            Span::styled(format!("  {symbol:<18} "), p.style(color, theme.surface)),
            Span::styled(meaning, p.style(theme.fg, theme.surface)),
        ]));
    }

    let title = format!("{}Keys", icon(symbols.keys));
    let inner = popup(frame, area, 88, lines.len() as u16 + 2, title, app, p);
    let max_scroll = lines.len().saturating_sub(inner.height as usize);
    let scroll = scroll.min(max_scroll) as u16;
    frame.render_widget(
        Paragraph::new(lines).style(p.bar()).scroll((scroll, 0)),
        inner,
    );
}

/// A file's status glyph, its color and a short note on where it stands.
fn file_state(file: &FileSlot, theme: &Theme, symbols: &Symbols) -> (&'static str, Rgb, String) {
    match (&file.entry.unsupported, &file.view) {
        (Some(reason), _) => (symbols.rejected, theme.muted, reason.clone()),
        (None, None) if file.entry.resolved => (
            symbols.accepted,
            theme.accepted,
            "resolved · saved".to_owned(),
        ),
        (None, None) => (
            symbols.unresolved,
            theme.unresolved,
            "not opened yet".to_owned(),
        ),
        (None, Some(view)) => {
            let open = view.session.stats().open;
            let saved = !view.is_dirty() && view.last_save.is_some();
            match (open, saved) {
                (0, true) => (symbols.accepted, theme.accepted, "resolved · saved".into()),
                (0, false) => (
                    symbols.modified,
                    theme.modified,
                    "resolved · not saved".into(),
                ),
                (n, _) => (
                    symbols.unresolved,
                    theme.unresolved,
                    format!("{n} unresolved"),
                ),
            }
        }
    }
}

/// Screens narrower than this hide the file tree.
const TREE_MIN_SCREEN: u16 = 80;

/// Sidebar width: enough for the longest row, within sane bounds.
fn tree_width(rows: &[TreeRow], screen: u16) -> u16 {
    let widest = rows
        .iter()
        .map(|row| match row {
            TreeRow::Dir { depth, name } => depth * 2 + name.width() + 1,
            TreeRow::File { depth, name, .. } => depth * 2 + name.width() + 5,
        })
        .max()
        .unwrap_or(0);
    // Marker and glyph columns, padding and the divider.
    let wanted = (widest + 6) as u16;
    wanted.clamp(24, 40).min(screen / 4)
}

/// The sidebar: a header like a pane's, then one row per directory and
/// file. Returns the list area and its first row, for the mouse.
fn draw_file_tree(
    frame: &mut Frame,
    area: Rect,
    app: &App,
    rows: &[TreeRow],
    p: &Palette,
    symbols: &Symbols,
) -> (Rect, usize) {
    let theme = p.theme;
    let selected = match app.mode {
        Mode::Files { selected } => Some(selected),
        _ => None,
    };
    // Text left of the divider column.
    let area = Rect {
        width: area.width.saturating_sub(1),
        ..area
    };
    let list = Rect {
        y: area.y + PANE_HEADER.min(area.height),
        height: area.height.saturating_sub(PANE_HEADER),
        ..area
    };
    // The same quiet divider the panes have between them.
    for y in list.y..list.bottom() {
        frame.buffer_mut().set_string(
            area.right(),
            y,
            symbols.separator,
            p.style(theme.surface, theme.bg),
        );
    }

    // Files with no open hunk left, saved or not.
    let resolved = app
        .files
        .iter()
        .filter(|f| match &f.view {
            Some(view) => view.session.stats().open == 0,
            None => f.entry.resolved,
        })
        .count();
    let header = Line::from(vec![
        Span::styled(
            format!(" {}FILES ", icon(symbols.folder)),
            p.style(theme.fg, theme.bg).add_modifier(Modifier::BOLD),
        ),
        Span::styled(
            format!(" {resolved}/{} resolved", app.files.len()),
            p.style(theme.muted, theme.bg),
        ),
    ]);
    if area.height >= 1 {
        frame.render_widget(Paragraph::new(header), Rect { height: 1, ..area });
    }
    if area.height >= 2 {
        let color = if selected.is_some() {
            theme.accent
        } else {
            theme.border
        };
        frame.buffer_mut().set_string(
            area.x,
            area.y + 1,
            symbols.rule.repeat(area.width as usize),
            p.style(color, theme.bg),
        );
    }

    // Keep the selected (or else the open) file in view.
    let focus = selected.unwrap_or(app.current);
    let focus_row = rows
        .iter()
        .position(|row| matches!(row, TreeRow::File { index, .. } if *index == focus))
        .unwrap_or(0);
    let height = list.height as usize;
    let scroll = (focus_row + 1).saturating_sub(height);
    let width = list.width as usize;

    let lines: Vec<Line> = rows
        .iter()
        .skip(scroll)
        .take(height)
        .map(|row| match row {
            TreeRow::Dir { depth, name } => {
                let indent = format!("  {}", "  ".repeat(*depth));
                let room = width.saturating_sub(indent.width() + symbols.folder.width() + 2);
                Line::from(vec![
                    Span::raw(indent),
                    Span::styled(icon(symbols.folder), p.style(theme.accent, theme.bg)),
                    Span::styled(
                        ellipsize(&format!("{name}/"), room),
                        p.style(theme.muted, theme.bg),
                    ),
                ])
            }
            TreeRow::File { depth, index, name } => {
                let file = &app.files[*index];
                let current = *index == app.current;
                let bg = if selected == Some(*index) {
                    theme.cursor
                } else {
                    theme.bg
                };
                let (glyph, color, _) = file_state(file, theme, symbols);
                let count = match file.view.as_ref().map(|v| v.session.stats().open) {
                    Some(n) if n > 0 && file.entry.unsupported.is_none() => format!(" {n} "),
                    _ => String::new(),
                };
                let marker = if current { symbols.bar } else { " " };
                let indent = format!("{marker} {}", "  ".repeat(*depth));
                let room = width.saturating_sub(indent.width() + glyph.width() + 1 + count.width());
                let mut name_style = p.style(
                    if file.entry.unsupported.is_some() {
                        theme.muted
                    } else {
                        theme.fg
                    },
                    bg,
                );
                if current {
                    name_style = name_style.add_modifier(Modifier::BOLD);
                }
                let name = ellipsize(name, room);
                let gap = room.saturating_sub(name.width());
                Line::from(vec![
                    Span::styled(indent, p.style(theme.accent, bg)),
                    Span::styled(format!("{glyph} "), p.style(color, bg)),
                    Span::styled(name, name_style),
                    Span::styled(" ".repeat(gap), p.style(theme.fg, bg)),
                    Span::styled(
                        count,
                        p.style(theme.conflict, bg).add_modifier(Modifier::BOLD),
                    ),
                ])
                .style(Style::new().bg(p.color(bg)))
            }
        })
        .collect();
    frame.render_widget(Paragraph::new(lines).style(p.base()), list);
    (list, scroll)
}

/// `text` cut to `width` columns, with an ellipsis when it does not fit.
fn ellipsize(text: &str, width: usize) -> String {
    if text.width() <= width {
        return text.to_owned();
    }
    let mut out = String::new();
    for c in text.chars() {
        if out.width() + c.width().unwrap_or(0) + 1 > width {
            break;
        }
        out.push(c);
    }
    if width > 0 {
        out.push('…');
    }
    out
}

fn draw_files(
    frame: &mut Frame,
    area: Rect,
    app: &App,
    p: &Palette,
    symbols: &Symbols,
    selected: usize,
) {
    let theme = p.theme;
    let lines: Vec<Line> = app
        .files
        .iter()
        .enumerate()
        .map(|(index, file)| {
            let (glyph, color, note) = file_state(file, theme, symbols);
            let bg = if index == selected {
                theme.cursor
            } else {
                theme.surface
            };
            let marker = if index == app.current {
                symbols.bar
            } else {
                " "
            };
            Line::from(vec![
                Span::styled(format!("{marker} "), p.style(theme.accent, bg)),
                Span::styled(format!("{glyph} "), p.style(color, bg)),
                Span::styled(
                    format!("{}{}", icon(symbols.file), file.entry.path),
                    p.style(theme.fg, bg),
                ),
                Span::styled(format!("   {note} "), p.style(theme.muted, bg)),
            ])
            .style(Style::new().bg(p.color(bg)))
        })
        .collect();
    let title = format!("{}Conflicted files", icon(symbols.file));
    let inner = popup(frame, area, 84, lines.len() as u16 + 2, title, app, p);
    let scroll = (selected + 1).saturating_sub(inner.height as usize) as u16;
    frame.render_widget(
        Paragraph::new(lines).style(p.bar()).scroll((scroll, 0)),
        inner,
    );
}

fn draw_confirm(frame: &mut Frame, area: Rect, app: &App, p: &Palette, symbols: &Symbols) {
    let theme = p.theme;
    let dirty = app
        .files
        .iter()
        .filter(|f| f.view.as_ref().is_some_and(FileView::is_dirty))
        .count();
    let key = |k: &'static str| {
        Span::styled(
            k,
            p.style(theme.accent, theme.surface)
                .add_modifier(Modifier::BOLD),
        )
    };
    let text = |t: &'static str| Span::styled(t, p.style(theme.fg, theme.surface));
    let lines = vec![
        Line::styled(
            format!(
                "{dirty} file{} with unsaved changes.",
                if dirty == 1 { "" } else { "s" }
            ),
            p.style(theme.unresolved, theme.surface)
                .add_modifier(Modifier::BOLD),
        ),
        Line::default(),
        Line::from(vec![key("w"), text("  save all and quit")]),
        Line::from(vec![key("y"), text("  quit without saving")]),
        Line::from(vec![key("n"), text("  keep working")]),
    ];
    let title = format!("{}Quit?", icon(symbols.warn));
    let inner = popup(frame, area, 46, 7, title, app, p);
    frame.render_widget(Paragraph::new(lines).style(p.bar()), inner);
}
