//! The controls of nsh-ui that `src/ui` is made of. Setup holds only these, as each one adds to its size.
//!
//! What the TSX imports from `nsh-ui` and is not here fails when a window opens.

use nsh_core::element::Registry;
use nsh_ui::{Button, Input, Progress, RadioGroup, RadioGroupItem, Textarea};

/// The set that the TSX imports as `nsh-ui`.
pub(crate) fn registry() -> Registry {
    let mut registry = Registry::ui_set("nsh-ui");
    registry
        .register::<Button>()
        .register::<Input>()
        .register::<Progress>()
        .register::<RadioGroup>()
        .register::<RadioGroupItem>()
        .register::<Textarea>();
    registry
}
