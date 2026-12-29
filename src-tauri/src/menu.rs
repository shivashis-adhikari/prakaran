use tauri::menu::{AboutMetadata, IsMenuItem, Menu, MenuItem, PredefinedMenuItem as Usual, Submenu};
use tauri::{AppHandle, Result, Wry};

const NE: [(&str, &str); 18] = [
    ("File", "फाइल"),
    ("Edit", "सम्पादन"),
    ("View", "दृश्य"),
    ("Go", "जानुहोस्"),
    ("Window", "विन्डो"),
    ("New Research", "नयाँ अनुसन्धान"),
    ("Check Draft…", "मस्यौदा जाँच…"),
    ("Settings…", "सेटिङ…"),
    ("Search…", "खोज…"),
    ("Find in Text", "पाठमा खोज"),
    ("Back", "पछाडि"),
    ("Forward", "अगाडि"),
    ("Research", "अनुसन्धान"),
    ("Decisions", "नजिर"),
    ("Laws", "कानून"),
    ("Drafts", "मस्यौदा"),
    ("Tools", "औजार"),
    ("Case Files", "मुद्दा फाइल"),
];

/// An item's id is the command it sends: see COMMANDS in src/app.tsx.
pub fn set(app: &AppHandle, nepali: bool) -> Result<()> {
    let t = |s: &'static str| if nepali { NE.iter().find(|w| w.0 == s).map_or(s, |w| w.1) } else { s };
    let item = |text, command: &str, keys| MenuItem::with_id(app, command, t(text), true, Some(keys));
    let menu = |text, items: &[&dyn IsMenuItem<Wry>]| Submenu::with_items(app, t(text), true, items);
    let line = Usual::separator(app)?;

    let bar = Menu::with_items(
        app,
        &[
            &Submenu::with_items(
                app,
                "Prakaran",
                true,
                &[
                    &Usual::about(app, None, Some(AboutMetadata::default()))?,
                    &line,
                    &item("Settings…", "settings", "Cmd+,")?,
                    &line,
                    &Usual::services(app, None)?,
                    &line,
                    &Usual::hide(app, None)?,
                    &Usual::hide_others(app, None)?,
                    &Usual::show_all(app, None)?,
                    &line,
                    &Usual::quit(app, None)?,
                ],
            )?,
            &menu(
                "File",
                &[
                    &item("New Research", "new", "Cmd+N")?,
                    &item("Check Draft…", "open-draft", "Cmd+O")?,
                    &item("Search…", "palette", "Cmd+K")?,
                    &line,
                    &Usual::close_window(app, None)?,
                ],
            )?,
            &menu(
                "Edit",
                &[
                    &Usual::undo(app, None)?,
                    &Usual::redo(app, None)?,
                    &line,
                    &Usual::cut(app, None)?,
                    &Usual::copy(app, None)?,
                    &Usual::paste(app, None)?,
                    &Usual::select_all(app, None)?,
                    &line,
                    &item("Find in Text", "find", "Cmd+F")?,
                ],
            )?,
            &menu("View", &[&Usual::fullscreen(app, None)?])?,
            &menu(
                "Go",
                &[
                    &item("Back", "back", "Cmd+[")?,
                    &item("Forward", "forward", "Cmd+]")?,
                    &line,
                    &item("Research", "research", "Cmd+1")?,
                    &item("Decisions", "decisions", "Cmd+2")?,
                    &item("Laws", "laws", "Cmd+3")?,
                    &item("Drafts", "drafts", "Cmd+4")?,
                    &item("Tools", "tools", "Cmd+5")?,
                    &item("Case Files", "matters", "Cmd+6")?,
                ],
            )?,
            &menu("Window", &[&Usual::minimize(app, None)?, &Usual::maximize(app, None)?])?,
        ],
    )?;
    app.set_menu(bar).map(|_| ())
}
