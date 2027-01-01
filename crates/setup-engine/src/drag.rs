//! Labels that the user drags to another one, with `DragMode` set to `dmAutomatic`. No other class has the events.

use pascal_script::vm::{ObjectRef, ProcRef, Value};
use setup_forms::{Data, Frame, Id, Kind, Metrics, Mouse, Tree};
use setup_win::{control_windows, messages, mouse};

use crate::{Result, app::Cx, delphi::mul_div, forms::WindowsMetrics};

/// The height of the title bar that we draw, in units of a screen with 96 dots per inch.
pub(crate) const TITLE_BAR: i32 = 32;

/// `crNoDrop`
const NO_DROP: i32 = -13;

/// `TDragState`
#[derive(Clone, Copy)]
enum State {
    Enter,
    Leave,
    Move,
}

/// A label below the mouse, and where the mouse is in it.
type Target = (Id, (i32, i32));

/// The label that is seen at a place within a control.
fn label_at(tree: &Tree, id: Id, (x, y): (i32, i32)) -> Option<Target> {
    for child in tree[id].children.iter().rev().copied() {
        let bounds = tree[child].bounds;
        let (x, y) = (x - bounds.left, y - bounds.top);
        let is_inside = (0..bounds.width).contains(&x) && (0..bounds.height).contains(&y);
        if is_inside && tree.is_shown(child) {
            return match tree[child].kind {
                Kind::StaticText => Some((child, (x, y))),
                _ => label_at(tree, child, (x, y)),
            };
        }
    }
    None
}

impl Cx<'_> {
    /// Follows the mouse until the user lets go of a label.
    pub(crate) fn drag(&mut self, source: Id, start: Mouse) -> Result<()> {
        const PAUSE: u32 = 10;
        let object = Value::Object(self.object_of(source));
        let Some(form) = self.ui.get().tree.form_of(source) else {
            return Ok(());
        };
        self.tell(
            source,
            "onstartdrag",
            &mut [object, Value::Object(ObjectRef::NIL)],
        )?;
        let mut target = Some((source, (start.x, start.y)));
        let mut accepts = false;
        if let Some(target) = target {
            self.drag_over(target, source, State::Enter)?;
            accepts = self.drag_over(target, source, State::Move)?;
        }
        let mut before = mouse::position();
        // Forgets a press from before the drag.
        mouse::is_escaped();
        let is_dropped = loop {
            if !mouse::is_pressed() {
                break true;
            }
            if mouse::is_escaped() {
                break false;
            }
            messages::sleep(PAUSE);
            self.ui.process();
            // A handler may have removed a control.
            if self.ui.get().tree.get(source).is_none() {
                return Ok(());
            }
            let now = mouse::position();
            if std::mem::replace(&mut before, now) == now {
                continue;
            }
            let next = self.label_below(form, now);
            if next.map(|(id, _)| id) != target.map(|(id, _)| id) {
                self.leave(target, source)?;
                if let Some(next) = next {
                    self.drag_over(next, source, State::Enter)?;
                }
            }
            target = next;
            accepts = match next {
                Some(next) => self.drag_over(next, source, State::Move)?,
                None => false,
            };
            self.show_drag(source, next, accepts);
        };
        self.leave(target, source)?;
        self.show_drag(source, None, false);
        let target = target.filter(|_| is_dropped && accepts);
        let source_object = self.object_of(source);
        if let Some((id, (x, y))) = target {
            let sender = self.object_of(id);
            let arguments = &mut [sender.into(), source_object.into(), x.into(), y.into()];
            self.tell(id, "ondragdrop", arguments)?;
        }
        let (place, (x, y)) = match target {
            Some((id, place)) => (self.object_of(id), place),
            None => (ObjectRef::NIL, (0, 0)),
        };
        let arguments = &mut [source_object.into(), place.into(), x.into(), y.into()];
        self.tell(source, "onenddrag", arguments)
    }

    fn label_below(&self, form: Id, (x, y): (i32, i32)) -> Option<Target> {
        let window = self.ui.change().window_of(form);
        let (left, top) = control_windows::client_origin(window);
        let forms = self.ui.get();
        let bar = match forms.tree[form].data {
            Data::Form {
                frame: Frame::None, ..
            } => 0,
            _ => mul_div(TITLE_BAR, WindowsMetrics.dpi(), 96),
        };
        label_at(&forms.tree, form, (x - left, y - top - bar))
    }

    fn leave(&mut self, target: Option<Target>, source: Id) -> Result<()> {
        if let Some(target) = target {
            self.drag_over(target, source, State::Leave)?;
        }
        Ok(())
    }

    /// Asks a label whether it accepts what is dragged. One without a handler does not.
    fn drag_over(&mut self, (id, (x, y)): Target, source: Id, state: State) -> Result<bool> {
        let proc = self.code.handler(id, "ondragover").unwrap_or_default();
        if proc == ProcRef::Nil {
            return Ok(false);
        }
        let mut arguments = [
            Value::Object(self.object_of(id)),
            Value::Object(self.object_of(source)),
            x.into(),
            y.into(),
            (state as i64).into(),
            true.into(),
        ];
        self.call_handler(proc, &mut arguments)?;
        Ok(arguments[5].as_bool().unwrap_or_default())
    }

    fn tell(&mut self, id: Id, event: &str, arguments: &mut [Value]) -> Result<()> {
        match self.code.handler(id, event).unwrap_or_default() {
            ProcRef::Nil => Ok(()),
            proc => self.call_handler(proc, arguments),
        }
    }

    /// Shows with the mouse pointer whether the label below it accepts what is dragged.
    fn show_drag(&mut self, source: Id, target: Option<Target>, accepts: bool) {
        let mut forms = self.ui.change();
        if let Some((label, cursor)) = forms.dragged_over.take()
            && forms.tree.get(label).is_some()
        {
            forms.tree[label].look.cursor = cursor;
        }
        if let Some((id, _)) = target {
            let cursor = match accepts {
                true => forms.tree[source].look.drag_cursor,
                false => NO_DROP,
            };
            let before = std::mem::replace(&mut forms.tree[id].look.cursor, cursor);
            forms.dragged_over = Some((id, before));
        }
        forms.touch();
    }
}

#[cfg(test)]
mod tests {
    use setup_forms::{Control, Rect};

    use super::*;

    #[test]
    fn the_label_on_top_is_found_within_its_panel() {
        let mut tree = Tree::default();
        let form = tree.add(Control::new(Kind::Form, "TSetupForm", "Form"));
        tree[form].is_visible = true;
        let panel = tree.add(Control::new(Kind::Panel, "TPanel", "Panel"));
        tree.set_parent(panel, Some(form));
        tree[panel].bounds = Rect::new(10, 20, 100, 50);
        let label = tree.add(Control::new(Kind::StaticText, "TLabel", "Label"));
        tree.set_parent(label, Some(panel));
        tree[label].bounds = Rect::new(5, 5, 20, 10);
        assert_eq!(label_at(&tree, form, (17, 28)), Some((label, (2, 3))));
        assert_eq!(label_at(&tree, form, (12, 22)), None);
        assert_eq!(label_at(&tree, form, (200, 22)), None);
    }
}
