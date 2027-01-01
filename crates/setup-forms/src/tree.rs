// Portions ported from Inno Setup, and altered. See THIRD_PARTY_NOTICES.md.
// Copyright (C) 1997-2026 Jordan Russell. All rights reserved.
// Portions Copyright (C) 2000-2026 Martijn Laan. All rights reserved.

//! The controls of all windows, and where they are.

use crate::{
    control::{Align, Anchors, Control, Data, Font, Kind, Rect, Weight},
    layouts::{self, Layout},
    metrics::Metrics,
};

/// The number of a control. None is used twice.
#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct Id(pub u32);

/// Multiplies and divides, and rounds as Windows does.
pub(crate) fn mul_div(number: i32, numerator: i32, denominator: i32) -> i32 {
    if denominator == 0 {
        return -1;
    }
    let product = i64::from(number) * i64::from(numerator);
    let denominator = i64::from(denominator);
    let half = denominator.abs() / 2;
    let rounded = if (product < 0) == (denominator < 0) {
        product + half * denominator.signum()
    } else {
        product - half * denominator.signum()
    };
    (rounded / denominator) as i32
}

/// How the units of a layout become pixels.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Scale {
    /// The units of the font.
    pub base: (i32, i32),
    /// The units that the layout is for.
    pub original: (i32, i32),
}

impl Default for Scale {
    fn default() -> Self {
        Self {
            base: (7, 15),
            original: (7, 15),
        }
    }
}

impl Scale {
    /// Scales a width.
    pub fn x(self, number: i32) -> i32 {
        mul_div(number, self.base.0, self.original.0)
    }

    /// Scales a height.
    pub fn y(self, number: i32) -> i32 {
        mul_div(number, self.base.1, self.original.1)
    }
}

/// What a script says about the look of all windows.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Style {
    /// `DialogFontName` and `DialogFontSize`
    pub font: (String, i32),
    /// `WelcomeFontName` and `WelcomeFontSize`
    pub welcome_font: (String, i32),
    /// `DialogFontBaseScaleWidth` and `DialogFontBaseScaleHeight`
    pub base_scale: (i32, i32),
    /// `WizardSizePercent`
    pub size_percent: (i32, i32),
    /// `WizardKeepAspectRatio`
    pub keeps_aspect_ratio: bool,
    /// Whether texts are written from right to left.
    pub right_to_left: bool,
    /// `WizardStyle=modern`
    pub is_modern: bool,
    /// `WizardStyle=hidebevels`
    pub hides_bevels: bool,
}

impl Default for Style {
    fn default() -> Self {
        Self {
            font: ("Segoe UI".to_owned(), 9),
            welcome_font: ("Segoe UI".to_owned(), 14),
            base_scale: (7, 15),
            size_percent: (120, 120),
            keeps_aspect_ratio: true,
            right_to_left: false,
            is_modern: true,
            hides_bevels: false,
        }
    }
}

impl Style {
    /// A font that a script names, or Segoe UI where that is not installed.
    pub(crate) fn make_font(
        metrics: &dyn Metrics,
        (name, size): &(String, i32),
        fallback_size: i32,
    ) -> Font {
        let height = |size| mul_div(size, metrics.dpi(), 72);
        if !name.is_empty() && metrics.has_font(name) {
            return Font {
                name: name.clone(),
                height: height(*size),
                ..Font::default()
            };
        }
        Font {
            height: height(fallback_size),
            ..Font::default()
        }
    }

    /// The font of all windows, and how their layouts are scaled for it.
    pub fn scale(&self, metrics: &dyn Metrics) -> (Font, Scale) {
        let font = Self::make_font(metrics, &self.font, 9);
        let mut scale = Scale {
            base: metrics.base_units(&font),
            original: self.base_scale,
        };
        if self.keeps_aspect_ratio {
            let (base, original) = (scale.base, scale.original);
            if base.0 * original.1 > base.1 * original.0 {
                scale.base.1 = base.0;
                scale.original.1 = original.0;
            } else {
                scale.base.0 = base.1;
                scale.original.0 = original.1;
            }
        }
        (font, scale)
    }
}

/// All controls.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Tree {
    controls: Vec<Option<Control>>,
    forms: Vec<Id>,
}

impl std::ops::Index<Id> for Tree {
    type Output = Control;

    /// # Panics
    ///
    /// If the control was removed.
    fn index(&self, id: Id) -> &Control {
        self.get(id).expect("the control exists")
    }
}

impl std::ops::IndexMut<Id> for Tree {
    fn index_mut(&mut self, id: Id) -> &mut Control {
        self.controls[id.0 as usize]
            .as_mut()
            .expect("the control exists")
    }
}

/// The text of a control with its mark for the keyboard taken out, and the letter that was marked.
pub fn split_mnemonic(text: &str) -> (String, Option<char>) {
    let mut out = String::with_capacity(text.len());
    let mut letter = None;
    let mut characters = text.chars();
    while let Some(character) = characters.next() {
        if character != '&' {
            out.push(character);
            continue;
        }
        if let Some(next) = characters.next() {
            if next != '&' {
                letter = Some(next);
            }
            out.push(next);
        }
    }
    (out, letter)
}

impl Tree {
    /// The windows, the oldest first.
    pub fn forms(&self) -> &[Id] {
        &self.forms
    }

    /// A control, unless it was removed.
    pub fn get(&self, id: Id) -> Option<&Control> {
        self.controls.get(id.0 as usize)?.as_ref()
    }

    /// Adds a control without a parent. A window is one of those that can be shown.
    pub fn add(&mut self, control: Control) -> Id {
        let id = Id(u32::try_from(self.controls.len()).expect("there are few controls"));
        if control.kind == Kind::Form {
            self.forms.push(id);
        }
        self.controls.push(Some(control));
        id
    }

    /// Removes a control and all in it.
    pub fn remove(&mut self, id: Id) {
        if self.get(id).is_none() {
            return;
        }
        self.set_parent(id, None);
        self.forms.retain(|form| *form != id);
        for child in self[id].children.clone() {
            self.remove(child);
        }
        self.controls[id.0 as usize] = None;
    }

    /// Puts a control into another one, in front of the others there.
    pub fn set_parent(&mut self, id: Id, parent: Option<Id>) {
        if self[id].parent == parent {
            return;
        }
        if let Some(old) = self[id].parent {
            self[old].children.retain(|child| *child != id);
            self[id].tab_order = -1;
            if let Data::Notebook(active) = &mut self[old].data
                && *active == Some(id)
            {
                *active = None;
            }
        }
        self[id].parent = parent;
        let Some(parent) = parent else { return };
        self[parent].children.push(id);
        if !self[id].kind.is_graphic() {
            let last = self.siblings_with_order(parent, id);
            if self[id].tab_order < 0 {
                self[id].tab_order = last;
            }
        }
        if self[id].kind == Kind::Page {
            let bounds = self[parent].bounds;
            self.set_bounds(id, Rect::new(0, 0, bounds.width, bounds.height));
        } else {
            self.align_children(parent);
        }
    }

    fn siblings_with_order(&self, parent: Id, id: Id) -> i32 {
        let siblings = self[parent].children.iter().filter(|child| **child != id);
        siblings
            .map(|child| self[*child].tab_order)
            .max()
            .unwrap_or(-1)
            + 1
    }

    /// Finds a control in another one by its name, whatever its case.
    pub fn find(&self, parent: Id, name: &str) -> Option<Id> {
        self[parent].children.iter().find_map(|child| {
            if self[*child].name.eq_ignore_ascii_case(name) {
                return Some(*child);
            }
            self.find(*child, name)
        })
    }

    /// The window that a control lies in.
    pub fn form_of(&self, id: Id) -> Option<Id> {
        let mut current = id;
        while let Some(parent) = self.get(current)?.parent {
            current = parent;
        }
        (self[current].kind == Kind::Form).then_some(current)
    }

    /// Whether a control is on its window's page that is shown, and it and all around it are visible.
    pub fn is_shown(&self, id: Id) -> bool {
        let mut current = id;
        loop {
            let control = &self[current];
            if control.kind == Kind::Form {
                return true;
            }
            let Some(parent) = control.parent else {
                return false;
            };
            let is_there = match (&self[parent].data, control.kind) {
                (Data::Notebook(active), Kind::Page) => *active == Some(current),
                _ => control.is_visible,
            };
            if !is_there {
                return false;
            }
            current = parent;
        }
    }

    /// Whether a control and all around it can be used.
    pub fn is_usable(&self, id: Id) -> bool {
        let mut current = Some(id);
        while let Some(id) = current {
            if !self[id].is_enabled {
                return false;
            }
            current = self[id].parent;
        }
        true
    }

    /// Whether a control can have the keyboard now.
    pub fn can_focus(&self, id: Id) -> bool {
        self[id].kind.takes_focus() && self.is_shown(id) && self.is_usable(id)
    }

    /// The font of a control.
    pub fn font(&self, id: Id) -> Font {
        let mut current = Some(id);
        while let Some(id) = current {
            if let Some(font) = &self[id].font {
                return font.clone();
            }
            current = self[id].parent;
        }
        // What a control has before it lies in a window.
        Font::default()
    }

    /// Gives a control the font of its parent with another weight.
    pub fn set_weight(&mut self, id: Id, weight: Weight) {
        let mut font = self.font(id);
        font.weight = weight;
        self[id].font = Some(font);
    }

    /// Gives a label the larger letters of a title.
    pub(crate) fn set_title(&mut self, id: Id, metrics: &dyn Metrics) {
        let mut font = self.font(id);
        font.height = mul_div(12, metrics.dpi(), 72);
        font.weight = Weight::Bold;
        self[id].font = Some(font);
    }

    /// The controls that the keyboard reaches in a control, in the order of the Tab key.
    pub fn tab_stops(&self, parent: Id) -> Vec<Id> {
        let mut out = Vec::new();
        for child in self.ordered_children(parent) {
            let control = &self[child];
            if control.kind.is_container() {
                out.extend(self.tab_stops(child));
            } else if control.is_tab_stop && self.can_focus(child) {
                out.push(child);
            }
        }
        out
    }

    /// The controls in a control: first those that are painted on it, then the others in the order of the Tab key.
    pub fn ordered_children(&self, parent: Id) -> Vec<Id> {
        let mut children = self[parent].children.clone();
        children.sort_by_key(|child| {
            let control = &self[*child];
            (
                !control.kind.is_graphic(),
                match control.kind.is_graphic() {
                    true => 0,
                    false => control.tab_order,
                },
            )
        });
        children
    }

    /// Lets the window give the keyboard to a control.
    pub fn focus(&mut self, id: Id) {
        let Some(form) = self.form_of(id) else { return };
        if let Data::Form {
            active,
            activations,
            ..
        } = &mut self[form].data
        {
            *active = Some(id);
            *activations = activations.wrapping_add(1);
        }
    }

    /// Whether there is a window for a form, seen or not.
    pub fn has_window(&self, form: Id) -> bool {
        let keeps_window = matches!(
            self[form].data,
            Data::Form {
                keeps_window: true,
                ..
            }
        );
        self[form].is_visible || keeps_window
    }

    /// How often the program minimized a window.
    pub fn minimizations(&self, form: Id) -> u32 {
        match self[form].data {
            Data::Form { minimizations, .. } => minimizations,
            _ => 0,
        }
    }

    /// Minimizes a window.
    pub fn minimize(&mut self, form: Id) {
        if let Data::Form { minimizations, .. } = &mut self[form].data {
            *minimizations = minimizations.wrapping_add(1);
        }
    }

    /// How often the program moved the keyboard in a window.
    pub fn activations(&self, form: Id) -> u32 {
        match self[form].data {
            Data::Form { activations, .. } => activations,
            _ => 0,
        }
    }

    /// Moves a control, or changes its size. Those in it follow as their anchors say.
    pub fn set_bounds(&mut self, id: Id, bounds: Rect) {
        let old = self[id].bounds;
        let bounds = Rect {
            width: bounds.width.max(0),
            height: bounds.height.max(0),
            ..bounds
        };
        self[id].bounds = bounds;
        let (dx, dy) = (bounds.width - old.width, bounds.height - old.height);
        if dx != 0 || dy != 0 {
            for child in self[id].children.clone() {
                self.follow(child, bounds, dx, dy);
            }
            self.align_children(id);
        }
    }

    fn follow(&mut self, id: Id, parent: Rect, dx: i32, dy: i32) {
        let control = &self[id];
        if control.kind == Kind::Page {
            self.set_bounds(id, Rect::new(0, 0, parent.width, parent.height));
            return;
        }
        if control.align != Align::None {
            return;
        }
        let mut bounds = control.bounds;
        let anchors = control.anchors;
        let along = |start: bool, end: bool, position: &mut i32, size: &mut i32, change: i32| match (
            start, end,
        ) {
            (true, true) => *size += change,
            (false, true) => *position += change,
            (false, false) => *position += change / 2,
            (true, false) => {}
        };
        let (left, right) = (Anchors::LEFT, Anchors::RIGHT);
        let (top, bottom) = (Anchors::TOP, Anchors::BOTTOM);
        along(
            anchors.contains(left),
            anchors.contains(right),
            &mut bounds.left,
            &mut bounds.width,
            dx,
        );
        along(
            anchors.contains(top),
            anchors.contains(bottom),
            &mut bounds.top,
            &mut bounds.height,
            dy,
        );
        self.set_bounds(id, bounds);
    }

    /// Lets a control fill a part of its parent, or gives it back the place that it had before.
    pub fn set_align(&mut self, id: Id, align: Align) {
        let before = std::mem::replace(&mut self[id].align, align);
        match (before, align) {
            (Align::None, _) => self[id].own_bounds = Some(self[id].bounds),
            (_, Align::None) => {
                if let Some(bounds) = self[id].own_bounds.take() {
                    self.set_bounds(id, bounds);
                }
            }
            _ => {}
        }
        if let Some(parent) = self[id].parent {
            self.align_children(parent);
        }
    }

    /// Lets the controls in a control fill it, as their alignment says.
    pub fn align_children(&mut self, parent: Id) {
        let size = self[parent].bounds;
        let mut free = Rect::new(0, 0, size.width, size.height);
        for align in [
            Align::Top,
            Align::Bottom,
            Align::Left,
            Align::Right,
            Align::Client,
        ] {
            for child in self[parent].children.clone() {
                let control = &self[child];
                if control.align != align || !control.is_visible {
                    continue;
                }
                let Rect { width, height, .. } = control.bounds;
                let bounds = match align {
                    Align::Top => Rect::new(free.left, free.top, free.width, height),
                    Align::Bottom => {
                        Rect::new(free.left, free.bottom() - height, free.width, height)
                    }
                    Align::Left => Rect::new(free.left, free.top, width, free.height),
                    Align::Right => Rect::new(free.right() - width, free.top, width, free.height),
                    _ => free,
                };
                match align {
                    Align::Top => {
                        free.top += height;
                        free.height -= height;
                    }
                    Align::Bottom => free.height -= height,
                    Align::Left => {
                        free.left += width;
                        free.width -= width;
                    }
                    Align::Right => free.width -= width,
                    _ => {}
                }
                self.set_bounds(child, bounds);
            }
        }
    }

    /// Does what is left for the time when windows are shown: mirrors their controls, and puts them into the middle of
    /// the screen.
    pub fn prepare_forms(&mut self) {
        for form in self.forms.clone() {
            if !self[form].is_visible {
                continue;
            }
            let Data::Form {
                flips,
                is_flipped,
                centers,
                place,
                ..
            } = &mut self[form].data
            else {
                continue;
            };
            if std::mem::take(centers) {
                *place = None;
            }
            if std::mem::take(flips) {
                *is_flipped = !*is_flipped;
                self.flip(form);
            }
        }
    }

    /// Mirrors all controls in a control.
    pub fn flip(&mut self, parent: Id) {
        let width = self[parent].bounds.width;
        for child in self[parent].children.clone() {
            let control = &mut self[child];
            let (left, right) = (
                control.anchors.contains(Anchors::LEFT),
                control.anchors.contains(Anchors::RIGHT),
            );
            if left != right {
                control.anchors.toggle(Anchors::LEFT | Anchors::RIGHT);
            }
            if control.kind != Kind::Page {
                control.bounds.left = width - control.bounds.width - control.bounds.left;
            }
            self.flip(child);
        }
    }

    /// Moves the top of a control down and leaves its end where it is.
    pub fn lower_top(&mut self, id: Id, amount: i32) {
        let mut bounds = self[id].bounds;
        bounds.top += amount;
        bounds.height -= amount;
        self.set_bounds(id, bounds);
    }

    /// Moves a control down.
    pub fn move_down(&mut self, id: Id, amount: i32) {
        let mut bounds = self[id].bounds;
        bounds.top += amount;
        self.set_bounds(id, bounds);
    }

    fn label_size(&self, id: Id, metrics: &dyn Metrics) -> (i32, i32) {
        let control = &self[id];
        let Data::Text {
            wraps,
            has_mnemonic,
            ..
        } = control.data
        else {
            return (control.bounds.width, control.bounds.height);
        };
        let font = self.font(id);
        let shown = match control.kind {
            Kind::LinkLabel => without_links(&control.text),
            _ => control.text.clone(),
        };
        // What a label with a window of its own has around its text.
        let space = match control.kind {
            Kind::LinkLabel => 4,
            _ => i32::from(control.class != "TLabel"),
        };
        let text = match shown.as_str() {
            "" if control.kind == Kind::LinkLabel => return (space, space),
            "" => " ",
            text => text,
        };
        let width = if wraps {
            control.bounds.width
        } else {
            let lines = text.split('\n').map(|line| line.trim_end_matches('\r'));
            let widths = lines.map(|line| metrics.width(line, &font, has_mnemonic));
            widths.max().unwrap_or(0) + space
        };
        let limit = if wraps {
            (width - space).max(1)
        } else {
            i32::MAX
        };
        (width, metrics.height(text, &font, limit) + space)
    }

    /// Makes a label as high as its text. Returns by how much it grew.
    pub fn adjust_label_height(&mut self, id: Id, metrics: &dyn Metrics) -> i32 {
        let (_, height) = self.label_size(id, metrics);
        let mut bounds = self[id].bounds;
        let change = height - bounds.height;
        bounds.height = height;
        self.set_bounds(id, bounds);
        change
    }

    /// Makes a label as large as its text, if it is one that follows it.
    pub fn adjust_label(&mut self, id: Id, metrics: &dyn Metrics) {
        if !matches!(
            self[id].data,
            Data::Text {
                is_auto_size: true,
                has_window,
                ..
            } if has_window || self[id].kind != Kind::LinkLabel
        ) {
            return;
        }
        let (width, height) = self.label_size(id, metrics);
        let bounds = self[id].bounds;
        self.set_bounds(id, Rect::new(bounds.left, bounds.top, width, height));
    }

    /// Gives labels with links that came to the screen the size of their text.
    pub fn show_link_labels(&mut self, metrics: &dyn Metrics) {
        let mut rest = self.forms().to_vec();
        rest.retain(|form| self[*form].is_visible);
        while let Some(id) = rest.pop() {
            rest.extend(&self[id].children);
            if self[id].kind != Kind::LinkLabel || !self.is_shown(id) {
                continue;
            }
            if let Data::Text { has_window, .. } = &mut self[id].data
                && !std::mem::replace(has_window, true)
            {
                self.adjust_label(id, metrics);
            }
        }
    }

    /// Sets the text of a label, and its size if that follows the text.
    pub fn set_label(&mut self, id: Id, text: &str, metrics: &dyn Metrics) {
        text.clone_into(&mut self[id].text);
        self.adjust_label(id, metrics);
    }

    /// Sets the text of a control for the user to change.
    pub fn set_edit(&mut self, id: Id, text: &str) {
        if self[id].text == text {
            return;
        }
        text.clone_into(&mut self[id].text);
        let selection = &mut self[id].look.selection;
        (selection.start, selection.length) = (0, 0);
        match &mut self[id].data {
            Data::Edit { revision, rtf, .. } => {
                *revision = revision.wrapping_add(1);
                *rtf = None;
            }
            Data::List(list) => list.revision = list.revision.wrapping_add(1),
            _ => {}
        }
    }

    /// The width of buttons that all have the same size.
    pub fn button_width(
        form_font: &Font,
        scale: Scale,
        texts: &[&str],
        metrics: &dyn Metrics,
    ) -> i32 {
        let widths = texts
            .iter()
            .map(|text| metrics.width(text, form_font, true) + scale.x(20));
        widths.fold(scale.x(75), i32::max)
    }

    /// Creates a window from its layout, and scales it for its font.
    pub(crate) fn build(
        &mut self,
        layout: &Layout,
        class: &'static str,
        style: &Style,
        metrics: &dyn Metrics,
        (keeps_width, keeps_height): (bool, bool),
    ) -> (Id, Scale) {
        let (font, scale) = style.scale(metrics);
        let line_height = metrics.base_units(&font).1;
        let mut form = Control::new(Kind::Form, class, &class[1..]);
        form.font = Some(font);
        form.is_visible = false;
        form.bounds = Rect::new(0, 0, scale.x(layout.size.0), scale.y(layout.size.1));
        let form = self.add(form);
        let mut parents = vec![form];
        for &(depth, name, class, kind, [left, top, width, height], anchors, order, flags) in
            layout.controls
        {
            let has = |flag: u16| flags & flag != 0;
            let mut control = Control::new(kind, class, name);
            control.anchors = anchors;
            control.tab_order = order;
            control.is_enabled = !has(layouts::DISABLED);
            control.is_visible = !has(layouts::HIDDEN);
            match &mut control.data {
                Data::Text {
                    is_auto_size,
                    wraps,
                    has_mnemonic,
                    ..
                } => {
                    *is_auto_size = !has(layouts::FIXED_SIZE);
                    *wraps = has(layouts::WRAPS);
                    *has_mnemonic = !has(layouts::NO_MNEMONIC);
                }
                Data::Button {
                    is_default,
                    is_cancel,
                    ..
                } => {
                    *is_default = has(layouts::DEFAULT);
                    *is_cancel = has(layouts::CANCEL);
                }
                Data::Edit { is_read_only, .. } => *is_read_only = has(layouts::READ_ONLY),
                Data::Check(checked) => *checked = Some(has(layouts::CHECKED)),
                Data::List(list) => {
                    list.is_sorted = has(layouts::SORTED);
                    list.is_editable = false;
                }
                _ => {}
            }
            let height = match kind {
                // Lines keep their thickness.
                Kind::Bevel => height,
                // Boxes for a line of text are as high as the buttons, or as the text needs.
                Kind::Edit | Kind::ComboBox => scale.y(height).max(line_height + 8),
                _ => scale.y(height),
            };
            control.bounds = Rect::new(scale.x(left), scale.y(top), scale.x(width), height);
            let id = self.add(control);
            parents.truncate(depth + 1);
            self.set_parent(id, parents.last().copied());
            parents.push(id);
        }
        let mut bounds = self[form].bounds;
        let size = (bounds.width, bounds.height);
        let (percent_x, percent_y) = style.size_percent;
        if !keeps_width && percent_x > 100 {
            bounds.width = mul_div(bounds.width, percent_x, 100);
        }
        if !keeps_height && percent_y > 100 {
            bounds.height = mul_div(bounds.height, percent_y, 100);
        }
        if let Data::Form {
            base_size,
            right_to_left,
            flips,
            ..
        } = &mut self[form].data
        {
            *base_size = size;
            *right_to_left = style.right_to_left;
            *flips = style.right_to_left;
        }
        self.set_bounds(form, bounds);
        (form, scale)
    }
}

/// The letters that a label with links shows.
pub fn without_links(text: &str) -> String {
    let mut is_mark = false;
    let shown = text.chars().filter(|letter| match letter {
        '<' => {
            is_mark = true;
            false
        }
        '>' if is_mark => {
            is_mark = false;
            false
        }
        _ => !is_mark,
    });
    shown.collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_are_rounded_as_windows_does() {
        assert_eq!(mul_div(5, 1, 2), 3);
        assert_eq!(mul_div(-5, 1, 2), -3);
        assert_eq!(mul_div(497, 120, 100), 596);
        assert_eq!(mul_div(1, 1, 0), -1);
    }

    #[test]
    fn a_mnemonic_is_taken_out() {
        assert_eq!(split_mnemonic("&Next"), ("Next".to_owned(), Some('N')));
        assert_eq!(split_mnemonic("A && B"), ("A & B".to_owned(), None));
        assert_eq!(split_mnemonic("End&"), ("End".to_owned(), None));
    }

    fn tree() -> (Tree, Id, Id) {
        let mut tree = Tree::default();
        let form = tree.add(Control::new(Kind::Form, "TForm", "Form"));
        tree.set_bounds(form, Rect::new(0, 0, 100, 100));
        let button = tree.add(Control::new(Kind::Button, "TNewButton", "Button"));
        tree.set_parent(button, Some(form));
        tree.set_bounds(button, Rect::new(10, 20, 30, 10));
        (tree, form, button)
    }

    #[test]
    fn controls_follow_the_edges_they_are_anchored_to() {
        for (anchors, expected) in [
            (Anchors::LEFT | Anchors::TOP, (10, 20, 30, 10)),
            (Anchors::all(), (10, 20, 50, 20)),
            (Anchors::RIGHT | Anchors::BOTTOM, (30, 30, 30, 10)),
            (Anchors::empty(), (20, 25, 30, 10)),
        ] {
            let (mut tree, form, button) = tree();
            tree[button].anchors = anchors;
            tree.set_bounds(form, Rect::new(0, 0, 120, 110));
            let (left, top, width, height) = expected;
            assert_eq!(tree[button].bounds, Rect::new(left, top, width, height));
        }
    }

    #[test]
    fn aligned_controls_fill_their_parent() {
        let (mut tree, form, button) = tree();
        let panel = tree.add(Control::new(Kind::Panel, "TPanel", "Panel"));
        tree[panel].align = Align::Client;
        tree[button].align = Align::Top;
        tree.set_parent(panel, Some(form));
        assert_eq!(tree[button].bounds, Rect::new(0, 0, 100, 10));
        assert_eq!(tree[panel].bounds, Rect::new(0, 10, 100, 90));
    }

    #[test]
    fn a_mirrored_window_starts_at_the_right() {
        let (mut tree, form, button) = tree();
        tree.flip(form);
        assert_eq!(tree[button].bounds, Rect::new(60, 20, 30, 10));
        assert_eq!(tree[button].anchors, Anchors::RIGHT | Anchors::TOP);
    }

    #[test]
    fn a_removed_control_is_gone_with_all_in_it() {
        let (mut tree, form, button) = tree();
        tree.remove(form);
        assert!(tree.get(form).is_none() && tree.get(button).is_none());
        assert!(tree.forms().is_empty());
    }
}
