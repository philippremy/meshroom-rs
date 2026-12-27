//! The pipeline templates, with what their header says of them
//! (`templateInfo`): label, category, icon and description. As upstream's
//! `templateInfo.py`, also the colours of the categories and how the home page
//! lays them out.

use std::{
    collections::BTreeMap,
    env,
    path::{Path, PathBuf},
};

use eframe::egui::Color32;
use serde_json::Value;

/// The category of the templates that have none, shown last.
pub const DEFAULT_CATEGORY: &str = "Other";
const UNCATEGORIZED: Color32 = Color32::from_rgb(0x6a, 0x6c, 0x71);
/// Upstream's `templateCategoryColors.json`, in its order.
const CATEGORY_COLORS: [(&str, Color32); 8] = [
    ("3D Reconstruction", Color32::from_rgb(0x3c, 0xc8, 0xdc)),
    ("Gaussian Splattings", Color32::from_rgb(0x3c, 0xd6, 0x9a)),
    ("Camera Tracking", Color32::from_rgb(0x5b, 0x7b, 0xf0)),
    ("HDR & Panorama", Color32::from_rgb(0xf0, 0xa3, 0x3a)),
    ("Photometric Stereo", Color32::from_rgb(0xb5, 0x8c, 0xf0)),
    ("Calibration", Color32::from_rgb(0xe8, 0xd4, 0x4a)),
    ("Image Processing", Color32::from_rgb(0xf0, 0x7a, 0xb4)),
    ("Segmentation", Color32::from_rgb(0xf0, 0x64, 0x5a)),
];
/// Rows a category shows before "Show remaining", and columns it may take.
const MAX_ROWS: usize = 6;
const MAX_SPAN: usize = 2;

/// The templates in the folders `MESHROOM_PIPELINE_TEMPLATES_PATH` names.
pub fn folders() -> Vec<PathBuf> {
    let folders = env::var_os("MESHROOM_PIPELINE_TEMPLATES_PATH").unwrap_or_default();
    env::split_paths(&folders)
        .filter(|f| !f.as_os_str().is_empty())
        .collect()
}

/// The templates in these folders by name, the file name without its
/// extension, as upstream's `loadPipelineTemplates` finds them: an `.mgt`
/// file, or an `.mg` one whose header says it is a template; a later folder's
/// `.mgt` replaces an earlier template of the same name.
pub fn registered(folders: &[PathBuf]) -> BTreeMap<String, PathBuf> {
    let mut templates = BTreeMap::new();
    for folder in folders {
        let Ok(entries) = std::fs::read_dir(folder) else {
            tracing::error!(
                "Pipeline templates folder '{}' does not exist.",
                folder.display()
            );
            continue;
        };
        let mut paths: Vec<PathBuf> = entries.flatten().map(|e| e.path()).collect();
        paths.sort();
        for path in paths {
            let Some(name) = path.file_stem().map(|s| s.to_string_lossy().into_owned()) else {
                continue;
            };
            let extension = path
                .extension()
                .map(|e| e.to_string_lossy().to_lowercase())
                .unwrap_or_default();
            if extension == "mgt" {
                templates.insert(name, path);
            } else if extension == "mg"
                && meshroom_core::Project::load(&path).is_ok_and(|p| p.is_template(&path))
            {
                templates.entry(name).or_insert(path);
            }
        }
    }
    templates
}

#[derive(Debug, Clone, PartialEq)]
pub struct Template {
    /// The name the key gives, such as "Panorama Hdr" for `panoramaHdr`.
    pub name: String,
    pub key: String,
    pub path: PathBuf,
    /// The header's label, else the name.
    pub label: String,
    pub category: String,
    pub color: Color32,
    /// A Material icon's name, as upstream's QML names them; may be empty.
    pub icon: String,
    pub description: String,
}

/// A category and its templates, by label.
#[derive(Debug, Clone, PartialEq)]
pub struct Group {
    pub name: String,
    pub color: Color32,
    pub templates: Vec<Template>,
}

/// The templates, by label, and grouped by category.
#[derive(Debug, Clone, Default)]
pub struct Templates {
    pub templates: Vec<Template>,
    pub groups: Vec<Group>,
}

impl Templates {
    /// Reads the header of each template.
    pub fn read(registered: &BTreeMap<String, PathBuf>) -> Self {
        let mut templates: Vec<Template> = registered
            .iter()
            .map(|(key, path)| {
                let info = template_info(path).unwrap_or_else(|error| {
                    tracing::warn!("Could not read the metadata of the template '{key}': {error}");
                    serde_json::Map::new()
                });
                // Headers are edited by hand: what is not text is left out.
                let text = |field: &str| {
                    info.get(field)
                        .and_then(Value::as_str)
                        .map(|v| v.trim().to_owned())
                        .unwrap_or_default()
                };
                let name = default_label(key);
                let category = Some(text("category"))
                    .filter(|c| !c.is_empty())
                    .unwrap_or_else(|| DEFAULT_CATEGORY.into());
                Template {
                    label: Some(text("label"))
                        .filter(|l| !l.is_empty())
                        .unwrap_or_else(|| name.clone()),
                    name,
                    key: key.clone(),
                    path: path.clone(),
                    color: category_color(&category),
                    category,
                    icon: text("icon"),
                    description: text("description"),
                }
            })
            .collect();
        templates.sort_by_key(|t| t.label.to_lowercase());
        let builtin: Vec<&str> = CATEGORY_COLORS.iter().map(|(name, _)| *name).collect();
        let groups = group_by_category(&templates, &builtin);
        Self { templates, groups }
    }

    pub fn find(&self, key: &str) -> Option<&Template> {
        self.templates.iter().find(|t| t.key == key)
    }

    pub fn count(&self) -> usize {
        self.templates.len()
    }
}

/// The header's `templateInfo`, empty if there is none.
fn template_info(path: &Path) -> Result<serde_json::Map<String, Value>, String> {
    let text = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
    let root = meshroom_core::python::parse_json(&text).map_err(|e| e.to_string())?;
    match root.get("header").and_then(|h| h.get("templateInfo")) {
        None => Ok(serde_json::Map::new()),
        Some(Value::Object(info)) => Ok(info.clone()),
        Some(other) => Err(format!(
            "\"templateInfo\" must be a JSON object, not {other}. Fix it in the file."
        )),
    }
}

/// The key split before its capitals: `panoramaHdr` gives "Panorama Hdr".
pub fn default_label(key: &str) -> String {
    let mut chars = key.chars();
    let Some(first) = chars.next() else {
        return String::new();
    };
    let key: String = first.to_uppercase().chain(chars).collect();
    let mut words: Vec<String> = Vec::new();
    for c in key.chars() {
        if c.is_ascii_uppercase() {
            words.push(String::new());
        }
        if let Some(word) = words.last_mut() {
            word.push(c);
        }
    }
    if words.is_empty() {
        key
    } else {
        words.join(" ")
    }
}

/// The colour of a category: upstream's own if it has one, grey for none,
/// else one made from its name, the same on every machine.
pub fn category_color(name: &str) -> Color32 {
    let lower = name.trim().to_lowercase();
    if let Some((_, color)) = CATEGORY_COLORS
        .iter()
        .find(|(key, _)| key.trim().to_lowercase() == lower)
    {
        return *color;
    }
    if lower.is_empty() || lower == DEFAULT_CATEGORY.to_lowercase() {
        return UNCATEGORIZED;
    }
    hashed_color(&lower)
}

/// The hue is the CRC-32 of the name modulo 360, with upstream's saturation
/// and lightness.
fn hashed_color(name: &str) -> Color32 {
    let hue = crc32(name.trim().to_lowercase().as_bytes()) % 360;
    let [r, g, b] = hls_to_rgb(hue as f64 / 360.0, 0.62, 0.65);
    // Python's `round`, which rounds halves to even.
    let byte = |v: f64| (v * 255.0).round_ties_even() as u8;
    Color32::from_rgb(byte(r), byte(g), byte(b))
}

/// zlib's CRC-32.
fn crc32(data: &[u8]) -> u32 {
    let mut crc = !0u32;
    for &byte in data {
        crc ^= byte as u32;
        for _ in 0..8 {
            crc = if crc & 1 == 1 {
                (crc >> 1) ^ 0xedb8_8320
            } else {
                crc >> 1
            };
        }
    }
    !crc
}

/// Python's `colorsys.hls_to_rgb`.
fn hls_to_rgb(h: f64, l: f64, s: f64) -> [f64; 3] {
    if s == 0.0 {
        return [l, l, l];
    }
    let m2 = if l <= 0.5 {
        l * (1.0 + s)
    } else {
        l + s - l * s
    };
    let m1 = 2.0 * l - m2;
    let v = |hue: f64| {
        let hue = hue.rem_euclid(1.0);
        if hue < 1.0 / 6.0 {
            m1 + (m2 - m1) * hue * 6.0
        } else if hue < 0.5 {
            m2
        } else if hue < 2.0 / 3.0 {
            m1 + (m2 - m1) * (2.0 / 3.0 - hue) * 6.0
        } else {
            m1
        }
    };
    [v(h + 1.0 / 3.0), v(h), v(h - 1.0 / 3.0)]
}

/// The templates by category, whatever its case: upstream's categories first
/// in their order, then the others by name, and the templates without one
/// last. Each category's templates are by label.
fn group_by_category(templates: &[Template], builtin: &[&str]) -> Vec<Group> {
    let builtin: Vec<String> = builtin.iter().map(|c| c.trim().to_owned()).collect();
    let lower: Vec<String> = builtin.iter().map(|c| c.to_lowercase()).collect();
    let default = DEFAULT_CATEGORY.to_lowercase();
    let mut groups: BTreeMap<String, Group> = BTreeMap::new();
    for template in templates {
        let category = Some(template.category.trim())
            .filter(|c| !c.is_empty())
            .unwrap_or(DEFAULT_CATEGORY);
        groups
            .entry(category.to_lowercase())
            .or_insert_with(|| Group {
                name: category.into(),
                color: template.color,
                templates: Vec::new(),
            })
            .templates
            .push(template.clone());
    }
    for (key, group) in &mut groups {
        if let Some(at) = lower.iter().position(|l| l == key) {
            group.name = builtin[at].clone();
        } else if *key == default {
            group.name = DEFAULT_CATEGORY.into();
        }
    }
    let rank = |key: &str| match lower.iter().position(|l| l == key) {
        _ if key == default => (2, 0),
        Some(at) => (0, at),
        None => (1, 0),
    };
    let mut keys: Vec<String> = groups.keys().cloned().collect();
    keys.sort_by(|a, b| (rank(a), a).cmp(&(rank(b), b)));
    keys.into_iter()
        .map(|key| {
            let mut group = groups.remove(&key).expect("a group");
            group.templates.sort_by_key(|t| {
                if t.label.is_empty() {
                    t.name.to_lowercase()
                } else {
                    t.label.to_lowercase()
                }
            });
            group
        })
        .collect()
}

/// A category as the home page shows it.
#[derive(Debug, Clone, PartialEq)]
pub struct Block {
    pub name: String,
    pub color: Color32,
    /// Of all its templates.
    pub count: usize,
    pub templates: Vec<Template>,
    /// Templates not shown.
    pub remaining: usize,
    pub span: usize,
    pub rows: usize,
    pub expanded: bool,
    pub truncated: bool,
}

/// The categories in rows of `columns` columns, as upstream's
/// `layoutCategories`: each takes a column for every `MAX_ROWS` templates, at
/// most `MAX_SPAN`, packed in order; the columns left at the end of a row go
/// to the one hiding the most templates, else to the tallest. A category with
/// more templates than it shows keeps its last cell for "Show remaining".
/// When some are `expanded`, only those are laid out, each on a whole row.
pub fn layout(groups: &[Group], columns: usize, expanded: &[String]) -> Vec<Vec<Block>> {
    layout_with(groups, columns, expanded, MAX_ROWS, MAX_SPAN)
}

fn layout_with(
    groups: &[Group],
    columns: usize,
    expanded: &[String],
    max_rows: usize,
    max_span: usize,
) -> Vec<Vec<Block>> {
    struct Laid<'a> {
        group: &'a Group,
        count: usize,
        span: usize,
        expanded: bool,
    }
    let columns = columns.max(1);
    let max_rows = max_rows.max(2);
    let expanded: Vec<String> = expanded.iter().map(|e| e.to_lowercase()).collect();
    let is_expanded = |g: &Group| expanded.contains(&g.name.to_lowercase());
    let shown: Vec<&Group> = if groups.iter().any(is_expanded) {
        groups.iter().filter(|g| is_expanded(g)).collect()
    } else {
        groups.iter().collect()
    };
    let mut rows: Vec<Vec<Laid>> = Vec::new();
    let mut used = 0;
    for group in shown {
        let count = group.templates.len();
        let expanded = is_expanded(group);
        let span = match expanded {
            true => columns,
            false => count.div_ceil(max_rows).min(max_span).min(columns).max(1),
        };
        match rows.last_mut() {
            Some(row) if used + span <= columns => row.push(Laid {
                group,
                count,
                span,
                expanded,
            }),
            _ => {
                rows.push(vec![Laid {
                    group,
                    count,
                    span,
                    expanded,
                }]);
                used = 0;
            }
        }
        used += span;
    }
    for row in &mut rows {
        let mut free = columns - row.iter().map(|b| b.span).sum::<usize>();
        while free > 0 {
            // Most templates hidden, then the tallest; the first of equals.
            let key = |b: &Laid| {
                (
                    b.count as isize - (b.span * max_rows) as isize,
                    b.count.div_ceil(b.span),
                )
            };
            let mut best: Option<usize> = None;
            for (i, b) in row.iter().enumerate() {
                if b.expanded || b.span >= b.count {
                    continue;
                }
                if best.is_none_or(|at| key(b) > key(&row[at])) {
                    best = Some(i);
                }
            }
            let Some(best) = best else { break };
            row[best].span += 1;
            free -= 1;
        }
    }
    rows.into_iter()
        .map(|row| {
            row.into_iter()
                .map(|b| {
                    let truncated = !b.expanded && b.count > b.span * max_rows;
                    let templates: Vec<Template> = match truncated {
                        true => b.group.templates[..b.span * max_rows - 1].to_vec(),
                        false => b.group.templates.clone(),
                    };
                    Block {
                        name: b.group.name.clone(),
                        color: b.group.color,
                        count: b.count,
                        remaining: b.count - templates.len(),
                        templates,
                        span: b.span,
                        rows: if truncated {
                            max_rows
                        } else {
                            b.count.div_ceil(b.span).max(1)
                        },
                        expanded: b.expanded,
                        truncated,
                    }
                })
                .collect()
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn template(key: &str, category: &str) -> Template {
        Template {
            name: default_label(key),
            key: key.into(),
            path: PathBuf::from(format!("{key}.mgt")),
            label: default_label(key),
            category: category.into(),
            color: category_color(category),
            icon: String::new(),
            description: String::new(),
        }
    }

    #[test]
    fn labels_from_keys() {
        assert_eq!(default_label("panoramaHdr"), "Panorama Hdr");
        assert_eq!(default_label("photogrammetry"), "Photogrammetry");
        assert_eq!(
            default_label("cameraTrackingLidarWithMeshResection"),
            "Camera Tracking Lidar With Mesh Resection"
        );
        assert_eq!(default_label("hdr2Fusion"), "Hdr2 Fusion");
        assert_eq!(default_label(""), "");
    }

    /// Values from upstream's `hashedCategoryColor` and `categoryColor`.
    #[test]
    fn colors_as_upstream() {
        assert_eq!(crc32(b"segmentation"), 0x0bc2_a2f5);
        assert_eq!(
            category_color("camera tracking "),
            Color32::from_rgb(0x5b, 0x7b, 0xf0)
        );
        assert_eq!(category_color(""), UNCATEGORIZED);
        assert_eq!(category_color("other"), UNCATEGORIZED);
        assert_eq!(category_color("Mine"), Color32::from_rgb(0x5f, 0x9c, 0xdd));
        assert_eq!(
            category_color("Robots"),
            Color32::from_rgb(0xdd, 0x5f, 0xab)
        );
    }

    #[test]
    fn grouped_as_upstream() {
        let templates = [
            template("zeta", "Zoo"),
            template("alpha", ""),
            template("panoramaHdr", "hdr & panorama"),
            template("beta", "apes"),
            template("photogrammetry", "3D Reconstruction"),
        ];
        let builtin: Vec<&str> = CATEGORY_COLORS.iter().map(|(n, _)| *n).collect();
        let groups = group_by_category(&templates, &builtin);
        let names: Vec<&str> = groups.iter().map(|g| g.name.as_str()).collect();
        assert_eq!(
            names,
            [
                "3D Reconstruction",
                "HDR & Panorama",
                "apes",
                "Zoo",
                "Other"
            ]
        );
    }

    /// Cases checked against upstream's `layoutCategories`.
    #[test]
    fn laid_out_as_upstream() {
        let group = |name: &str, count: usize| Group {
            name: name.into(),
            color: UNCATEGORIZED,
            templates: (0..count)
                .map(|i| template(&format!("t{i}"), name))
                .collect(),
        };
        let groups = [group("A", 14), group("B", 3), group("C", 7), group("D", 1)];
        type Summary = Vec<Vec<(String, usize, usize, usize, bool)>>;
        let summary = |rows: Vec<Vec<Block>>| -> Summary {
            rows.into_iter()
                .map(|row| {
                    row.into_iter()
                        .map(|b| (b.name, b.span, b.rows, b.templates.len(), b.truncated))
                        .collect()
                })
                .collect()
        };
        let s =
            |n: &str, span, rows, shown, truncated| (n.to_owned(), span, rows, shown, truncated);
        assert_eq!(
            summary(layout(&groups, 4, &[])),
            vec![
                vec![s("A", 3, 5, 14, false), s("B", 1, 3, 3, false)],
                vec![s("C", 3, 3, 7, false), s("D", 1, 1, 1, false)],
            ]
        );
        assert_eq!(
            summary(layout(&groups, 1, &[])),
            vec![
                vec![s("A", 1, 6, 5, true)],
                vec![s("B", 1, 3, 3, false)],
                vec![s("C", 1, 6, 5, true)],
                vec![s("D", 1, 1, 1, false)],
            ]
        );
        assert_eq!(
            summary(layout(&groups, 3, &["a".into()])),
            vec![vec![s("A", 3, 5, 14, false)]]
        );
    }
}
