// Portions ported from Inno Setup, and altered. See THIRD_PARTY_NOTICES.md.
// Copyright (C) 1997-2026 Jordan Russell. All rights reserved.
// Portions Copyright (C) 2000-2026 Martijn Laan. All rights reserved.

//! How windows know their controls.

/// Declares the controls of a window as fields, which are found by their names.
macro_rules! named_controls {
    ($(#[$meta:meta])* $name:ident { $($field:ident: $control:literal,)* }) => {
        $(#[$meta])*
        #[derive(Clone, Debug, PartialEq)]
        #[allow(missing_docs, reason = "each field is the control of its name")]
        pub struct $name {
            /// The window.
            pub form: $crate::tree::Id,
            /// How its layout was scaled.
            pub scale: $crate::tree::Scale,
            $(pub $field: $crate::tree::Id,)*
        }

        impl $name {
            fn named(tree: &$crate::tree::Tree, form: $crate::tree::Id, scale: $crate::tree::Scale) -> Self {
                Self {
                    form,
                    scale,
                    $($field: tree.find(form, $control).expect("the layout has the control"),)*
                }
            }
        }
    };
}
