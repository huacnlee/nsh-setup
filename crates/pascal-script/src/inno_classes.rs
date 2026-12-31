//! The classes of Inno Setup by name, for a host that creates their objects without the compiler.

/// All classes with their parents, which come before them.
pub const CLASSES: &[(&str, Option<&str>)] = &[
    ("TObject", None),
    ("TPersistent", Some("TObject")),
    ("TComponent", Some("TPersistent")),
    ("TStream", Some("TObject")),
    ("TStrings", Some("TPersistent")),
    ("TStringList", Some("TStrings")),
    ("THandleStream", Some("TStream")),
    ("TFileStream", Some("THandleStream")),
    ("TStringStream", Some("TStream")),
    ("TGraphicsObject", Some("TPersistent")),
    ("TFont", Some("TGraphicsObject")),
    ("TPen", Some("TGraphicsObject")),
    ("TBrush", Some("TGraphicsObject")),
    ("TCanvas", Some("TPersistent")),
    ("TGraphic", Some("TPersistent")),
    ("TBitmap", Some("TGraphic")),
    ("TDragObject", Some("TObject")),
    ("TSizeConstraints", Some("TPersistent")),
    ("TControl", Some("TComponent")),
    ("TWinControl", Some("TControl")),
    ("TGraphicControl", Some("TControl")),
    ("TCustomControl", Some("TWinControl")),
    ("TScrollingWinControl", Some("TWinControl")),
    ("TForm", Some("TScrollingWinControl")),
    ("TCustomLabel", Some("TGraphicControl")),
    ("TLabel", Some("TCustomLabel")),
    ("TCustomEdit", Some("TWinControl")),
    ("TEdit", Some("TCustomEdit")),
    ("TCustomMemo", Some("TCustomEdit")),
    ("TMemo", Some("TCustomMemo")),
    ("TCustomComboBox", Some("TWinControl")),
    ("TComboBox", Some("TCustomComboBox")),
    ("TButtonControl", Some("TWinControl")),
    ("TButton", Some("TButtonControl")),
    ("TCustomCheckBox", Some("TButtonControl")),
    ("TCheckBox", Some("TCustomCheckBox")),
    ("TRadioButton", Some("TButtonControl")),
    ("TCustomListBox", Some("TWinControl")),
    ("TListBox", Some("TCustomListBox")),
    ("TBevel", Some("TGraphicControl")),
    ("TCustomPanel", Some("TCustomControl")),
    ("TPanel", Some("TCustomPanel")),
    ("TCustomLinkLabel", Some("TWinControl")),
    ("TLinkLabel", Some("TCustomLinkLabel")),
    ("TPngImage", Some("TGraphic")),
    ("TNewStaticText", Some("TWinControl")),
    ("TNewCheckListBox", Some("TCustomListBox")),
    ("TNewProgressBar", Some("TWinControl")),
    ("TRichEditViewer", Some("TMemo")),
    ("TPasswordEdit", Some("TCustomEdit")),
    ("TCustomFolderTreeView", Some("TWinControl")),
    ("TFolderTreeView", Some("TCustomFolderTreeView")),
    ("TStartMenuFolderTreeView", Some("TCustomFolderTreeView")),
    ("TBitmapButton", Some("TButtonControl")),
    ("TBitmapImage", Some("TGraphicControl")),
    ("TNewEdit", Some("TEdit")),
    ("TNewPathEdit", Some("TNewEdit")),
    ("TNewMemo", Some("TMemo")),
    ("TNewComboBox", Some("TComboBox")),
    ("TNewListBox", Some("TListBox")),
    ("TNewButton", Some("TButton")),
    ("TNewCheckBox", Some("TCheckBox")),
    ("TNewRadioButton", Some("TRadioButton")),
    ("TNewLinkLabel", Some("TLinkLabel")),
    ("TNewNotebookPage", Some("TCustomControl")),
    ("TNewNotebook", Some("TWinControl")),
    ("TUIStateForm", Some("TForm")),
    ("TSetupForm", Some("TUIStateForm")),
    ("TWizardForm", Some("TSetupForm")),
    ("TUninstallProgressForm", Some("TSetupForm")),
    ("TWizardPage", Some("TComponent")),
    ("TInputQueryWizardPage", Some("TWizardPage")),
    ("TInputOptionWizardPage", Some("TWizardPage")),
    ("TInputDirWizardPage", Some("TWizardPage")),
    ("TInputFileWizardPage", Some("TWizardPage")),
    ("TOutputMsgWizardPage", Some("TWizardPage")),
    ("TOutputMsgMemoWizardPage", Some("TWizardPage")),
    ("TOutputProgressWizardPage", Some("TWizardPage")),
    (
        "TOutputMarqueeProgressWizardPage",
        Some("TOutputProgressWizardPage"),
    ),
    ("TDownloadWizardPage", Some("TOutputProgressWizardPage")),
    ("TExtractionWizardPage", Some("TOutputProgressWizardPage")),
];

/// The class with a name, as the declarations write it, and its parent.
pub fn find(name: &str) -> Option<(&'static str, Option<&'static str>)> {
    let mut classes = CLASSES.iter().copied();
    classes.find(|(class, _)| class.eq_ignore_ascii_case(name))
}

/// Whether a class is another one or lies below it.
pub fn is_below(class: &str, other: &str) -> bool {
    let mut current = find(class);
    while let Some((class, parent)) = current {
        if class.eq_ignore_ascii_case(other) {
            return true;
        }
        current = parent.and_then(find);
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn knows_parents() {
        assert!(is_below("TNewEdit", "tcontrol"));
        assert!(is_below("TControl", "TControl"));
        assert!(!is_below("TStringList", "TComponent"));
        assert!(!is_below("TUnknown", "TUnknown"));
    }

    #[cfg(feature = "compiler")]
    #[test]
    fn has_all_declared_classes() {
        let declared: Vec<_> = crate::inno_decls::classes().collect();
        assert_eq!(declared, CLASSES);
    }
}
