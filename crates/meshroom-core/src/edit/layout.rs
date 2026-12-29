//! Where nodes go: upstream's `GraphLayout` and alignment, with the nodes' real heights, so that
//! none covers another.

use std::collections::HashMap;

use super::{GRID_SPACING, source_node};
use crate::project::Project;

const NODE_WIDTH: i64 = 160;
/// Between nodes aligned in a row.
const PADDING: i64 = 50;

/// Nodes and their new places.
pub type Places = Vec<(String, [i64; 2])>;

impl Project {
    fn exact_position(&self, name: &str) -> [f64; 2] {
        let stored = &self.nodes()[name]["position"];
        [0, 1].map(|axis| stored[axis].as_f64().unwrap_or(0.0))
    }

    fn sources(&self, name: &str) -> Vec<String> {
        let links = self.links(name).into_iter();
        links
            .map(|(_, source)| source_node(&source).to_owned())
            .collect()
    }

    /// How many links the longest way to each node has.
    fn depths(&self) -> HashMap<String, usize> {
        fn depth(project: &Project, name: &str, known: &mut HashMap<String, usize>) -> usize {
            if let Some(&depth) = known.get(name) {
                return depth;
            }
            known.insert(name.to_owned(), 0); // A cycle stops here.
            let sources = project.sources(name);
            let deepest = sources.iter().map(|s| depth(project, s, known) + 1).max();
            known.insert(name.to_owned(), deepest.unwrap_or(0));
            deepest.unwrap_or(0)
        }
        let mut known = HashMap::new();
        for name in self.nodes().keys() {
            depth(self, name, &mut known);
        }
        known
    }

    /// Upstream's auto-layout: a column for each depth. In a column the nodes are in the order of
    /// what they are linked to, so that fewer links cross. Several nodes given are laid out among
    /// themselves, from the corner where they are; else the whole graph is, from the origin.
    pub fn auto_layout(&self, names: &[&str], height: impl Fn(&str) -> i64) -> Places {
        let some = names.len() > 1;
        let depths = self.depths();
        let mut columns: Vec<(usize, Vec<&str>)> = Vec::new();
        for name in self.nodes().keys() {
            if some && !names.contains(&name.as_str()) {
                continue;
            }
            let depth = depths[name];
            match columns.binary_search_by_key(&depth, |(d, _)| *d) {
                Ok(at) => columns[at].1.push(name),
                Err(at) => columns.insert(at, (depth, vec![name])),
            }
        }
        let corner = if some {
            [0, 1].map(|axis| {
                let along = names.iter().map(|n| self.position(n)[axis]);
                along.min().unwrap_or(0)
            })
        } else {
            [0, 0]
        };
        let mut middles: HashMap<&str, f64> = HashMap::new();
        let mut places = Vec::new();
        for (column, (_, mut nodes)) in columns.into_iter().enumerate() {
            let wanted: HashMap<&str, f64> = nodes
                .iter()
                .map(|&name| {
                    let known: Vec<f64> = (self.sources(name).iter())
                        .filter_map(|s| middles.get(s.as_str()).copied())
                        .collect();
                    let mean = known.iter().sum::<f64>() / known.len().max(1) as f64;
                    (name, mean)
                })
                .collect();
            nodes.sort_by(|a, b| wanted[a].total_cmp(&wanted[b]));
            let x = corner[0] + column as i64 * (NODE_WIDTH + GRID_SPACING);
            let mut y = corner[1];
            for name in nodes {
                let height = height(name);
                places.push((name.to_owned(), [x, y]));
                middles.insert(name, y as f64 + height as f64 / 2.0);
                y += height + GRID_SPACING;
            }
        }
        places
    }

    fn mean_position(&self, names: &[&str]) -> [i64; 2] {
        [0, 1].map(|axis| {
            let sum: f64 = names.iter().map(|n| self.exact_position(n)[axis]).sum();
            (sum / names.len() as f64) as i64
        })
    }

    /// Upstream's "Align nodes horizontally": side by side in a row around where they are.
    pub fn align_horizontally(&self, names: &[&str]) -> Places {
        if names.len() < 2 {
            return Vec::new();
        }
        let mut names = names.to_vec();
        names.sort_by(|a, b| self.exact_position(a)[0].total_cmp(&self.exact_position(b)[0]));
        let [x, y] = self.mean_position(&names);
        let count = names.len() as i64;
        let total = count * NODE_WIDTH + (count - 1) * PADDING;
        let start = (x as f64 - total as f64 / 2.0 + NODE_WIDTH as f64 / 2.0) as i64;
        (0..)
            .zip(names)
            .map(|(i, name)| (name.to_owned(), [start + i * (NODE_WIDTH + PADDING), y]))
            .collect()
    }

    /// Upstream's "Align nodes vertically": in a column. Upstream leaves their heights as they
    /// are, so that nodes of a row end up on each other; here those move down.
    pub fn align_vertically(&self, names: &[&str], height: impl Fn(&str) -> i64) -> Places {
        if names.len() < 2 {
            return Vec::new();
        }
        let [x, _] = self.mean_position(names);
        let mut names = names.to_vec();
        names.sort_by(|a, b| self.exact_position(a)[1].total_cmp(&self.exact_position(b)[1]));
        let mut free = i64::MIN;
        names
            .into_iter()
            .map(|name| {
                let y = self.position(name)[1];
                let y = if y < free { free + GRID_SPACING } else { y };
                free = y + height(name);
                (name.to_owned(), [x, y])
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn project() -> Project {
        Project::parse(
            r#"{"graph": {
                "A_1": {"position": [100, 50]},
                "B_1": {"position": [300, 50], "inputs": {"i": "{A_1.o}"}},
                "C_1": {"position": [500, 50], "inputs": {"i": "{A_1.o}"}},
                "D_1": {"position": [700, 50], "inputs": {"i": "{C_1.o}"}},
                "E_1": {"position": [900, 50], "inputs": {"i": "{B_1.o}", "j": "{A_1.o}"}}
            }}"#,
        )
        .unwrap()
    }

    fn at(places: &Places, name: &str) -> [i64; 2] {
        places.iter().find(|(n, _)| n == name).unwrap().1
    }

    #[test]
    fn columns_follow_the_links() {
        let height = |name: &str| if name == "B_1" { 300 } else { 100 };
        let places = project().auto_layout(&[], height);
        assert_eq!(at(&places, "A_1"), [0, 0]);
        assert_eq!(at(&places, "B_1"), [200, 0]);
        assert_eq!(at(&places, "C_1"), [200, 340]);
        // D comes first in the file, but E's source is above D's.
        assert_eq!(at(&places, "E_1"), [400, 0]);
        assert_eq!(at(&places, "D_1"), [400, 140]);

        let some = project().auto_layout(&["C_1", "D_1"], height);
        assert_eq!(some, [("C_1".into(), [500, 50]), ("D_1".into(), [700, 50])]);
    }

    #[test]
    fn a_row_becomes_a_column() {
        let places = project().align_vertically(&["B_1", "A_1", "C_1"], |_| 100);
        assert_eq!(at(&places, "B_1"), [300, 50]);
        assert_eq!(at(&places, "A_1"), [300, 190]);
        assert_eq!(at(&places, "C_1"), [300, 330]);
        assert!(project().align_horizontally(&["A_1"]).is_empty());
    }
}
