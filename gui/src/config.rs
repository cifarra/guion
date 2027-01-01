//! ~/.config/guion/config and themes. Same `key = value` format and color
//! names as Ghostty, so its themes work here unchanged.
use crate::file;
use crate::style::{chroma, is_dark, soften, Element, Style, Theme};
use std::path::{Path, PathBuf};

pub const TEMPLATE: &str = include_str!("../help/config");
const BUILT_IN: [(&str, &str); 6] = [
    ("mono", include_str!("../themes/mono")),
    ("paper", include_str!("../themes/paper")),
    ("amber", include_str!("../themes/amber")),
    ("green", include_str!("../themes/green")),
    ("night", include_str!("../themes/night")),
    ("day", include_str!("../themes/day")),
];

#[derive(Clone, PartialEq, Debug)]
pub struct Config {
    pub light: Theme,
    pub dark: Theme,
    pub light_name: String,
    pub dark_name: String,
    /// Follow the system instead of always using `dark`.
    pub auto: bool,
}

pub fn dir() -> Option<PathBuf> {
    std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| Some(PathBuf::from(std::env::var_os("HOME")?).join(".config")))
        .map(|p| p.join("guion"))
}

/// Folders searched for theme files, first match wins.
fn theme_dirs(dir: Option<&Path>) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = dir.iter().map(|d| d.join("themes")).collect();
    v.extend(dir.and_then(Path::parent).map(|d| d.join("ghostty/themes")));
    v.push("/Applications/Ghostty.app/Contents/Resources/ghostty/themes".into());
    v.push("/usr/share/ghostty/themes".into());
    v
}

/// Read everything. Problems keep the default and the first one is reported.
pub fn load(dir: Option<&Path>) -> (Config, Option<String>) {
    let mut errs: Vec<String> = vec![];
    let text = dir.map_or(String::new(), |d| {
        file::load(&d.join("config")).map(|l| l.text).unwrap_or_else(|e| {
            errs.push(format!("config: {e}"));
            String::new()
        })
    });
    let c = build(&text, dir, &mut errs);
    (c, errs.into_iter().next())
}

fn build(text: &str, dir: Option<&Path>, errs: &mut Vec<String>) -> Config {
    let mut theme = "mono".to_string();
    let mut own = vec![];
    for (n, k, v) in pairs(text) {
        match k {
            "theme" => theme = v.to_string(),
            _ if v.is_empty() => errs.push(format!("config line {n}: expected key = value")),
            _ => own.push((n, k, v)),
        }
    }

    let (mut light, mut dark) = (theme.as_str(), theme.as_str());
    let auto = theme.contains(':');
    if auto {
        (light, dark) = ("paper", "mono");
        for part in theme.split(',') {
            match part.split_once(':').map(|(k, v)| (k.trim(), v.trim())) {
                Some(("light", v)) => light = v,
                Some(("dark", v)) => dark = v,
                _ => errs.push("theme: expected light:name,dark:name".into()),
            }
        }
    }
    let mut make = |name: &str| {
        let text = find(name, dir).unwrap_or_else(|| {
            errs.push(format!("no theme called {name}"));
            BUILT_IN[0].1.to_string()
        });
        let mut all: Vec<_> = pairs(&text).collect();
        let from_theme = all.len();
        all.extend(own.iter().copied());
        // base colors first: the other shades are mixed from them
        let (mut bg, mut fg) = (0x111111, 0xb4b4b4);
        for (_, k, v) in &all {
            match (*k, color(v)) {
                ("background", Some(c)) => bg = c,
                ("foreground", Some(c)) => fg = c,
                _ => {}
            }
        }
        let mut t = Theme::new(bg, fg);
        let accents = accents(&all, bg, fg);
        if accents.iter().any(Option::is_some) {
            let on = all.iter().rev().find(|p| p.1 == "color").is_some_and(|p| p.2 == "on");
            t.color = Some(on);
            if on {
                t.tint(accents);
            }
        }
        for (i, &(n, k, v)) in all.iter().enumerate() {
            let place = if i < from_theme { format!("theme {name}") } else { "config".into() };
            match set(&mut t, k, v) {
                Some(Ok(())) => {}
                Some(Err(e)) => errs.push(format!("{place} line {n}: {e}")),
                // themes for a terminal have settings we don't need
                None if i < from_theme => {}
                None => errs.push(format!("{place} line {n}: unknown setting {k}")),
            }
        }
        t
    };
    let (light_name, dark_name) = (light.to_string(), dark.to_string());
    let dark = make(dark);
    let light = if auto { make(light) } else { dark.clone() };
    Config { light, dark, light_name, dark_name, auto }
}

/// The theme's four accents: its own, or else from its terminal palette.
fn accents(all: &[(usize, &str, &str)], bg: u32, fg: u32) -> [Option<u32>; 4] {
    let get = |key: &str| all.iter().rev().find(|p| p.1 == key).and_then(|p| color(p.2));
    let palette = |n: usize| {
        let mut slots = all.iter().rev().filter(|p| p.1 == "palette").filter_map(|p| p.2.split_once('='));
        slots.find(|s| s.0.trim().parse() == Ok(n)).and_then(|s| color(s.1.trim()))
    };
    // yellow, blue, magenta, cyan
    [("accent-1", 3), ("accent-2", 4), ("accent-3", 5), ("accent-4", 6)].map(|(key, n)| {
        get(key).or_else(|| {
            let normal = palette(n)?;
            // bright colors suit a dark page, but some themes keep greys there
            let bright = palette(n + 8).filter(|b| is_dark(bg) && chroma(*b) * 2 > chroma(normal));
            Some(soften(bright.unwrap_or(normal), bg, fg))
        })
    })
}

/// The settings as they would be with another theme on the `light` or dark
/// side, and color turned on or off. Without `auto` there is only one side.
pub fn preview(dir: Option<&Path>, now: &Config, name: &str, light: bool, color: Option<bool>) -> Config {
    let text = dir.and_then(|d| file::load(&d.join("config")).ok()).map_or(String::new(), |l| l.text);
    let mut text = with_line(&text, "theme", name);
    if let Some(on) = color {
        text = with_line(&text, "color", on_off(on));
    }
    let c = build(&text, dir, &mut vec![]);
    let mut new = now.clone();
    if light || !now.auto {
        (new.light, new.light_name) = (c.light, name.to_string());
    }
    if !light || !now.auto {
        (new.dark, new.dark_name) = (c.dark, name.to_string());
    }
    new
}

/// The settings as they would be with another font.
pub fn preview_font(now: &Config, name: &str) -> Config {
    let mut new = now.clone();
    (new.light.font, new.dark.font) = (name.to_string(), name.to_string());
    new
}

/// Write the themes of `c` into the config file, leaving the rest alone.
pub fn keep_theme(c: &Config) -> std::io::Result<()> {
    keep("theme", &if c.auto { format!("light:{},dark:{}", c.light_name, c.dark_name) } else { c.dark_name.clone() })
}
pub fn keep_color(on: bool) -> std::io::Result<()> {
    keep("color", on_off(on))
}
fn on_off(on: bool) -> &'static str {
    if on { "on" } else { "off" }
}
pub fn keep_font(name: &str) -> std::io::Result<()> {
    keep("font", name)
}
fn keep(key: &str, value: &str) -> std::io::Result<()> {
    let path = ensure()?;
    let old = file::load(&path)?;
    file::save(&path, &with_line(&old.text, key, value), old.crlf).map(|_| ())
}

/// Replace the line that sets `key`, or add one.
fn with_line(text: &str, key: &str, value: &str) -> String {
    let new = format!("{key} = {value}");
    let same = |k: &str| k == key || (key == "font" && k == "font-family");
    let at = pairs(text).filter(|p| same(p.1)).last().map(|p| p.0 - 1);
    let mut lines: Vec<&str> = text.lines().collect();
    match at {
        Some(i) => lines[i] = &new,
        None => lines.push(&new),
    }
    lines.join("\n") + "\n"
}

/// Numbered key = value lines. A line without `=` has an empty value.
fn pairs(text: &str) -> impl Iterator<Item = (usize, &str, &str)> {
    text.lines().enumerate().filter_map(|(i, l)| {
        let l = l.trim();
        if l.is_empty() || l.starts_with('#') {
            return None;
        }
        let (k, v) = l.split_once('=').unwrap_or((l, ""));
        Some((i + 1, k.trim(), v.trim().trim_matches('"')))
    })
}

fn color(s: &str) -> Option<u32> {
    let h = s.strip_prefix('#').unwrap_or(s);
    if !h.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let n = u32::from_str_radix(h, 16).ok()?;
    match h.len() {
        6 => Some(n),
        3 => Some((((n >> 8) * 0x11) << 16) | ((((n >> 4) & 15) * 0x11) << 8) | ((n & 15) * 0x11)),
        _ => None,
    }
}

/// None: no such key.
fn set(t: &mut Theme, k: &str, v: &str) -> Option<Result<(), String>> {
    let number = |to: &mut f32, lo: f32, hi: f32| match v.parse::<f32>() {
        Ok(x) if (lo..=hi).contains(&x) => {
            *to = x;
            Ok(())
        }
        _ => Err(format!("{k} must be {lo} to {hi}")),
    };
    match k {
        "font" | "font-family" => {
            t.font = v.to_string();
            return Some(Ok(()));
        }
        "color" | "cursor-blink" => {
            if !["on", "off"].contains(&v) {
                return Some(Err(format!("{k} must be on or off")));
            }
            if k == "cursor-blink" {
                t.blink = v == "on";
            }
            return Some(Ok(()));
        }
        "font-size" => return Some(number(&mut t.size, 6.0, 72.0)),
        "line-height" => return Some(number(&mut t.line, 1.0, 3.0)),
        // Ghostty can point at the text's own colors; our defaults already fit
        _ if v.starts_with("cell-") => return Some(Ok(())),
        _ => {}
    }
    let c = color(v);
    match k {
        "background" | "foreground" | "accent-1" | "accent-2" | "accent-3" | "accent-4" => {}
        "cursor-color" => t.cursor = c.unwrap_or(t.cursor),
        "selection-background" => t.select = c.unwrap_or(t.select),
        "selection-foreground" => t.select_text = c.or(t.select_text),
        _ => return Some(element(t.of_mut(Element::named(k)?), v)),
    }
    Some(c.map(|_| ()).ok_or_else(|| format!("unknown color {v}")))
}

fn element(st: &mut Style, v: &str) -> Result<(), String> {
    let mut new = *st;
    for word in v.split_whitespace() {
        match word {
            "bold" => new.bold = true,
            "italic" => new.italic = true,
            "underline" => new.under = true,
            "plain" => (new.bold, new.italic, new.under) = (false, false, false),
            _ => new.fg = color(word).ok_or_else(|| format!("unknown color {v}"))?,
        }
    }
    *st = new;
    Ok(())
}

fn find(name: &str, dir: Option<&Path>) -> Option<String> {
    if name.is_empty() || name.contains('/') || name.starts_with('.') {
        return None;
    }
    let own = |d: &PathBuf| file::load(&d.join(name)).ok().filter(|l| l.stamp.is_some()).map(|l| l.text);
    let dirs = theme_dirs(dir);
    let mine = if dir.is_some() { dirs.first().and_then(own) } else { None };
    mine.or_else(|| BUILT_IN.iter().find(|b| b.0 == name).map(|b| b.1.to_string()))
        .or_else(|| dirs.iter().find_map(own))
}

pub fn theme_names() -> Vec<String> {
    let mut v: Vec<String> = BUILT_IN.iter().map(|b| b.0.to_string()).collect();
    for d in theme_dirs(dir().as_deref()) {
        let names = std::fs::read_dir(d).into_iter().flatten().flatten();
        let mut names: Vec<_> = names.filter_map(|e| e.file_name().into_string().ok()).collect();
        names.retain(|n| !n.starts_with('.') && !v.contains(n));
        names.sort();
        v.append(&mut names);
    }
    v
}

/// The setting a line is about, even if it is commented out.
fn about(line: &str) -> Option<&str> {
    let k = line.trim_start_matches(['#', ' ', '\t']).split_once('=')?.0.trim();
    (!k.is_empty() && !k.contains(' ')).then_some(if k == "font-family" { "font" } else { k })
}

/// Add the settings of the template that `text` does not mention. What is
/// there already stays as it is.
pub fn fill(text: &str) -> String {
    let mut lines: Vec<&str> = text.lines().collect();
    for part in TEMPLATE.trim_end().split("\n\n") {
        let find = |lines: &[&str], k| lines.iter().rposition(|l| about(l) == Some(k));
        let all: Vec<_> = part.lines().filter_map(|l| Some((about(l)?, l))).collect();
        let last = all.iter().filter_map(|(k, _)| find(&lines, k)).max();
        let Some(mut at) = last else {
            if !all.is_empty() {
                lines.push("");
                lines.extend(part.lines());
            }
            continue;
        };
        for (k, l) in all {
            // the colors are only examples
            if find(&lines, k).is_none() && Element::named(k).is_none() {
                at += 1;
                lines.insert(at, l);
            }
        }
    }
    lines.join("\n").trim_start().to_string() + "\n"
}

/// The config file for reading and editing, with no setting left out.
pub fn complete() -> std::io::Result<PathBuf> {
    let path = ensure()?;
    // a file we cannot change can still be shown
    if let Ok(old) = file::load(&path) {
        let new = fill(&old.text);
        if new.trim() != old.text.trim() {
            let _ = file::save(&path, &new, old.crlf);
        }
    }
    Ok(path)
}

/// The config file, created with every setting explained if it is missing.
pub fn ensure() -> std::io::Result<PathBuf> {
    let dir = dir().ok_or_else(|| std::io::Error::other("no home folder"))?;
    std::fs::create_dir_all(dir.join("themes"))?;
    let path = dir.join("config");
    if !path.exists() {
        file::save(&path, TEMPLATE, false)?;
    }
    Ok(path)
}
