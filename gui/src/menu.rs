//! The Mac menu bar. Items leave their id here and wake the event loop, and
//! App::chosen turns it into the shortcut shown next to the item.
use muda::accelerator::{Accelerator, Code, Modifiers};
use muda::{Menu, MenuEvent, MenuItem, PredefinedMenuItem as Stock, Result, Submenu};
use std::sync::Mutex;
use winit::event_loop::EventLoopProxy;

static CHOSEN: Mutex<Vec<String>> = Mutex::new(vec![]);

pub fn wake(p: EventLoopProxy<()>) {
    MenuEvent::set_event_handler(Some(move |e: MenuEvent| {
        if let Ok(mut c) = CHOSEN.lock() {
            c.push(e.id.0);
        }
        let _ = p.send_event(());
    }));
}

/// The items chosen since the last call.
pub fn take() -> Vec<String> {
    CHOSEN.lock().map(|mut c| std::mem::take(&mut *c)).unwrap_or_default()
}

fn item(label: &str, id: &str) -> MenuItem {
    let cmd = Modifiers::SUPER;
    let (mods, code) = match id {
        "F1" => (None, Code::F1),
        "F2" => (None, Code::F2),
        "Up" => (Some(Modifiers::ALT), Code::ArrowUp),
        "Down" => (Some(Modifiers::ALT), Code::ArrowDown),
        "," => (Some(cmd), Code::Comma),
        "=" => (Some(cmd), Code::Equal),
        "-" => (Some(cmd), Code::Minus),
        "0" => (Some(cmd), Code::Digit0),
        c => {
            let upper = c.to_uppercase();
            let mods = if c == upper { cmd | Modifiers::SHIFT } else { cmd };
            (Some(mods), format!("Key{upper}").parse().unwrap_or(Code::Unidentified))
        }
    };
    MenuItem::with_id(id, label, true, Some(Accelerator::new(mods, code)))
}

/// Items by label and id; an empty label is a line.
fn fill(m: &Submenu, items: &[(&str, &str)]) -> Result<()> {
    for (label, id) in items {
        if label.is_empty() { m.append(&Stock::separator())? } else { m.append(&item(label, id))? }
    }
    Ok(())
}

/// Build the menus and put them up. They last as long as the result.
pub fn show() -> Result<Menu> {
    let app = Submenu::new("Guion", true);
    app.append(&Stock::about(Some("About Guion"), None))?;
    fill(&app, &[("", ""), ("Settings…", ","), ("Theme…", "t"), ("Font…", "T"), ("", "")])?;
    let services = Stock::services(None);
    let (hide, others, all) = (Stock::hide(Some("Hide Guion")), Stock::hide_others(None), Stock::show_all(None));
    app.append_items(&[&services, &Stock::separator(), &hide, &others, &all])?;
    fill(&app, &[("", ""), ("Quit Guion", "q")])?;

    let file = Submenu::new("File", true);
    fill(&file, &[("New", "n"), ("Open…", "o"), ("", ""), ("Close", "w"), ("Save", "s"), ("Save As…", "S"), ("", ""), ("Export PDF", "e")])?;

    let edit = Submenu::new("Edit", true);
    fill(&edit, &[
        ("Undo", "z"), ("Redo", "Z"), ("", ""),
        ("Cut", "x"), ("Copy", "c"), ("Paste", "v"), ("Select All", "a"), ("", ""),
        ("Find…", "f"), ("Find Next", "g"), ("Find Previous", "G"),
    ])?;

    let script = Submenu::new("Script", true);
    fill(&script, &[
        ("Outline…", "p"), ("Previous Scene", "Up"), ("Next Scene", "Down"), ("", ""),
        ("Re-wrap Speech", "r"), ("Lay Out Whole Script", "l"),
    ])?;

    let view = Submenu::new("View", true);
    fill(&view, &[("Bigger", "="), ("Smaller", "-"), ("Actual Size", "0"), ("", "")])?;
    view.append(&Stock::fullscreen(None))?;

    let window = Submenu::new("Window", true);
    window.append_items(&[&Stock::minimize(None), &Stock::maximize(None)])?;

    let help = Submenu::new("Help", true);
    fill(&help, &[("Keys", "F1"), ("Markup", "F2")])?;

    let menu = Menu::with_items(&[&app, &file, &edit, &script, &view, &window, &help])?;
    menu.init_for_nsapp();
    window.set_as_windows_menu_for_nsapp();
    help.set_as_help_menu_for_nsapp();
    Ok(menu)
}
