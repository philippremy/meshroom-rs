//! Upstream's home page (`Homepage.qml`, `PipelineList.qml`, `ProjectCard.qml`):
//! what Meshroom shows when it starts without a project. A sidebar with links,
//! the pipeline templates by category to start a project from, and the recent
//! projects as cards with their thumbnail and how far they are computed.

use std::{path::PathBuf, sync::Arc};

use eframe::egui::{
    self, Align2, Color32, CornerRadius, CursorIcon, FontId, Galley, Id, Margin, Pos2, Rect,
    RichText, Sense, Stroke, StrokeKind, TextWrapMode, Ui, UiBuilder, pos2, vec2,
};

use crate::{
    dialogs::{self, Dialog},
    icons,
    images::{Entry as Image, Images},
    recent::{self, Recent},
    templates::{self, Templates},
    theme::{self, Tip, darker, lighter},
    titlebar::{self, Titlebar},
};

/// The background of upstream's animated logo.
const MESHROOM_BLUE: Color32 = Color32::from_rgb(0x00, 0x71, 0xbc);
const SIDEBAR: f32 = 220.0;
/// Between what is on the page or in the sidebar and their edges.
const MARGIN: i8 = 12;
/// The height of the toolbar where the title bar gives it none: in full screen.
const TOOLBAR: f32 = 52.0;
/// Pipeline columns and project cards are at least this wide.
const PIPELINE_COLUMN: f32 = 210.0;
const PIPELINE_SPACING: f32 = 20.0;
const CARD: f32 = 214.0;
const CARD_GAP: f32 = 14.0;
/// Under a card's thumbnail: the project's name, its pipeline and date.
const CARD_TEXT: f32 = 57.0;

const LINKS: [(&str, &str); 3] = [
    ("Manual", "https://meshroom-manual.readthedocs.io"),
    (
        "Release Notes",
        "https://github.com/alicevision/Meshroom/blob/develop/CHANGES.md",
    ),
    ("Website", "https://meshroom.org"),
];
const DONATE: &str = "https://alicevision.org/association/#donate";

/// What a project's status is shown as, and the files that cannot be.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Shown {
    Status(recent::Status),
    Unknown,
    Missing,
}

/// The status filters of the project list; the first shows all.
const FILTERS: [(&str, &str, &[recent::Status]); 5] = [
    ("All projects", icons::GRID_VIEW, &[]),
    (
        "Running or scheduled",
        icons::REFRESH,
        &[recent::Status::Running, recent::Status::Scheduled],
    ),
    (
        "Computed",
        icons::CHECK_CIRCLE_OUTLINE,
        &[recent::Status::Computed],
    ),
    (
        "Not computed or partial",
        icons::RADIO_BUTTON_UNCHECKED,
        &[recent::Status::NotComputed, recent::Status::Partial],
    ),
    ("Failed", icons::ERROR_OUTLINE, &[recent::Status::Failed]),
];

/// Upstream's colours of a project's status, the same in both palettes.
fn status_color(shown: Shown) -> Color32 {
    use recent::Status::*;
    let hex = |v: u32| Color32::from_rgb((v >> 16) as u8, (v >> 8) as u8, v as u8);
    match shown {
        Shown::Status(NotComputed) | Shown::Unknown => hex(0xb4b6bb),
        Shown::Status(Partial) | Shown::Status(Running) => hex(0xf2c94c),
        Shown::Status(Computed) => hex(0x6cc070),
        Shown::Status(Scheduled) => hex(0x5aa9f0),
        Shown::Status(Failed) => hex(0xff7b72),
        Shown::Missing => hex(0xa3a5aa),
    }
}

fn status_label(shown: Shown) -> &'static str {
    use recent::Status::*;
    match shown {
        Shown::Status(NotComputed) => "Not computed",
        Shown::Status(Partial) => "Partially computed",
        Shown::Status(Computed) => "Computed",
        Shown::Status(Scheduled) => "Scheduled",
        Shown::Status(Running) => "Running",
        Shown::Status(Failed) => "Failed",
        Shown::Unknown => "Unreadable file",
        Shown::Missing => "File missing",
    }
}

/// What the page asks the window to open.
#[derive(Debug, Clone, PartialEq)]
pub enum Request {
    /// A new project from this template, or an empty one.
    New(Option<PathBuf>),
    Open(PathBuf),
}

/// What is being opened: shown for a frame before the window is busy.
#[derive(Debug, Clone, PartialEq)]
enum Loading {
    Pipeline(Option<PathBuf>),
    Project(String),
}

pub struct Home {
    templates: Templates,
    filter: usize,
    pipelines_expanded: bool,
    /// The category shown alone with all its templates, if one is.
    expanded: Vec<String>,
    loading: Option<(Loading, bool)>,
    /// The project to open, being chosen.
    opening: Option<Dialog<PathBuf>>,
    /// Why the last project was not opened.
    pub message: Option<String>,
    /// The Downloads window was asked for.
    pub downloads: bool,
}

impl Home {
    pub fn new() -> Self {
        Self {
            templates: Templates::read(&meshroom_core::templates::registered(
                &meshroom_core::templates::folders(),
            )),
            filter: 0,
            pipelines_expanded: true,
            expanded: Vec::new(),
            loading: None,
            opening: None,
            message: None,
            downloads: false,
        }
    }

    /// The template a project was made from: its label and colour.
    pub fn pipeline(&self, key: &str) -> Option<&templates::Template> {
        self.templates.find(key)
    }

    /// Shown again, nothing loading.
    pub fn reset(&mut self) {
        self.loading = None;
    }

    pub fn ui(
        &mut self,
        ui: &mut Ui,
        titlebar: Titlebar,
        recent: &mut Recent,
        images: &Images,
    ) -> Option<Request> {
        // What was clicked opens once it was shown as loading.
        if let Some((loading, true)) = &self.loading {
            let request = match loading {
                Loading::Pipeline(path) => Request::New(path.clone()),
                Loading::Project(path) => Request::Open(path.into()),
            };
            self.loading = None;
            return Some(request);
        }
        recent.poll();
        egui::Panel::left("home sidebar")
            .exact_size(SIDEBAR)
            .resizable(false)
            .show_separator_line(false)
            .frame(egui::Frame::NONE.fill(theme::bar()))
            .show(ui, |ui| self.sidebar(ui, titlebar));
        if titlebar::UNIFIED {
            egui::Panel::top("home toolbar")
                .exact_size(titlebar.height.max(TOOLBAR))
                .show_separator_line(false)
                .frame(egui::Frame::NONE.fill(theme::window()))
                .show(ui, |ui| {
                    let bar = ui.max_rect();
                    titlebar.handle(ui, bar, "home toolbar handle");
                    let row = egui::UiBuilder::new()
                        .max_rect(bar.shrink2(vec2(MARGIN.into(), 0.0)))
                        .layout(egui::Layout::right_to_left(egui::Align::Center));
                    ui.scope_builder(row, |ui| {
                        ui.spacing_mut().item_spacing.x = 8.0;
                        self.open_button(ui, recent);
                        self.empty_button(ui);
                    });
                });
        }
        egui::CentralPanel::default()
            .frame(egui::Frame::NONE.fill(theme::window()))
            .show(ui, |ui| {
                egui::ScrollArea::vertical()
                    .auto_shrink(false)
                    .show(ui, |ui| {
                        egui::Frame::NONE
                            .inner_margin(Margin {
                                left: MARGIN,
                                right: MARGIN,
                                // The toolbar has space of its own.
                                top: if titlebar::UNIFIED { 6 } else { 22 },
                                bottom: 48,
                            })
                            .show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                self.new_project(ui);
                                ui.add_space(28.0);
                                self.projects(ui, recent, images);
                            });
                    });
            });
        self.open_dialog();
        if let Some((_, drawn)) = &mut self.loading {
            *drawn = true;
            ui.ctx().request_repaint();
        }
        None
    }

    fn sidebar(&mut self, ui: &mut Ui, titlebar: Titlebar) {
        let full = ui.max_rect();
        ui.painter().vline(
            full.right() - 0.5,
            full.y_range(),
            Stroke::new(1.0, darker(theme::window(), 1.6)),
        );
        ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
        // The logo and its name on Meshroom's blue, and the version.
        // Lower where the window's buttons are above them.
        let top = titlebar.height * 0.5;
        let (band, _) = ui.allocate_exact_size(vec2(SIDEBAR - 1.0, 188.0 + top), Sense::hover());
        titlebar.handle(ui, band, "home band handle");
        let painter = ui.painter_at(band);
        painter.rect_filled(band, 0.0, MESHROOM_BLUE);
        logo(
            &painter,
            Rect::from_center_size(
                pos2(band.center().x, band.top() + top + 60.0),
                vec2(84.0, 84.0),
            ),
        );
        painter.text(
            pos2(band.center().x, band.top() + top + 128.0),
            Align2::CENTER_CENTER,
            "Meshroom",
            FontId::proportional(28.0),
            Color32::WHITE,
        );
        painter.text(
            pos2(band.center().x, band.bottom() - 16.0),
            Align2::CENTER_BOTTOM,
            if cfg!(feature = "nightly") {
                concat!("Nightly ", env!("CARGO_PKG_VERSION"))
            } else {
                env!("CARGO_PKG_VERSION")
            },
            FontId::proportional(12.0),
            Color32::WHITE,
        );
        egui::Frame::NONE
            .inner_margin(Margin {
                left: MARGIN,
                // And the line.
                right: MARGIN + 1,
                top: 14,
                bottom: 0,
            })
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                for (label, url) in LINKS {
                    if sidebar_entry(ui, icons::OPEN_IN_NEW, label).clicked() {
                        ui.ctx().open_url(egui::OpenUrl::new_tab(url));
                    }
                }
                ui.add_space(10.0);
                if sidebar_entry(ui, icons::FILE_DOWNLOAD, "Downloads").clicked() {
                    self.downloads = true;
                }
            });
        ui.with_layout(egui::Layout::bottom_up(egui::Align::Center), |ui| {
            ui.add_space(20.0);
            let galley = text(
                ui,
                "Support AliceVision",
                12.0,
                None,
                theme::text(),
                f32::INFINITY,
            );
            let size = vec2(galley.size().x + 14.0 + 6.0 + 16.0, 32.0);
            let (rect, response) = ui.allocate_exact_size(size, Sense::click());
            let alpha = if response.hovered() { 1.0 } else { 0.7 };
            let painter = ui.painter();
            painter.text(
                pos2(rect.left() + 8.0, rect.center().y),
                Align2::LEFT_CENTER,
                icons::FAVORITE,
                FontId::proportional(14.0),
                theme::text().gamma_multiply(alpha),
            );
            painter.galley(
                pos2(rect.left() + 28.0, rect.center().y - galley.size().y / 2.0),
                galley,
                theme::text().gamma_multiply(alpha),
            );
            if response.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                ui.ctx().open_url(egui::OpenUrl::new_tab(DONATE));
            }
        });
    }

    fn empty_button(&mut self, ui: &mut Ui) {
        if home_button(ui, icons::ADD, "Empty project", self.loading.is_none()).clicked() {
            self.loading = Some((Loading::Pipeline(None), false));
        }
        if matches!(self.loading, Some((Loading::Pipeline(None), _))) {
            ui.add(egui::Spinner::new().size(20.0));
        }
    }

    fn open_button(&mut self, ui: &mut Ui, recent: &Recent) {
        let free = self.loading.is_none() && self.opening.is_none();
        let response = home_button(ui, icons::FOLDER_OPEN, "Open…", free).tip("Open a .mg project");
        if response.clicked() {
            self.opening = Some(dialogs::open_project(ui.ctx(), recent.folder()));
        }
    }

    /// The templates to start a project from, and an empty project.
    fn new_project(&mut self, ui: &mut Ui) {
        let loading = self.loading.as_ref().map(|(l, _)| l.clone());
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            let (rect, response) = ui.allocate_exact_size(vec2(26.0, 32.0), Sense::click());
            if response.hovered() {
                ui.painter().rect_filled(rect, 4.0, theme::palette().button);
            }
            let chevron = if self.pipelines_expanded {
                icons::EXPAND_MORE
            } else {
                icons::CHEVRON_RIGHT
            };
            ui.painter().text(
                rect.center(),
                Align2::CENTER_CENTER,
                chevron,
                FontId::proportional(18.0),
                theme::text(),
            );
            let tip = if self.pipelines_expanded {
                "Hide the pipelines"
            } else {
                "Show the pipelines"
            };
            if response.tip(tip).clicked() {
                self.pipelines_expanded = !self.pipelines_expanded;
            }
            let count = self.templates.count();
            let plural = if count == 1 { "pipeline" } else { "pipelines" };
            section_title(ui, "New Project", &format!("{count} {plural}"));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if !titlebar::UNIFIED {
                    self.empty_button(ui);
                }
            });
        });
        if !self.pipelines_expanded {
            return;
        }
        ui.add_space(14.0);
        egui::Frame::NONE
            .fill(darker(theme::window(), 1.1))
            .stroke(Stroke::new(1.0, theme::border()))
            .corner_radius(6.0)
            .inner_margin(Margin::symmetric(12, 10))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                if self.templates.count() == 0 {
                    ui.label(
                        RichText::new(
                            "No pipeline available: \
                             MESHROOM_PIPELINE_TEMPLATES_PATH names no templates.",
                        )
                        .size(13.0)
                        .color(theme::text().gamma_multiply(0.6)),
                    );
                    return;
                }
                if let Some(path) = self.pipeline_list(ui, loading.as_ref()) {
                    self.loading = Some((Loading::Pipeline(Some(path)), false));
                }
            });
    }

    /// The categories in rows of columns, as upstream's `PipelineList`.
    fn pipeline_list(&mut self, ui: &mut Ui, loading: Option<&Loading>) -> Option<PathBuf> {
        let width = ui.available_width();
        let columns = (((width + PIPELINE_SPACING) / (PIPELINE_COLUMN + PIPELINE_SPACING)).floor()
            as usize)
            .max(1);
        let column = (width - (columns - 1) as f32 * PIPELINE_SPACING) / columns as f32;
        let rows = templates::layout(&self.templates.groups, columns, &self.expanded);
        let mut chosen = None;
        let mut toggle = None;
        ui.spacing_mut().item_spacing.y = 8.0;
        for row in rows {
            let height = row
                .iter()
                .map(|b| 26.0 + 1.0 + b.rows as f32 * 31.0 - 1.0)
                .fold(0.0, f32::max);
            let (area, _) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
            let mut x = area.left();
            for block in row {
                let block_width =
                    block.span as f32 * column + (block.span - 1) as f32 * PIPELINE_SPACING;
                let top = area.top();
                // The category's coloured bar, its name and number of templates.
                let painter = ui.painter();
                let bar = Rect::from_min_size(pos2(x + 8.0, top + 13.0 - 5.5), vec2(3.0, 11.0));
                painter.rect_filled(bar, 1.0, block.color);
                let name = text(
                    ui,
                    &block.name.to_uppercase(),
                    11.0,
                    Some(600.0),
                    theme::text().gamma_multiply(0.6),
                    block_width,
                );
                let name_width = name.size().x;
                painter.galley(
                    pos2(x + 18.0, top + 13.0 - name.size().y / 2.0),
                    name,
                    Color32::WHITE,
                );
                painter.text(
                    pos2(x + 18.0 + name_width + 7.0, top + 13.0),
                    Align2::LEFT_CENTER,
                    block.count.to_string(),
                    FontId::proportional(11.0),
                    theme::text().gamma_multiply(0.6),
                );
                let key = block.name.to_lowercase();
                if block.expanded {
                    let link = Rect::from_min_max(
                        pos2(x + block_width - 90.0, top),
                        pos2(x + block_width, top + 26.0),
                    );
                    if link_button(
                        ui,
                        link,
                        "Show less",
                        icons::EXPAND_LESS,
                        Id::unique(("less", &key)),
                    ) {
                        toggle = Some(key.clone());
                    }
                }
                // Top to bottom, then left to right.
                for (i, template) in block.templates.iter().enumerate() {
                    let cell = cell(x, top + 27.0, column, i, block.rows);
                    let busy = loading == Some(&Loading::Pipeline(Some(template.path.clone())));
                    let enabled = loading.is_none() || busy;
                    if pipeline_button(ui, cell, template, block.color, enabled, busy) {
                        chosen = Some(template.path.clone());
                    }
                }
                if block.truncated {
                    let at = cell(x, top + 27.0, column, block.templates.len(), block.rows);
                    let text = format!("Show remaining {}", block.remaining);
                    let link = Rect::from_min_size(at.min, vec2(column.min(150.0), 30.0));
                    if link_button(
                        ui,
                        link,
                        &text,
                        icons::EXPAND_MORE,
                        Id::unique(("more", &key)),
                    ) {
                        toggle = Some(key.clone());
                    }
                }
                x += block_width + PIPELINE_SPACING;
            }
        }
        if let Some(key) = toggle {
            self.expanded = if self.expanded.contains(&key) {
                Vec::new()
            } else {
                vec![key]
            };
        }
        chosen
    }

    /// The recent projects, filtered by status.
    fn projects(&mut self, ui: &mut Ui, recent: &mut Recent, images: &Images) {
        let loading = self.loading.as_ref().map(|(l, _)| l.clone());
        let matches = |entry: &recent::Entry, filter: usize| {
            let statuses = FILTERS[filter].2;
            statuses.is_empty() || entry.info().is_some_and(|i| statuses.contains(&i.status))
        };
        // As high as the filters from the start: a row centres what comes
        // before its highest item in the height it has until then.
        let row = vec2(ui.available_width(), 34.0);
        let centered = egui::Layout::left_to_right(egui::Align::Center);
        ui.allocate_ui_with_layout(row, centered, |ui| {
            ui.spacing_mut().item_spacing.x = 12.0;
            section_title(ui, "Projects", &format!("{} total", recent.entries.len()));
            // A segmented control, with the number of projects of each filter.
            egui::Frame::NONE
                .fill(theme::bar())
                .stroke(Stroke::new(1.0, theme::border()))
                .corner_radius(6.0)
                .inner_margin(Margin::same(2))
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing.x = 2.0;
                    for (i, (label, icon, statuses)) in FILTERS.iter().enumerate() {
                        let count = recent.entries.iter().filter(|e| matches(e, i)).count();
                        let selected = self.filter == i;
                        let count_text = count.to_string();
                        let galley =
                            text(ui, &count_text, 12.0, None, theme::text(), f32::INFINITY);
                        let size = vec2(15.0 + 5.0 + galley.size().x + 18.0, 28.0);
                        let (rect, response) = ui.allocate_exact_size(size, Sense::click());
                        let painter = ui.painter();
                        if selected {
                            painter.rect_filled(rect, 4.0, theme::highlight());
                        } else if response.hovered() {
                            painter.rect_filled(rect, 4.0, theme::palette().button);
                        }
                        let icon_color = match (selected, statuses.first()) {
                            (true, _) => theme::highlighted_text(),
                            (false, Some(status)) => status_color(Shown::Status(*status)),
                            (false, None) => theme::text(),
                        };
                        let left = rect.left() + 9.0;
                        painter.text(
                            pos2(left, rect.center().y),
                            Align2::LEFT_CENTER,
                            *icon,
                            FontId::proportional(15.0),
                            icon_color,
                        );
                        let color = if selected {
                            theme::highlighted_text()
                        } else {
                            theme::text()
                        };
                        painter.galley(
                            pos2(left + 20.0, rect.center().y - galley.size().y / 2.0),
                            galley,
                            color,
                        );
                        if response.tip(format!("{label} ({count})")).clicked() {
                            self.filter = i;
                        }
                    }
                });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if !titlebar::UNIFIED {
                    self.open_button(ui, recent);
                }
            });
        });
        ui.add_space(16.0);
        if let Some(message) = &self.message {
            ui.colored_label(theme::ERROR, message);
            ui.add_space(8.0);
        }
        let shown: Vec<usize> = (0..recent.entries.len())
            .filter(|&i| matches(&recent.entries[i], self.filter))
            .collect();
        if shown.is_empty() {
            let (rect, _) =
                ui.allocate_exact_size(vec2(ui.available_width(), 96.0), Sense::hover());
            ui.painter().rect_stroke(
                rect,
                6.0,
                Stroke::new(1.0, theme::border()),
                StrokeKind::Inside,
            );
            let empty = if recent.entries.is_empty() {
                "No recent project."
            } else {
                "No project matches."
            };
            ui.painter().text(
                rect.center(),
                Align2::CENTER_CENTER,
                empty,
                FontId::proportional(13.0),
                theme::text().gamma_multiply(0.6),
            );
            return;
        }
        // Cards of at least `CARD` sharing the width; the last column ends on
        // the right edge.
        let width = ui.available_width() + CARD_GAP;
        let columns = ((width / (CARD + CARD_GAP)).floor() as usize).max(1);
        let cell_width = width / columns as f32;
        let card_width = cell_width - CARD_GAP;
        let card_height = ((card_width - 2.0) * 3.0 / 4.0).round() + 2.0 + CARD_TEXT;
        let rows = shown.len().div_ceil(columns);
        let (area, _) = ui.allocate_exact_size(
            vec2(width - CARD_GAP, rows as f32 * (card_height + CARD_GAP)),
            Sense::hover(),
        );
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_millis() as i64);
        let mut remove = None;
        for (n, &i) in shown.iter().enumerate() {
            let min = area.min
                + vec2(
                    (n % columns) as f32 * cell_width,
                    (n / columns) as f32 * (card_height + CARD_GAP),
                );
            let rect = Rect::from_min_size(min, vec2(card_width, card_height));
            if !ui.is_rect_visible(rect) {
                continue;
            }
            let entry = &recent.entries[i];
            let busy = loading == Some(Loading::Project(entry.path.clone()));
            let faded = loading.is_some() && !busy;
            let pipeline = entry
                .info()
                .and_then(|info| info.source_template.as_deref())
                .and_then(|key| self.pipeline(key))
                .map(|t| (t.label.clone(), t.color));
            let card = Card {
                entry,
                pipeline,
                busy,
                faded,
                now,
            };
            match card.ui(ui, rect, images) {
                Some(CardAction::Open) if loading.is_none() => {
                    self.loading = Some((Loading::Project(entry.path.clone()), false));
                }
                Some(CardAction::Remove) => remove = Some(entry.path.clone()),
                _ => {}
            }
        }
        if let Some(path) = remove {
            recent.remove(&path);
        }
    }

    /// The project chosen in the Open dialog, once it is closed.
    fn open_dialog(&mut self) {
        if let Some(chosen) = self.opening.as_ref().and_then(Dialog::poll) {
            self.opening = None;
            if let Some(path) = chosen {
                let path = path.display().to_string();
                self.loading = Some((Loading::Project(path), false));
            }
        }
    }
}

/// The cell of the `i`th template of a category, top to bottom first.
fn cell(left: f32, top: f32, column: f32, i: usize, rows: usize) -> Rect {
    let (x, y) = ((i / rows.max(1)) as f32, (i % rows.max(1)) as f32);
    Rect::from_min_size(
        pos2(left + x * (column + PIPELINE_SPACING), top + y * 31.0),
        vec2(column, 30.0),
    )
}

/// Text that fits `width`, with an ellipsis if it does not.
fn text(
    ui: &Ui,
    text: &str,
    size: f32,
    weight: Option<f32>,
    color: Color32,
    width: f32,
) -> Arc<Galley> {
    let mut rich = RichText::new(text).size(size).color(color);
    if let Some(weight) = weight {
        rich = rich.variation(*b"wght", weight);
    }
    egui::WidgetText::from(rich).into_galley(
        ui,
        Some(TextWrapMode::Truncate),
        width,
        egui::FontSelection::Default,
    )
}

/// A section's title, with what follows it, such as a number of items.
fn section_title(ui: &mut Ui, title: &str, details: &str) {
    ui.spacing_mut().item_spacing.x = 8.0;
    ui.label(RichText::new(title).size(16.0).variation(*b"wght", 600.0));
    ui.label(
        RichText::new(details)
            .size(12.0)
            .color(theme::text().gamma_multiply(0.6)),
    );
}

/// Upstream's bordered button with an icon and a word.
fn home_button(ui: &mut Ui, icon: &str, label: &str, enabled: bool) -> egui::Response {
    let galley = text(ui, label, 13.0, None, theme::text(), f32::INFINITY);
    let size = vec2(12.0 + 15.0 + 6.0 + galley.size().x + 12.0, 32.0);
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, response) = ui.allocate_exact_size(size, sense);
    let button = theme::palette().button;
    let fill = if response.hovered() && enabled {
        lighter(button, 1.08)
    } else {
        button
    };
    let alpha = if enabled { 1.0 } else { 0.4 };
    let painter = ui.painter();
    painter.rect(
        rect,
        5.0,
        fill,
        Stroke::new(1.0, theme::border()),
        StrokeKind::Inside,
    );
    painter.text(
        pos2(rect.left() + 12.0, rect.center().y),
        Align2::LEFT_CENTER,
        icon,
        FontId::proportional(15.0),
        theme::text().gamma_multiply(alpha),
    );
    painter.galley(
        pos2(rect.left() + 33.0, rect.center().y - galley.size().y / 2.0),
        galley,
        theme::text().gamma_multiply(alpha),
    );
    response
}

/// A link of the sidebar: an icon and a word, highlighted under the pointer.
fn sidebar_entry(ui: &mut Ui, icon: &str, label: &str) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), 36.0), Sense::click());
    let painter = ui.painter();
    if response.hovered() {
        painter.rect_filled(rect, 5.0, theme::window());
    }
    painter.text(
        pos2(rect.left() + 10.0, rect.center().y),
        Align2::LEFT_CENTER,
        icon,
        FontId::proportional(15.0),
        theme::text(),
    );
    painter.text(
        pos2(rect.left() + 35.0, rect.center().y),
        Align2::LEFT_CENTER,
        label,
        FontId::proportional(15.0),
        theme::text(),
    );
    response.on_hover_cursor(CursorIcon::PointingHand)
}

/// "Show remaining" and "Show less": small, faint until hovered.
fn link_button(ui: &mut Ui, rect: Rect, label: &str, icon: &str, id: Id) -> bool {
    let response = ui.interact(rect, id, Sense::click());
    let alpha = if response.hovered() { 1.0 } else { 0.7 };
    let galley = text(
        ui,
        label,
        12.0,
        None,
        theme::text().gamma_multiply(alpha),
        rect.width(),
    );
    let used = Rect::from_min_size(
        rect.min,
        vec2(8.0 + galley.size().x + 2.0 + 16.0 + 6.0, rect.height()),
    );
    let painter = ui.painter();
    if response.hovered() {
        painter.rect_filled(used, 4.0, theme::palette().button);
    }
    let y = rect.center().y;
    let galley_width = galley.size().x;
    painter.galley(
        pos2(rect.left() + 8.0, y - galley.size().y / 2.0),
        galley,
        theme::text(),
    );
    painter.text(
        pos2(rect.left() + 10.0 + galley_width, y),
        Align2::LEFT_CENTER,
        icon,
        FontId::proportional(16.0),
        theme::text().gamma_multiply(alpha),
    );
    response.clicked()
}

/// A template: its icon in its category's colour and its label, the
/// description as its tooltip.
fn pipeline_button(
    ui: &mut Ui,
    rect: Rect,
    template: &templates::Template,
    color: Color32,
    enabled: bool,
    busy: bool,
) -> bool {
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let response = ui.interact(rect, Id::unique(("pipeline", &template.path)), sense);
    let alpha = if enabled { 1.0 } else { 0.4 };
    let painter = ui.painter();
    if response.hovered() && enabled {
        painter.rect(
            rect,
            4.0,
            theme::palette().button,
            Stroke::new(1.0, theme::border()),
            StrokeKind::Inside,
        );
    }
    let icon = icons::named(&template.icon).unwrap_or(icons::ACCOUNT_TREE);
    painter.text(
        pos2(rect.left() + 8.0, rect.center().y),
        Align2::LEFT_CENTER,
        icon,
        FontId::proportional(15.0),
        color.gamma_multiply(alpha),
    );
    let spinner = if busy { 26.0 } else { 0.0 };
    let label = text(
        ui,
        &template.label,
        13.0,
        None,
        theme::text(),
        rect.width() - 31.0 - 8.0 - spinner,
    );
    painter.galley(
        pos2(rect.left() + 31.0, rect.center().y - label.size().y / 2.0),
        label,
        theme::text().gamma_multiply(alpha),
    );
    if busy {
        let at =
            Rect::from_center_size(pos2(rect.right() - 17.0, rect.center().y), vec2(18.0, 18.0));
        egui::Spinner::new().size(18.0).paint_at(ui, at);
    }
    let response = response.tip_ui(|ui| {
        ui.horizontal_wrapped(|ui| {
            ui.set_max_width(320.0);
            ui.spacing_mut().item_spacing.x = 4.0;
            ui.label(theme::bold(&template.label));
            if !template.description.is_empty() {
                ui.label(&template.description);
            }
        });
    });
    enabled && response.clicked()
}

enum CardAction {
    Open,
    Remove,
}

/// A recent project as upstream's `ProjectCard`.
struct Card<'a> {
    entry: &'a recent::Entry,
    /// The label and colour of the template it was made from.
    pipeline: Option<(String, Color32)>,
    busy: bool,
    /// Another project is being opened.
    faded: bool,
    now: i64,
}

impl Card<'_> {
    fn shown(&self) -> Shown {
        match &self.entry.file {
            Some(recent::File::Missing) => Shown::Missing,
            Some(recent::File::Read(info)) => Shown::Status(info.status),
            _ => Shown::Unknown,
        }
    }

    /// Instead of the thumbnail, when there is none.
    fn placeholder(&self) -> String {
        match &self.entry.file {
            Some(recent::File::Missing) => "File not found".into(),
            Some(recent::File::Unreadable) => "Cannot read the file".into(),
            Some(recent::File::Read(info))
                if info.status == recent::Status::Failed && !info.failed_node.is_empty() =>
            {
                format!("Failed at {}", info.failed_node)
            }
            Some(recent::File::Read(info)) if info.total_nodes == 0 => "Empty graph".into(),
            Some(recent::File::Read(info)) if info.image_count > 0 => "No preview".into(),
            _ => "No images yet".into(),
        }
    }

    fn status_text(&self) -> String {
        let shown = self.shown();
        let info = self.entry.info();
        match (shown, info) {
            (Shown::Status(recent::Status::Running), Some(info)) => format!(
                "{} {}%",
                if info.on_farm { "On farm" } else { "Running" },
                (info.progress * 100.0).floor()
            ),
            (Shown::Status(recent::Status::Scheduled), Some(info)) if info.on_farm => {
                "Scheduled on farm".into()
            }
            _ => status_label(shown).into(),
        }
    }

    fn ui(&self, ui: &mut Ui, rect: Rect, images: &Images) -> Option<CardAction> {
        let entry = self.entry;
        let exists = entry.exists();
        let reading = entry.file.is_none();
        let shown = self.shown();
        let response = ui.interact(rect, Id::unique(("project", &entry.path)), Sense::click());
        let hovered = response.hovered();
        let mut card = ui.new_child(UiBuilder::new().max_rect(rect));
        if self.faded {
            card.multiply_opacity(0.4);
        }
        if !exists {
            card.multiply_opacity(0.6);
        }
        let painter = card.painter().clone();
        let button = theme::palette().button;
        let (border, width) = if self.busy {
            (theme::highlight(), 2.0)
        } else if hovered {
            (theme::text().gamma_multiply(0.45), 1.0)
        } else {
            (theme::border(), 1.0)
        };
        let fill = if hovered {
            lighter(button, 1.25)
        } else {
            button
        };
        painter.rect(
            rect,
            6.0,
            fill,
            Stroke::new(width, border),
            StrokeKind::Inside,
        );

        // The thumbnail, grey and darker until the project is computed.
        let preview = Rect::from_min_size(
            rect.min + vec2(1.0, 1.0),
            vec2(
                rect.width() - 2.0,
                ((rect.width() - 2.0) * 3.0 / 4.0).round(),
            ),
        );
        let corners = CornerRadius {
            nw: 5,
            ne: 5,
            sw: 0,
            se: 0,
        };
        painter.rect_filled(preview, corners, theme::base());
        let thumbnail = entry
            .info()
            .map(|i| i.thumbnail.as_str())
            .filter(|t| !t.is_empty() && exists);
        let picture = thumbnail.map(|path| {
            let path = std::path::Path::new(path);
            match shown {
                Shown::Status(recent::Status::Computed) => images.thumbnail(path),
                _ => images.thumbnail_dimmed(path),
            }
        });
        let busy_thumbnail = matches!(picture, Some(Image::Pending));
        match &picture {
            Some(Image::Ready(texture, _)) => {
                // Cropped to fill, as `PreserveAspectCrop`.
                let size = texture.resolution_vec2();
                let (image, area) = (size.x / size.y, preview.width() / preview.height());
                let uv = if image > area {
                    let w = area / image;
                    Rect::from_min_max(pos2((1.0 - w) / 2.0, 0.0), pos2((1.0 + w) / 2.0, 1.0))
                } else {
                    let h = image / area;
                    Rect::from_min_max(pos2(0.0, (1.0 - h) / 2.0), pos2(1.0, (1.0 + h) / 2.0))
                };
                egui::Image::new((texture.id(), size))
                    .uv(uv)
                    .corner_radius(corners)
                    .paint_at(&card, preview);
            }
            _ if !busy_thumbnail && !reading => {
                let icon = if thumbnail.is_some() {
                    icons::IMAGE_NOT_SUPPORTED
                } else {
                    icons::DESCRIPTION
                };
                let faint = theme::text().gamma_multiply(0.6);
                let galley = text(
                    &card,
                    &self.placeholder(),
                    12.0,
                    None,
                    faint,
                    preview.width() - 24.0,
                );
                let top = preview.center().y - (30.0 + 10.0 + galley.size().y) / 2.0;
                painter.text(
                    pos2(preview.center().x, top),
                    Align2::CENTER_TOP,
                    icon,
                    FontId::proportional(30.0),
                    faint,
                );
                painter.galley(
                    pos2(preview.center().x - galley.size().x / 2.0, top + 40.0),
                    galley,
                    faint,
                );
            }
            _ => {}
        }
        if busy_thumbnail || self.busy {
            egui::Spinner::new().size(32.0).paint_at(
                &card,
                Rect::from_center_size(preview.center(), vec2(32.0, 32.0)),
            );
        }
        // On hover only, to keep the cards clear: images and computed nodes.
        if hovered && let Some(info) = entry.info() {
            let mut y = preview.top() + 8.0;
            if info.image_count > 0 {
                let plural = if info.image_count == 1 {
                    "image"
                } else {
                    "images"
                };
                let label = format!("{} {plural}", info.image_count);
                y += badge(
                    &card,
                    pos2(preview.left() + 8.0, y),
                    &label,
                    Some(icons::IMAGE),
                    None,
                    f32::INFINITY,
                )
                .height()
                    + 4.0;
            }
            if info.computed_nodes > 0 {
                let label = format!("{}/{} nodes", info.computed_nodes, info.total_nodes);
                badge(
                    &card,
                    pos2(preview.left() + 8.0, y),
                    &label,
                    Some(icons::ACCOUNT_TREE),
                    None,
                    f32::INFINITY,
                );
            }
        }
        if !reading {
            let dot = Dot {
                color: status_color(shown),
                half: shown == Shown::Status(recent::Status::Partial),
                pulse: shown == Shown::Status(recent::Status::Running),
            };
            let label = self.status_text();
            let size = badge_size(&card, &label, None, true);
            let at = pos2(preview.left() + 8.0, preview.bottom() - 9.0 - size.y);
            badge(&card, at, &label, None, Some(dot), preview.width() - 16.0);
        }
        if shown == Shown::Status(recent::Status::Running) {
            let progress = entry.info().map_or(0.0, |i| i.progress) as f32;
            let bar = Rect::from_min_max(pos2(preview.left(), preview.bottom() - 3.0), preview.max);
            painter.rect_filled(bar, 0.0, Color32::from_black_alpha(140));
            let done = Rect::from_min_size(bar.min, vec2(bar.width() * progress, bar.height()));
            painter.rect_filled(done, 0.0, status_color(shown));
        }

        // The project's name, then its pipeline and when it was changed.
        let left = rect.left() + 12.0;
        let width = rect.width() - 24.0;
        let name = std::path::Path::new(&entry.path)
            .file_name()
            .map_or(entry.path.clone(), |n| n.to_string_lossy().into_owned());
        let name = text(&card, &name, 13.0, Some(600.0), theme::text(), width);
        let mut y = preview.bottom() + 9.0;
        let name_height = name.size().y;
        painter.galley(pos2(left, y), name, theme::text());
        y += name_height + 4.0;
        let line = Rect::from_min_size(pos2(left, y), vec2(width, 16.0));
        let mut x = left;
        if let Some((_, color)) = &self.pipeline {
            let square = Rect::from_center_size(pos2(x + 3.5, line.center().y), vec2(7.0, 7.0));
            painter.rect_filled(square, 2.0, *color);
            x += 13.0;
        }
        let date = entry
            .info()
            .map_or(String::new(), |i| recent::date_text(i.modified, self.now));
        let spinner = if reading { 22.0 } else { 0.0 };
        let faint = theme::text().gamma_multiply(0.6);
        // The pipeline on the left, the date on the right; a date alone on the left.
        let mut right = line.right() - spinner;
        let date = text(&card, &date, 12.0, None, faint, right - x);
        let middle = |galley: &egui::Galley| line.center().y - galley.size().y / 2.0;
        let date_x = match &self.pipeline {
            Some(_) => right - date.size().x,
            None => x,
        };
        painter.galley(pos2(date_x, middle(&date)), date, faint);
        if let Some((pipeline, _)) = &self.pipeline {
            right = date_x - 10.0;
            let pipeline = text(&card, pipeline, 12.0, None, faint, (right - x).max(0.0));
            painter.galley(pos2(x, middle(&pipeline)), pipeline, faint);
        }
        if reading {
            let mut faint = card.new_child(UiBuilder::new().max_rect(line));
            faint.multiply_opacity(0.5);
            egui::Spinner::new().size(14.0).paint_at(
                &faint,
                Rect::from_center_size(pos2(line.right() - 8.0, line.center().y), vec2(14.0, 14.0)),
            );
        }

        let response = match exists {
            true => response.on_hover_cursor(CursorIcon::PointingHand),
            false => response,
        };
        let tip = match exists {
            true => entry.path.clone(),
            false => format!("Not found: {}", entry.path),
        };
        let response = response.tip(tip);
        let mut action = None;
        if response.clicked() && exists {
            action = Some(CardAction::Open);
        }
        response.context_menu(|ui| {
            if ui.add_enabled(exists, egui::Button::new("Open")).clicked() {
                action = Some(CardAction::Open);
                ui.close();
            }
            if ui.button("Copy Path").clicked() {
                ui.ctx().copy_text(entry.path.clone());
                ui.close();
            }
            if ui.button("Remove from List").clicked() {
                action = Some(CardAction::Remove);
                ui.close();
            }
        });
        action
    }
}

/// A status dot: half filled for a partial project, pulsing while running.
struct Dot {
    color: Color32,
    half: bool,
    pulse: bool,
}

fn badge_size(ui: &Ui, label: &str, icon: Option<&str>, dot: bool) -> egui::Vec2 {
    let weight = if dot { Some(600.0) } else { None };
    let galley = text(ui, label, 11.0, weight, theme::text(), f32::INFINITY);
    let lead = if icon.is_some() || dot {
        12.0 + 5.0
    } else {
        0.0
    };
    vec2(7.0 + lead + galley.size().x + 8.0, galley.size().y + 6.0)
}

/// A chip over the thumbnail, with an icon or a status dot.
fn badge(
    ui: &Ui,
    at: Pos2,
    label: &str,
    icon: Option<&str>,
    dot: Option<Dot>,
    max_width: f32,
) -> Rect {
    let bold = dot.is_some();
    let size = badge_size(ui, label, icon, bold);
    let rect = Rect::from_min_size(at, vec2(size.x.min(max_width), size.y));
    let painter = ui.painter();
    painter.rect_filled(rect, 4.0, darker(theme::window(), 1.1));
    let mut x = rect.left() + 7.0;
    let y = rect.center().y;
    if let Some(icon) = icon {
        painter.text(
            pos2(x, y),
            Align2::LEFT_CENTER,
            icon,
            FontId::proportional(12.0),
            theme::text(),
        );
        x += 17.0;
    }
    if let Some(dot) = dot {
        let mut alpha = 1.0;
        if dot.pulse {
            let t = ui.input(|i| i.time) % 1.2;
            alpha = if t < 0.6 {
                1.0 - 0.7 * t / 0.6
            } else {
                0.3 + 0.7 * (t - 0.6) / 0.6
            } as f32;
            ui.ctx().request_repaint();
        }
        let color = dot.color.gamma_multiply(alpha);
        let center = pos2(x + 3.5, y);
        if dot.half {
            painter.circle_stroke(center, 2.75, Stroke::new(1.5, color));
            let left = Rect::from_min_max(
                pos2(center.x - 3.5, center.y - 3.5),
                pos2(center.x, center.y + 3.5),
            );
            ui.painter_at(left).circle_filled(center, 3.5, color);
        } else {
            painter.circle_filled(center, 3.5, color);
        }
        x += 12.0;
    }
    let weight = if bold { Some(600.0) } else { None };
    let galley = text(
        ui,
        label,
        11.0,
        weight,
        theme::text(),
        rect.right() - 8.0 - x,
    );
    painter.galley(pos2(x, y - galley.size().y / 2.0), galley, theme::text());
    rect
}

/// Upstream's logo (`meshroom.svg`, drawn on 16 units) filling `rect`.
fn logo(painter: &egui::Painter, rect: Rect) {
    let at = |x: f32, y: f32| rect.min + vec2(x, y) * (rect.width() / 16.0);
    let unit = rect.width() / 16.0;
    let shape = |points: &[(f32, f32)], color: Color32| {
        let points = points.iter().map(|&(x, y)| at(x, y)).collect();
        painter.add(egui::Shape::convex_polygon(points, color, Stroke::NONE));
    };
    let light = Color32::from_rgb(61, 191, 246);
    shape(&[(11.7, 1.6), (4.3, 1.6), (8.0, 8.0), (15.4, 8.0)], light);
    shape(
        &[(0.6, 8.0), (4.3, 1.6), (8.0, 8.0), (4.3, 14.4)],
        Color32::from_rgb(32, 143, 204),
    );
    shape(&[(0.6, 8.0), (8.0, 8.0), (11.7, 14.4), (4.3, 14.4)], light);
    shape(
        &[(11.7, 1.6), (8.0, 8.0), (11.7, 14.4), (15.4, 8.0)],
        MESHROOM_BLUE,
    );
    shape(
        &[(14.1, 10.2), (12.2, 7.0), (11.1, 9.0), (12.9, 12.2)],
        Color32::WHITE,
    );
    painter.add(egui::Shape::ellipse_filled(
        at(12.5, 9.9),
        vec2(0.2, 0.3) * unit,
        MESHROOM_BLUE,
    ));
    let line = Stroke::new(0.4 * unit, Color32::WHITE);
    let points = |list: &[(f32, f32)]| list.iter().map(|&(x, y)| at(x, y)).collect::<Vec<_>>();
    painter.add(egui::Shape::closed_line(
        points(&[(4.3, 1.6), (11.7, 1.6), (8.0, 8.0), (0.6, 8.0)]),
        line,
    ));
    painter.add(egui::Shape::line(
        points(&[
            (0.6, 8.0),
            (4.3, 14.4),
            (11.7, 14.4),
            (15.4, 8.0),
            (11.7, 1.6),
        ]),
        line,
    ));
    painter.line_segment([at(8.0, 8.0), at(11.7, 14.4)], line);
    for (x, y) in [
        (0.6, 8.0),
        (8.0, 8.0),
        (4.3, 14.4),
        (11.7, 14.4),
        (4.3, 1.6),
        (11.7, 1.6),
        (15.4, 8.0),
    ] {
        painter.circle_filled(at(x, y), 0.6 * unit, Color32::WHITE);
    }
}
