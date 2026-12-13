use crate::{app::Refresh, diff_search::FindInDiff, strings::tr};
use gpui_kit::{
    base::{TestSupportExt, tree_key_context},
    component::{
        ActiveTheme, Disableable, Sizable, WindowExt,
        button::{Button, ButtonVariants},
        dialog::{DialogAction, DialogClose, DialogFooter},
        h_flex,
        kbd::Kbd,
        v_flex,
    },
    prelude::FluentBuilder,
    *,
};
use std::{any::TypeId, collections::BTreeMap, rc::Rc};

gpui_kit::actions!(
    patchlook,
    [
        ShowShortcuts,
        PreviousChange,
        NextChange,
        PreviousChangedFile,
        NextChangedFile
    ]
);

pub type ShortcutOverrides = BTreeMap<String, String>;

const FILE_CONTEXT: &str = "Patchlook > (Diff || ChangedFiles)";

#[derive(Clone, Copy, PartialEq, Eq)]
enum Command {
    PreviousChange,
    NextChange,
    PreviousFile,
    NextFile,
    Find,
    Refresh,
}

impl Command {
    const ALL: [Self; 6] = [
        Self::PreviousChange,
        Self::NextChange,
        Self::PreviousFile,
        Self::NextFile,
        Self::Find,
        Self::Refresh,
    ];

    fn label(self) -> &'static str {
        match self {
            Self::PreviousChange => "previous_change",
            Self::NextChange => "next_change",
            Self::PreviousFile => "previous_changed_file",
            Self::NextFile => "next_changed_file",
            Self::Find => "find_in_diff",
            Self::Refresh => "refresh",
        }
    }

    fn default_key(self) -> &'static str {
        match self {
            Self::PreviousChange => "secondary-up",
            Self::NextChange => "secondary-down",
            Self::PreviousFile if cfg!(target_os = "macos") => "alt-cmd-left",
            Self::NextFile if cfg!(target_os = "macos") => "alt-cmd-right",
            Self::PreviousFile => "ctrl-shift-left",
            Self::NextFile => "ctrl-shift-right",
            Self::Find => "secondary-f",
            Self::Refresh => "secondary-r",
        }
    }

    fn key(self, overrides: &ShortcutOverrides) -> Keystroke {
        overrides
            .get(self.label())
            .and_then(|key| Keystroke::parse(key).ok())
            .filter(supported_key)
            .unwrap_or_else(|| {
                Keystroke::parse(self.default_key()).expect("valid default shortcut")
            })
    }

    fn binding(self, key: &str) -> KeyBinding {
        match self {
            Self::PreviousChange => KeyBinding::new(key, PreviousChange, Some("Diff")),
            Self::NextChange => KeyBinding::new(key, NextChange, Some("Diff")),
            Self::PreviousFile => KeyBinding::new(key, PreviousChangedFile, Some(FILE_CONTEXT)),
            Self::NextFile => KeyBinding::new(key, NextChangedFile, Some(FILE_CONTEXT)),
            Self::Find => KeyBinding::new(key, FindInDiff, None),
            Self::Refresh => KeyBinding::new(key, Refresh, None),
        }
    }

    fn conflicts_with(self, binding: &KeyBinding) -> bool {
        if managed(binding) {
            return false;
        }
        let Some(predicate) = binding.predicate() else {
            return true;
        };
        let scopes: &[&[&str]] = match self {
            Self::PreviousChange | Self::NextChange => {
                &[&["Patchlook", "Diff"], &["TextComparison", "Diff"]]
            }
            Self::PreviousFile | Self::NextFile => &[
                &["Patchlook", "Diff"],
                &["Patchlook", "ChangedFiles", tree_key_context()],
            ],
            Self::Find | Self::Refresh => return true,
        };
        scopes.iter().any(|scope| {
            let contexts = scope
                .iter()
                .map(|name| KeyContext::parse(name).unwrap())
                .collect::<Vec<_>>();
            predicate.depth_of(&contexts).is_some()
        })
    }
}

fn managed(binding: &KeyBinding) -> bool {
    [
        TypeId::of::<PreviousChange>(),
        TypeId::of::<NextChange>(),
        TypeId::of::<PreviousChangedFile>(),
        TypeId::of::<NextChangedFile>(),
        TypeId::of::<FindInDiff>(),
        TypeId::of::<Refresh>(),
    ]
    .contains(&binding.action().type_id())
}

// GPUI resolves these bindings in the focused app window's action tree.
pub fn install(overrides: &ShortcutOverrides, cx: &mut App) {
    let mut bindings = cx
        .key_bindings()
        .borrow()
        .bindings()
        .filter(|binding| !managed(binding))
        .cloned()
        .collect::<Vec<_>>();
    if Command::Refresh.key(overrides).unparse() != "f5" {
        bindings.push(KeyBinding::new("f5", Refresh, None));
    }
    bindings.extend(Command::ALL.map(|command| command.binding(&command.key(overrides).unparse())));
    cx.clear_key_bindings();
    cx.bind_keys(bindings);
}

fn supported_key(stroke: &Keystroke) -> bool {
    !stroke.key.is_empty()
        && !stroke.key.contains(char::is_whitespace)
        && (stroke.modifiers.control
            || stroke.modifiers.platform
            || stroke.modifiers.alt
            || stroke
                .key
                .strip_prefix('f')
                .and_then(|number| number.parse::<u8>().ok())
                .is_some_and(|number| (1..=24).contains(&number)))
}

struct Editor {
    overrides: ShortcutOverrides,
    recording: Option<Command>,
    error: Option<String>,
    focus: FocusHandle,
    _capture: Subscription,
}

impl Editor {
    fn new(overrides: ShortcutOverrides, cx: &mut Context<Self>) -> Self {
        let focus = cx.focus_handle();
        let capture_focus = focus.clone();
        let editor = cx.entity().downgrade();
        let capture = cx.intercept_keystrokes(move |event, window, cx| {
            if window.is_window_active() && capture_focus.is_focused(window) {
                let _ = editor.update(cx, |editor, cx| {
                    if let Some(command) = editor.recording {
                        editor.record(command, &event.keystroke, cx);
                        cx.stop_propagation();
                        cx.notify();
                    }
                });
            }
        });
        Self {
            overrides,
            recording: None,
            error: None,
            focus,
            _capture: capture,
        }
    }

    fn record(&mut self, command: Command, stroke: &Keystroke, cx: &App) {
        if stroke.key == "escape" && stroke.modifiers == Modifiers::none() {
            self.recording = None;
            self.error = None;
            return;
        }
        if !supported_key(stroke) {
            self.error = Some(tr("shortcut_requires_modifier").into());
            return;
        }
        let key = stroke.unparse();
        let used = Command::ALL
            .into_iter()
            .any(|other| other != command && other.key(&self.overrides).unparse() == key);
        if used
            || (command != Command::Refresh && key == "f5")
            || cx
                .key_bindings()
                .borrow()
                .all_bindings_for_input(std::slice::from_ref(stroke))
                .iter()
                .any(|binding| command.conflicts_with(binding))
        {
            self.error = Some(tr("shortcut_in_use").into());
            return;
        }
        if key == Keystroke::parse(command.default_key()).unwrap().unparse() {
            self.overrides.remove(command.label());
        } else {
            self.overrides.insert(command.label().into(), key);
        }
        self.recording = None;
        self.error = None;
    }
}

impl Render for Editor {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        v_flex()
            .gap_2()
            .track_focus(&self.focus)
            .children(Command::ALL.map(|command| {
                let recording = self.recording == Some(command);
                h_flex()
                    .justify_between()
                    .gap_3()
                    .child(tr(command.label()))
                    .child(
                        Button::new(SharedString::from(format!(
                            "edit-shortcut-{}",
                            command.label()
                        )))
                        .small()
                        .outline()
                        .min_w(px(144.))
                        .accessibility_label(tr(command.label()))
                        .when(recording, |button| button.label(tr("press_shortcut")))
                        .when(!recording, |button| {
                            button.child(Kbd::new(command.key(&self.overrides)).appearance(false))
                        })
                        .on_click(cx.listener(
                            move |editor, _, window, cx| {
                                editor.recording = Some(command);
                                editor.error = None;
                                window.focus(&editor.focus, cx);
                                cx.notify();
                            },
                        )),
                    )
            }))
            .when_some(self.error.clone(), |body, error| {
                body.child(
                    div()
                        .id("shortcut-error")
                        .test_support()
                        .role(accesskit::Role::Alert)
                        .aria_label(error.clone())
                        .text_sm()
                        .text_color(cx.theme().danger)
                        .child(error),
                )
            })
            .child(
                Button::new("reset-shortcuts")
                    .small()
                    .outline()
                    .label(tr("reset_shortcuts"))
                    .on_click(cx.listener(|editor, _, _, cx| {
                        editor.overrides.clear();
                        editor.recording = None;
                        editor.error = None;
                        cx.notify();
                    })),
            )
    }
}

pub fn show(
    overrides: ShortcutOverrides,
    save: impl Fn(ShortcutOverrides, &mut App) -> anyhow::Result<()> + 'static,
    window: &mut Window,
    cx: &mut App,
) {
    let editor = cx.new(|cx| Editor::new(overrides, cx));
    let save = Rc::new(save);
    window.open_dialog(cx, move |dialog, _, cx| {
        let edited = editor.clone();
        let save = save.clone();
        dialog
            .title(tr("keyboard_shortcuts"))
            .width(px(450.))
            .child(editor.clone())
            .footer(
                DialogFooter::new()
                    .child(
                        DialogClose::new().child(
                            Button::new("cancel-shortcuts")
                                .outline()
                                .label(tr("cancel")),
                        ),
                    )
                    .child(
                        DialogAction::new().child(
                            Button::new("save-shortcuts")
                                .primary()
                                .label(tr("save_shortcuts"))
                                .disabled(editor.read(cx).recording.is_some()),
                        ),
                    ),
            )
            .on_ok(move |_, _, cx| {
                let editor = edited.read(cx);
                if editor.recording.is_some() {
                    return false;
                }
                if let Err(error) = save(editor.overrides.clone(), cx) {
                    edited.update(cx, |editor, cx| {
                        editor.error = Some(format!("{}: {error:#}", tr("settings_failed")));
                        cx.notify();
                    });
                    return false;
                }
                true
            })
    });
}
