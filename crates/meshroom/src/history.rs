//! The changes made to a project, to undo and redo, and whether it is saved.
//!
//! A change is one of upstream's interface operations, named as its undo stack
//! names it. Each keeps the project from before it, which is small.

use meshroom_core::{Context, Project, edit, registry};
use serde_json::Value;

#[derive(Debug, Clone, PartialEq)]
pub enum Change {
    Set {
        node: String,
        path: String,
        value: Value,
    },
    Reset {
        node: String,
        path: String,
    },
    Append {
        node: String,
        path: String,
    },
    RemoveItem {
        node: String,
        path: String,
    },
    Connect {
        source: String,
        node: String,
        path: String,
    },
    Disconnect {
        node: String,
        path: String,
    },
    /// Several links taken away: (node, path).
    Disconnects(Vec<(String, String)>),
    Add {
        node_type: String,
        position: [i64; 2],
    },
    Remove(Vec<String>),
    RemoveFrom(Vec<String>),
    Duplicate(Vec<String>),
    DuplicateFrom(Vec<String>),
    /// Nodes to their new places.
    Move(edit::Places),
    /// Nodes to their new places, all at once: what this is called.
    Arrange(edit::Places, &'static str),
    /// The nodes in a text from the clipboard, around a place.
    Paste {
        text: String,
        position: [f64; 2],
    },
    /// Nodes copied to the clipboard and taken away.
    Cut(Vec<String>),
    /// A node added with inputs set, as one change: (input, value).
    AddWith {
        node_type: String,
        position: [i64; 2],
        values: Vec<(String, Value)>,
        label: String,
    },
    /// The words added to a node's command lines.
    ExtraArguments {
        node: String,
        text: String,
    },
    /// Inputs set together, as one change: (node, input, value).
    SetAll {
        values: Vec<(String, String, Value)>,
        label: String,
    },
}

impl Change {
    /// Upstream's name for it in the undo stack.
    pub fn label(&self) -> String {
        match self {
            Change::Set { node, path, .. } => format!("Set Attribute '{node}.{path}'"),
            Change::Reset { path, .. } => format!("Reset Attribute '{path}'"),
            Change::Append { node, path } => format!("Append to {node}.{path}"),
            Change::RemoveItem { node, path } => format!("Remove {node}.{path}"),
            Change::Connect { source, node, path } => {
                format!("Connect '{source}'->'{node}.{path}'")
            }
            Change::Disconnect { node, path } => format!("Disconnect '{node}.{path}'"),
            Change::Disconnects(_) => "Disconnect Nodes".into(),
            Change::Add { node_type, .. } => format!("Add Node {node_type}"),
            Change::Remove(_) => "Remove Nodes".into(),
            Change::RemoveFrom(_) => "Remove Nodes From Selected Nodes".into(),
            Change::Duplicate(_) => "Duplicate Selected Nodes".into(),
            Change::DuplicateFrom(_) => "Duplicate Nodes From Selected Nodes".into(),
            Change::Move(nodes) if nodes.len() == 1 => format!("Move {}", nodes[0].0),
            Change::Move(_) => "Move Selected Nodes".into(),
            Change::Arrange(_, label) => (*label).into(),
            Change::Paste { .. } => "Paste Nodes".into(),
            Change::Cut(_) => "Cut Nodes".into(),
            Change::ExtraArguments { node, .. } => format!("Set Extra Arguments of '{node}'"),
            Change::AddWith { label, .. } | Change::SetAll { label, .. } => label.clone(),
        }
    }

    /// Makes the change; returns the nodes it makes, to select them.
    pub fn apply(
        &self,
        project: &mut Project,
        context: &Context,
    ) -> Result<Vec<String>, edit::Error> {
        let registry = registry();
        fn names(nodes: &[String]) -> Vec<&str> {
            nodes.iter().map(String::as_str).collect()
        }
        match self {
            Change::Set { node, path, value } => {
                project.set(registry, node, path, value.clone())?
            }
            Change::Reset { node, path } => project.reset(registry, node, path)?,
            Change::Append { node, path } => project.append(registry, node, path, None)?,
            Change::RemoveItem { node, path } => project.remove_item(registry, node, path)?,
            Change::Connect { source, node, path } => {
                project.connect(registry, source, node, path)?
            }
            Change::Disconnect { node, path } => project.disconnect(registry, node, path)?,
            Change::Disconnects(links) => {
                // Items of a list from the last, so that the others keep their
                // place.
                let mut links = links.clone();
                links.sort_by(|a, b| b.cmp(a));
                for (node, path) in links {
                    project.disconnect(registry, &node, &path)?;
                }
            }
            Change::Add {
                node_type,
                position,
            } => {
                let desc = registry
                    .get(node_type)
                    .ok_or_else(|| edit::Error::NoType(node_type.clone()))?;
                return Ok(vec![project.add_node(desc, *position)]);
            }
            Change::Remove(nodes) | Change::Cut(nodes) => {
                for node in nodes {
                    project.remove_node(registry, node)?;
                }
            }
            Change::RemoveFrom(nodes) => project.remove_nodes_from(registry, &names(nodes))?,
            Change::Duplicate(nodes) => return project.duplicate(registry, context, &names(nodes)),
            Change::DuplicateFrom(nodes) => {
                return project.duplicate_from(registry, context, &names(nodes));
            }
            Change::Move(nodes) | Change::Arrange(nodes, _) => {
                for (node, position) in nodes {
                    project.move_node(node, *position)?;
                }
            }
            Change::Paste { text, position } => {
                return project.paste(registry, text, *position);
            }
            Change::ExtraArguments { node, text } => {
                project.set_extra_arguments(node, text)?;
            }
            Change::AddWith {
                node_type,
                position,
                values,
                ..
            } => {
                let desc = registry
                    .get(node_type)
                    .ok_or_else(|| edit::Error::NoType(node_type.clone()))?;
                let node = project.add_node(desc, *position);
                for (path, value) in values {
                    project.set(registry, &node, path, value.clone())?;
                }
                return Ok(vec![node]);
            }
            Change::SetAll { values, .. } => {
                for (node, path, value) in values {
                    project.set(registry, node, path, value.clone())?;
                }
            }
        }
        Ok(Vec::new())
    }
}

struct Entry {
    label: String,
    /// The project before the change.
    before: Project,
    /// Which state of the project the change made.
    generation: u64,
    /// Changes made by one gesture, such as a drag, are one.
    gesture: Option<u64>,
}

#[derive(Default)]
pub struct History {
    undo: Vec<Entry>,
    redo: Vec<Entry>,
    /// The state of the project shown, and the one last saved.
    generation: u64,
    saved: u64,
    next: u64,
}

impl History {
    /// A project newly read: nothing to undo, and saved.
    pub fn clear(&mut self) {
        *self = Self::default();
    }

    /// Records a change made to `before`; one of the same gesture as the last
    /// joins it.
    pub fn record(&mut self, label: String, before: Project, gesture: Option<u64>) {
        self.redo.clear();
        self.next += 1;
        self.generation = self.next;
        if let Some(last) = self.undo.last_mut()
            && gesture.is_some()
            && last.gesture == gesture
        {
            last.generation = self.generation;
            return;
        }
        self.undo.push(Entry {
            label,
            before,
            generation: self.generation,
            gesture,
        });
    }

    /// The project to go back to, given the one shown.
    pub fn undo(&mut self, current: Project) -> Option<Project> {
        let entry = self.undo.pop()?;
        let generation = self.undo.last().map_or(0, |e| e.generation);
        self.redo.push(Entry {
            label: entry.label,
            before: current,
            generation: entry.generation,
            gesture: None,
        });
        self.generation = generation;
        Some(entry.before)
    }

    pub fn redo(&mut self, current: Project) -> Option<Project> {
        let entry = self.redo.pop()?;
        self.generation = entry.generation;
        self.undo.push(Entry {
            label: entry.label,
            before: current,
            generation: entry.generation,
            gesture: None,
        });
        Some(entry.before)
    }

    pub fn undo_label(&self) -> Option<&str> {
        self.undo.last().map(|e| e.label.as_str())
    }

    pub fn redo_label(&self) -> Option<&str> {
        self.redo.last().map(|e| e.label.as_str())
    }

    pub fn mark_saved(&mut self) {
        self.saved = self.generation;
    }

    pub fn modified(&self) -> bool {
        self.generation != self.saved
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn project(text: &str) -> Project {
        Project::parse(&format!(r#"{{"graph": {{"{text}": {{}}}}}}"#)).unwrap()
    }

    #[test]
    fn undo_redo_and_saved() {
        let mut history = History::default();
        assert!(!history.modified());
        history.record("one".into(), project("A"), None);
        history.record("two".into(), project("B"), Some(7));
        // The same drag goes on: still one change.
        history.record("two".into(), project("C"), Some(7));
        assert!(history.modified());
        assert_eq!(history.undo_label(), Some("two"));

        let back = history.undo(project("D")).unwrap();
        assert!(back.nodes().contains_key("B"));
        assert_eq!(history.redo_label(), Some("two"));
        history.mark_saved();
        let again = history.redo(back).unwrap();
        assert!(again.nodes().contains_key("D"));
        assert!(history.modified());
        history.undo(again).unwrap();
        assert!(!history.modified());
        history.undo(project("B")).unwrap();
        assert!(history.modified());
        assert!(history.undo(project("A")).is_none());
    }

    #[test]
    fn a_node_added_with_values_is_one_change() {
        let mut project = project("A");
        let context = Context::default();
        let views = serde_json::json!([{"path": "/i/a.jpg", "viewId": "5"}]);
        let add = Change::AddWith {
            node_type: "CameraInit".into(),
            position: [0, 120],
            values: vec![("viewpoints".into(), views)],
            label: "Add 1 Images".into(),
        };
        assert_eq!(add.label(), "Add 1 Images");
        let made = add.apply(&mut project, &context).unwrap();
        assert_eq!(made, ["CameraInit_1"]);
        let node = &project.nodes()["CameraInit_1"];
        assert_eq!(node["position"], serde_json::json!([0, 120]));
        // Set as the input takes it: a number.
        assert_eq!(node["inputs"]["viewpoints"][0]["viewId"], 5);

        let set = Change::SetAll {
            values: vec![(
                "CameraInit_1".into(),
                "viewpoints".into(),
                serde_json::json!([]),
            )],
            label: "Add 0 Images".into(),
        };
        assert!(set.apply(&mut project, &context).unwrap().is_empty());
        assert_eq!(
            project.nodes()["CameraInit_1"]["inputs"]["viewpoints"],
            serde_json::json!([])
        );
    }
}
