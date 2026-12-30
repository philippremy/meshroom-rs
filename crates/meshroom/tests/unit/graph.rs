use super::*;
use egui::Event;
use meshroom_core::Project;

/// The editor without a window, given what a mouse and a keyboard would.
struct Hands {
    ctx: egui::Context,
    canvas: Canvas,
    document: Document,
    selected: Option<usize>,
    modifiers: Modifiers,
    time: f64,
    commands: Vec<egui::ViewportCommand>,
}

const PAN: Vec2 = vec2(50.0, 50.0);

impl Hands {
    fn new() -> Self {
        let project = Project::parse(
            r#"{"graph": {
                    "SfMTransform_1": {"nodeType": "SfMTransform", "position": [0, 0]},
                    "SfMTransform_2": {"nodeType": "SfMTransform", "position": [300, 0],
                                       "inputs": {"input": "{SfMTransform_1.output}"}},
                    "SfMTransform_3": {"nodeType": "SfMTransform", "position": [600, 0],
                                       "inputs": {"input": "{SfMTransform_2.output}"},
                                       "internalInputs": {"label": "The last"}}
                }}"#,
        )
        .unwrap();
        let mut hands = Self {
            ctx: egui::Context::default(),
            canvas: Canvas {
                fit: None,
                pan: PAN,
                ..Canvas::default()
            },
            document: Document::empty().with(project),
            selected: None,
            modifiers: Modifiers::NONE,
            time: 0.0,
            commands: Vec::new(),
        };
        hands.give(vec![]);
        hands.give(vec![]);
        hands
    }

    fn give(&mut self, mut events: Vec<Event>) -> Vec<Action> {
        events.insert(0, Event::ModifiersChanged(self.modifiers));
        self.time += 0.05;
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1000.0, 700.0))),
            time: Some(self.time),
            events,
            ..egui::RawInput::default()
        };
        let mut actions = Vec::new();
        let output = self.ctx.clone().run_ui(input, |ui| {
            let shown = self.canvas.ui(ui, &self.document, None, &mut self.selected);
            actions.extend(shown);
        });
        for view in output.viewport_output.into_values() {
            self.commands.extend(view.commands);
        }
        actions
    }

    /// Makes the changes asked for, as the application does.
    fn apply(&mut self, actions: Vec<Action>) {
        for action in actions {
            if let Action::Change(change) = action {
                let mut project = self.document.project.clone();
                let made = change.apply(&mut project, &self.document.context());
                self.document = self.document.with(project);
                let made = made.unwrap();
                self.selected = made.last().and_then(|n| self.document.find(n));
                self.canvas.select_only(made);
            }
        }
    }

    fn button(&self, pos: Pos2, button: PointerButton, pressed: bool) -> Event {
        Event::PointerButton {
            pos,
            button,
            pressed,
            modifiers: self.modifiers,
        }
    }

    fn click(&mut self, at: Pos2, button: PointerButton) -> Vec<Action> {
        self.time += 1.0; // No double click.
        let mut actions = self.give(vec![Event::PointerMoved(at)]);
        actions.extend(self.give(vec![self.button(at, button, true)]));
        actions.extend(self.give(vec![self.button(at, button, false)]));
        actions
    }

    fn drag(&mut self, from: Pos2, to: Pos2) -> Vec<Action> {
        let left = PointerButton::Primary;
        let mut actions = self.give(vec![Event::PointerMoved(from)]);
        actions.extend(self.give(vec![self.button(from, left, true)]));
        for part in [0.3, 0.6, 1.0] {
            actions.extend(self.give(vec![Event::PointerMoved(from + (to - from) * part)]));
        }
        actions.extend(self.give(vec![self.button(to, left, false)]));
        actions
    }

    fn key(&mut self, key: Key) -> Vec<Action> {
        let event = |pressed| Event::Key {
            key,
            physical_key: None,
            pressed,
            repeat: false,
            modifiers: self.modifiers,
        };
        let (down, up) = (event(true), event(false));
        let mut actions = self.give(vec![down]);
        actions.extend(self.give(vec![up]));
        actions
    }

    /// The middle of a node's header.
    fn node(&self, name: &str) -> Pos2 {
        let node = &self.document.nodes[self.document.find(name).unwrap()];
        pos2(node.position[0] + 80.0, node.position[1] + 10.0) + PAN
    }
}

const LEFT: PointerButton = PointerButton::Primary;

#[test]
fn copy_cut_and_paste() {
    let mut hands = Hands::new();
    // Nothing in the graph has been clicked: the keys are not for it.
    assert!(hands.give(vec![Event::Copy]).is_empty());
    hands.click(hands.node("SfMTransform_2"), LEFT);
    hands.modifiers = Modifiers::SHIFT;
    hands.click(hands.node("SfMTransform_3"), LEFT);
    hands.modifiers = Modifiers::NONE;
    let copied = hands.give(vec![Event::Copy]);
    let [Action::Copy(names)] = &copied[..] else {
        panic!("no copy");
    };
    let names: Vec<&str> = names.iter().map(String::as_str).collect();
    assert_eq!(names, ["SfMTransform_2", "SfMTransform_3"]);
    let project = &hands.document.project;
    let text = project.copy_text(registry(), &hands.document.context(), &names);

    hands.give(vec![Event::PointerMoved(pos2(450.0, 450.0))]);
    let pasted = hands.give(vec![Event::Paste(text.clone())]);
    assert_eq!(pasted.len(), 1);
    hands.apply(pasted);
    // The middle of the two is at the pointer, and they are selected.
    assert_eq!(hands.canvas.selection, ["SfMTransform_4", "SfMTransform_5"]);
    assert_eq!(
        hands.document.project.position("SfMTransform_4"),
        [250, 400]
    );
    assert_eq!(
        hands.document.project.position("SfMTransform_5"),
        [550, 400]
    );
    let links = hands.document.project.links("SfMTransform_5");
    assert_eq!(links, [("input".into(), "SfMTransform_4.output".into())]);
    assert!(hands.document.project.links("SfMTransform_4").is_empty());

    let cut = hands.give(vec![Event::Cut]);
    assert!(matches!(&cut[..], [Action::Cut(names)] if names.len() == 2));

    // Typing into the search, neither goes to the graph.
    hands.canvas.search();
    hands.give(vec![]);
    assert!(hands.give(vec![Event::Paste("last".into())]).is_empty());
    assert!(hands.give(vec![Event::Cut]).is_empty());
}

#[test]
fn the_menu_pastes_where_it_was_opened() {
    let mut hands = Hands::new();
    hands.click(hands.node("SfMTransform_1"), PointerButton::Secondary);
    assert_eq!(hands.canvas.selection, ["SfMTransform_1"]);
    assert_eq!(hands.canvas.clicked, pos2(80.0, 10.0));
    // What its entry does.
    hands.canvas.pasting = Some((hands.canvas.clicked, hands.time));
    let text = r#"{"SfMMerge_1": {"nodeType": "SfMMerge"}}"#;
    let actions = hands.give(vec![Event::Paste(text.into())]);
    hands.apply(actions);
    assert_eq!(hands.document.project.position("SfMMerge_1"), [80, 10]);
    // An empty clipboard answers nothing: later pastes are not taken for it.
    hands.canvas.pasting = Some((Pos2::ZERO, hands.time));
    hands.time += 2.0;
    hands.give(vec![]);
    assert!(hands.canvas.pasting.is_none());
}

#[test]
fn alt_selects_what_follows() {
    let mut hands = Hands::new();
    hands.modifiers = Modifiers::ALT;
    assert!(hands.click(hands.node("SfMTransform_2"), LEFT).is_empty());
    assert_eq!(hands.canvas.selection, ["SfMTransform_3", "SfMTransform_2"]);
    assert_eq!(hands.selected, hands.document.find("SfMTransform_2"));
    // Dragging with Alt still moves the view.
    hands.drag(pos2(500.0, 500.0), pos2(530.0, 520.0));
    assert_ne!(hands.canvas.pan, PAN);
    assert_eq!(hands.canvas.selection.len(), 2);
}

#[test]
fn a_line_cuts_edges() {
    let mut hands = Hands::new();
    hands.modifiers = Modifiers::ALT | Modifiers::COMMAND;
    // Between the first two nodes only.
    let actions = hands.drag(pos2(280.0, 60.0), pos2(285.0, 300.0));
    assert_eq!(hands.canvas.pan, PAN);
    assert_eq!(actions.len(), 1);
    hands.apply(actions);
    let project = &hands.document.project;
    assert!(project.links("SfMTransform_2").is_empty());
    assert_eq!(project.links("SfMTransform_3").len(), 1);
    // Where no edge is.
    let nothing = hands.drag(pos2(100.0, 500.0), pos2(300.0, 500.0));
    assert!(nothing.is_empty());

    // Alt and a click on one takes it away as well.
    hands.modifiers = Modifiers::ALT;
    let edge = &hands.document.edges[0];
    let nodes = &hands.document.nodes;
    let from = anchor(&nodes[edge.from.0], edge.from.1, true);
    let to = anchor(&nodes[edge.to.0], edge.to.1, false);
    let actions = hands.click(from + (to - from) / 2.0 + PAN, LEFT);
    hands.apply(actions);
    assert!(hands.document.edges.is_empty());
}

#[test]
fn search_goes_from_one_to_the_next() {
    let mut hands = Hands::new();
    assert_eq!(found(&hands.document, "sfmtrans").len(), 3);
    assert_eq!(found(&hands.document, " LAST ").len(), 1);
    assert!(found(&hands.document, "").is_empty());
    hands.canvas.search();
    hands.give(vec![]);
    hands.give(vec![Event::Text("transform".into())]);
    assert_eq!(hands.canvas.search.text, "transform");
    let mut seen = Vec::new();
    for _ in 0..4 {
        hands.key(Key::Enter);
        seen.push(hands.canvas.selection.clone().concat());
        // In the middle of the view.
        let node = &hands.document.nodes[hands.selected.unwrap()];
        let middle = rect(node).center().to_vec2() * hands.canvas.zoom + hands.canvas.pan;
        assert!((middle - vec2(500.0, 350.0)).length() < 20.0, "{middle:?}");
    }
    assert_eq!(seen[0], seen[3]);
    assert_ne!(seen[0], seen[1]);
    hands.modifiers = Modifiers::SHIFT;
    hands.key(Key::Enter);
    assert_eq!(hands.canvas.selection.concat(), seen[2]);
}

#[test]
fn nodes_are_arranged() {
    let mut hands = Hands::new();
    hands.modifiers = Modifiers::ALT;
    hands.click(hands.node("SfMTransform_1"), LEFT);
    hands.modifiers = Modifiers::SHIFT;
    let actions = hands.key(Key::V);
    assert!(matches!(&actions[..], [Action::Change(c)] if c.label() == "Align nodes vertically"));
    hands.apply(actions);
    let nodes = &hands.document.nodes;
    for (i, a) in nodes.iter().enumerate() {
        assert_eq!(a.position[0], 300.0);
        assert!(nodes[i + 1..].iter().all(|b| !rect(a).intersects(rect(b))));
    }
    hands.modifiers = Modifiers::NONE;
    assert!(hands.key(Key::H).is_empty());
}
