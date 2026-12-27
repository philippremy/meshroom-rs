//! Upstream's `CameraResponseGraph`: the camera response function that
//! `LdrToHdrCalibration` writes for the picked view's camera, a CSV file of
//! the brightness and a curve by channel.

use std::{
    path::{Path, PathBuf},
    time::SystemTime,
};

use eframe::egui::{self, Color32, Rect, RichText, Sense, vec2};
use egui_plot::{Legend, Line, Plot, PlotPoints};

use crate::theme;

/// What a response file holds: the brightness, and each curve with its name.
#[derive(Debug, PartialEq)]
pub struct Curves {
    pub brightness: Vec<f64>,
    pub curves: Vec<(String, Vec<f64>)>,
}

impl Curves {
    /// Upstream's `rgbCurve::write`: a header `name,Red,Green,Blue,` and a line
    /// by brightness, each value followed by a comma. Upstream draws nothing
    /// with fewer than four columns.
    pub fn parse(text: &str) -> Result<Self, String> {
        let fields = |line: &str| -> Vec<String> {
            let mut fields: Vec<String> = line.split(',').map(|f| f.trim().to_owned()).collect();
            if fields.last().is_some_and(String::is_empty) {
                fields.pop();
            }
            fields
        };
        let mut lines = text.lines().filter(|l| !l.trim().is_empty());
        let header = fields(lines.next().ok_or("empty")?);
        if header.len() < 4 {
            return Err(format!("{} columns, not 4", header.len()));
        }
        let mut brightness = Vec::new();
        let mut curves: Vec<(String, Vec<f64>)> = header[1..]
            .iter()
            .map(|name| (name.clone(), Vec::new()))
            .collect();
        for (number, line) in lines.enumerate() {
            let values = fields(line)
                .iter()
                .map(|f| f.parse::<f64>())
                .collect::<Result<Vec<f64>, _>>()
                .map_err(|e| format!("line {}: {e}", number + 2))?;
            let Some((&x, ys)) = values.split_first() else {
                continue;
            };
            brightness.push(x);
            for ((_, curve), &y) in curves.iter_mut().zip(ys) {
                curve.push(y);
            }
        }
        Ok(Self { brightness, curves })
    }
}

/// Upstream colours a curve by its name, as a colour's name.
fn color(name: &str) -> Option<Color32> {
    match name.to_lowercase().as_str() {
        "red" => Some(Color32::from_rgb(0xff, 0x00, 0x00)),
        "green" => Some(Color32::from_rgb(0x00, 0x80, 0x00)),
        "blue" => Some(Color32::from_rgb(0x00, 0x00, 0xff)),
        _ => None,
    }
}

#[derive(Default)]
pub struct Response {
    pub on: bool,
    read: Option<(PathBuf, Option<SystemTime>, Result<Curves, String>)>,
}

impl Response {
    /// Draws the response of `file` over the middle of `area`.
    pub fn ui(&mut self, ui: &mut egui::Ui, area: Rect, file: Option<&Path>) {
        if !self.on {
            return;
        }
        // Upstream's size: 350 to 400 points wide, three quarters as high.
        let width = area.width().clamp(350.0, 400.0);
        let rect = Rect::from_center_size(area.center(), vec2(width, width * 0.75 + 24.0));
        let mut child = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(rect)
                .layout(egui::Layout::top_down(egui::Align::Center)),
        );
        let ui = &mut child;
        ui.painter().rect_filled(rect, 4.0, theme::window());
        ui.interact(
            rect,
            egui::Id::unique("response backing"),
            Sense::click_and_drag(),
        );
        ui.label(RichText::new("Camera Response Function (CRF)").strong());
        let Some(file) = file else {
            ui.label(RichText::new("No computed LdrToHdrCalibration").color(theme::weak()));
            return;
        };
        let modified = std::fs::metadata(file).and_then(|m| m.modified()).ok();
        if !self
            .read
            .as_ref()
            .is_some_and(|(read, when, _)| read == file && *when == modified)
        {
            let curves = std::fs::read_to_string(file)
                .map_err(|e| e.to_string())
                .and_then(|text| Curves::parse(&text))
                .map_err(|e| format!("{}: {e}", file.display()));
            self.read = Some((file.to_owned(), modified, curves));
        }
        let Some((_, _, curves)) = &self.read else {
            return;
        };
        let curves = match curves {
            Ok(curves) => curves,
            Err(error) => {
                ui.add(egui::Label::new(RichText::new(error).color(theme::WARNING)).wrap());
                return;
            }
        };
        let first = curves.brightness.first().copied().unwrap_or(0.0);
        let last = curves.brightness.last().copied().unwrap_or(1.0);
        Plot::new("camera response")
            .x_axis_label("Camera Brightness")
            .y_axis_label("Normalized Radiance")
            .include_x(first)
            .include_x(last)
            .include_y(0.0)
            .include_y(1.0)
            .legend(Legend::default().follow_insertion_order(true))
            .show(ui, |plot| {
                // Upstream draws the first three curves.
                for (name, values) in curves.curves.iter().take(3) {
                    let points: Vec<[f64; 2]> = curves
                        .brightness
                        .iter()
                        .zip(values)
                        .map(|(&x, &y)| [x, y])
                        .collect();
                    let mut line = Line::new(name.clone(), PlotPoints::from(points));
                    if let Some(color) = color(name) {
                        line = line.color(color);
                    }
                    plot.line(line);
                }
            });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_upstream_response() {
        let text = "Response,Red,Green,Blue,\n0,0.000000,0.000000,0.000000,\n1,0.010000,0.020000,0.030000,\n";
        let curves = Curves::parse(text).unwrap();
        assert_eq!(curves.brightness, [0.0, 1.0]);
        assert_eq!(curves.curves[1], ("Green".to_owned(), vec![0.0, 0.02]));
        assert!(Curves::parse("Response,Red,\n0,1,\n").is_err());
    }
}
