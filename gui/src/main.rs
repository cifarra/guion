#![forbid(unsafe_code)]
#[cfg(target_os = "macos")]
mod menu;

use guion::config::{self, Config};
use guion::editor::{sp, Editor, WIDTH};
use guion::file::{self, Stamp};
use guion::font::{Fonts, Library};
use guion::script;
use guion::pdf;
use guion::style::{is_dark, Theme as Colors};
use guion::text::{pos, Buffer, Pos, Syntax};
use guion::view::{Bar, View};
use std::io::Write;
use std::num::NonZeroU32;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::{Duration, Instant};
use winit::application::ApplicationHandler;
use winit::dpi::{LogicalSize, PhysicalPosition, PhysicalSize};
use winit::event::{ElementState, Ime, MouseButton, MouseScrollDelta, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::keyboard::{Key, ModifiersState, NamedKey};
use winit::window::{CursorIcon, Theme, Window, WindowId};

const MAC: bool = cfg!(target_os = "macos");
const RECOVER: Duration = Duration::from_secs(3);

type Surface = softbuffer::Surface<Rc<Window>, Rc<Window>>;

#[derive(Clone)]
enum Then {
    Stay,
    Quit,
    New,
    Export,
    Open(PathBuf),
}

/// What a file window was opened for.
enum Want {
    Open,
    Save(Then),
    Pdf,
}

enum Prompt {
    #[cfg_attr(not(target_os = "macos"), allow(dead_code))]
    Panel(Want), // the system's file window is up
    Open(String),
    SaveAs(String, Then),
    Replace(PathBuf, Then), // overwrite an existing or changed file?
    Pdf(PathBuf),           // overwrite a PDF from elsewhere?
    Unsaved(Then),
    Find(String, Pos),
    Pick(Box<Picker>),
    Jump(Box<Outline>),
}

/// Choosing a theme or font: what was typed, and the settings to go back to.
struct Picker {
    font: bool,
    typed: String,
    all: Vec<String>,
    hits: Vec<usize>,
    at: usize,
    before: Config,
    color: Option<bool>, // if Tab changed it
}

/// The headings, filtered by what was typed, with one marked.
struct Outline {
    typed: String,
    all: Vec<(usize, usize, String)>, // line, depth, text
    hits: Vec<usize>,
    at: usize,
    list: Buffer,
    view: View,
}

impl Outline {
    /// Show the headings that match, and mark the closest to `want`.
    fn filter(&mut self, want: usize) {
        let typed = self.typed.to_lowercase();
        self.hits = (0..self.all.len()).filter(|&i| self.all[i].2.to_lowercase().contains(&typed)).collect();
        self.at = self.hits.iter().rposition(|&i| i <= want).unwrap_or(0);
        let row = |&i: &usize| {
            let (_, depth, text) = &self.all[i];
            let line = sp(2 * (*depth).min(8)) + text;
            let cut: String = line.chars().take(WIDTH - 1).collect();
            let more = if cut.len() < line.len() { "…" } else { "" };
            format!("{:WIDTH$}", cut + more)
        };
        self.list = Buffer::new(&self.hits.iter().map(row).collect::<Vec<_>>().join("\n"));
        self.list.syntax = Syntax::Outline;
        self.view.reset();
        self.mark(self.at);
    }
    fn mark(&mut self, at: usize) {
        self.at = at;
        if !self.hits.is_empty() {
            self.list.anchor = Some(pos(0, at));
            self.list.cur = pos(WIDTH, at);
        }
        self.view.update(&self.list);
        self.view.follow(pos(0, at));
    }
    /// The line in the script that the marked heading is on.
    fn line(&self) -> Option<usize> {
        self.hits.get(self.at).map(|&i| self.all[i].0)
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Sheet {
    Keys,
    Markup, // Fountain or Markdown
}

/// The cursor's blink. It rests, lit, after a while without input, so that an
/// idle window costs nothing.
struct Blink {
    lit: bool,
    next: Option<Instant>,
    until: Instant,
}

impl Blink {
    const HALF: Duration = Duration::from_millis(530);
    const REST: Duration = Duration::from_secs(10);

    fn start(&mut self, now: Instant, on: bool) {
        *self = Blink { lit: true, next: on.then(|| now + Self::HALF), until: now + Self::REST };
    }

    /// Whether it changed.
    fn tick(&mut self, now: Instant) -> bool {
        if self.next.is_none_or(|t| t > now) {
            return false;
        }
        self.lit = !self.lit;
        self.next = (!self.lit || now < self.until).then(|| now + Self::HALF);
        true
    }
}

struct App {
    #[cfg(target_os = "macos")]
    menu: Option<muda::Menu>,
    win: Option<(Rc<Window>, Surface)>,
    ed: Editor,
    view: View,
    path: Option<PathBuf>,
    crlf: bool,
    stamp: Stamp,
    help: Option<(Sheet, Buffer, View)>,
    prompt: Option<Prompt>,
    msg: String,
    found: String,
    preedit: String,
    mods: ModifiersState,
    mouse: PhysicalPosition<f64>,
    drag: bool,
    clicks: (u32, Instant, Pos),
    zoom: f32,
    config: Config,
    trouble: Option<String>,
    look: Colors,
    fonts: Rc<Fonts>,
    font: String, // what was asked for, found or not
    library: Option<Library>,
    clip: Option<arboard::Clipboard>,
    recover_at: Option<Instant>,
    focused: bool,
    blink: Blink,
    recovered_rev: u64,
    #[cfg_attr(not(target_os = "macos"), allow(dead_code))]
    panels: bool,    // ask for files in the system's own windows
    sandboxed: bool, // may only touch files picked there
    quit: bool,
}

fn main() {
    let mut args = std::env::args_os().skip(1);
    let arg = args.next();
    match arg.as_ref().and_then(|a| a.to_str()) {
        Some("--version" | "-V") => return println!("guion {}", env!("CARGO_PKG_VERSION")),
        Some("--help" | "-h") => return println!("usage: guion [file]\n       guion --pdf file [to.pdf]\n       guion --list-themes"),
        Some("--pdf") => std::process::exit(match export(args.next(), args.next()) {
            Ok(()) => 0,
            Err(e) => {
                eprintln!("guion: {e}");
                1
            }
        }),
        Some("--list-themes") => {
            // fails when piped into something like head, which is fine
            let _ = writeln!(std::io::stdout(), "{}", config::theme_names().join("\n"));
            return;
        }
        _ => {}
    }
    let mut app = App::new();
    app.configure();
    let trouble = app.msg.clone();
    match arg {
        Some(a) => {
            let p = file::resolve(&a.to_string_lossy(), &base(None));
            app.open(&p);
            if app.path.is_none() {
                eprintln!("guion: {}", app.msg);
                std::process::exit(1);
            }
        }
        None => app.new_script(),
    }
    if app.msg.is_empty() {
        app.msg = trouble;
    }
    let mut b = EventLoop::<()>::with_user_event();
    #[cfg(target_os = "macos")]
    {
        // the stock menu's Quit would skip the unsaved-changes question
        use winit::platform::macos::EventLoopBuilderExtMacOS;
        b.with_default_menu(false);
    }
    let run = b.build().and_then(|l| {
        #[cfg(target_os = "macos")]
        {
            menu::wake(l.create_proxy());
            let p = l.create_proxy();
            guion_mac::listen(move || {
                let _ = p.send_event(());
            });
            (app.panels, app.sandboxed) = (true, guion_mac::sandboxed());
        }
        l.run_app(&mut app)
    });
    if let Err(e) = run {
        app.write_recovery();
        eprintln!("guion: {e}");
        std::process::exit(1);
    }
}

/// `guion --pdf`: like the shortcut, but without a window.
fn export(from: Option<std::ffi::OsString>, to: Option<std::ffi::OsString>) -> std::io::Result<()> {
    let from = from.ok_or_else(|| std::io::Error::other("which file?"))?;
    let from = file::resolve(&from.to_string_lossy(), &base(None));
    if file::stamp(&from).is_none() {
        return Err(std::io::Error::other(format!("no file {}", from.display())));
    }
    let to = to.map_or_else(|| from.with_extension("pdf"), |t| base(None).join(t));
    if to == from || !ours(&to) {
        return Err(std::io::Error::other(format!("{} is not from Guion, not replacing it", name(&to))));
    }
    let (bytes, _, missing) = pdf::pdf(&script::parse(Buffer::new(&file::load(&from)?.text).lines()));
    file::replace(&to, &bytes)?;
    if missing > 0 {
        eprintln!("guion: {missing} letters not in the font");
    }
    Ok(())
}

/// Nothing there yet, or a PDF made here.
fn ours(p: &Path) -> bool {
    file::stamp(p).is_none() || std::fs::read(p).is_ok_and(|b| pdf::is_ours(&b))
}

/// Folder that typed paths are relative to.
fn base(path: Option<&Path>) -> PathBuf {
    let home = || std::env::var_os("HOME").map_or(PathBuf::from("/"), PathBuf::from);
    path.and_then(Path::parent)
        .map(Path::to_path_buf)
        .or_else(|| std::env::current_dir().ok().filter(|d| d != Path::new("/")))
        .unwrap_or_else(home)
}

impl App {
    fn new() -> Self {
        let (config, _) = config::load(None);
        let fonts = Rc::new(Fonts::built_in());
        App {
            #[cfg(target_os = "macos")]
            menu: None,
            win: None,
            ed: Editor::new(""),
            view: View::new(fonts.clone(), config.dark.clone()),
            path: None,
            crlf: false,
            stamp: None,
            help: None,
            prompt: None,
            msg: String::new(),
            found: String::new(),
            preedit: String::new(),
            mods: ModifiersState::empty(),
            mouse: PhysicalPosition::new(0.0, 0.0),
            drag: false,
            clicks: (0, Instant::now(), Pos::default()),
            zoom: 1.0,
            look: config.dark.clone(),
            font: config.dark.font.clone(),
            config,
            trouble: None,
            fonts,
            library: None,
            clip: None,
            recover_at: None,
            focused: false,
            blink: Blink { lit: true, next: None, until: Instant::now() },
            recovered_rev: 0,
            panels: false,
            sandboxed: false,
            quit: false,
        }
    }

    // files

    fn set(&mut self, text: &str, path: Option<PathBuf>, crlf: bool, stamp: Stamp) {
        self.ed = Editor::new(text);
        self.ed.buf.syntax = path.as_deref().map(file::syntax).unwrap_or_default();
        (self.path, self.crlf, self.stamp) = (path, crlf, stamp);
        self.view.reset();
        self.recover_at = None;
        self.recovered_rev = 0;
        self.msg.clear();
        // unsaved work from a crash comes back as one undoable change
        let kept = self.recovery().and_then(|r| std::fs::read_to_string(r).ok());
        if let Some(kept) = kept.filter(|k| k.trim_end() != text.trim_end()) {
            let (a, b) = (Pos::default(), self.ed.buf.end());
            self.ed.buf.begin(false);
            self.ed.buf.replace(a, b, &kept);
            self.ed.buf.finish();
            self.recovered_rev = self.ed.buf.rev;
            self.msg = "recovered unsaved changes, undo to discard".into();
        }
        self.title();
    }
    fn new_script(&mut self) {
        self.set("", None, false, None);
    }
    fn open(&mut self, p: &Path) {
        match file::load(p) {
            Ok(l) => self.set(&l.text, Some(p.to_path_buf()), l.crlf, l.stamp),
            Err(e) => {
                self.msg = format!("{}: {e}", name(p));
                self.recovered_rev = u64::MAX; // still editing: back up again
            }
        }
    }
    fn save(&mut self, then: Then) {
        match self.path.clone() {
            None => self.ask(Want::Save(then)),
            Some(p) if file::stamp(&p) != self.stamp => self.prompt = Some(Prompt::Replace(p, then)),
            Some(p) => self.write(p, then),
        }
    }
    /// Ask for a file, in the system's window if there is one.
    fn ask(&mut self, want: Want) {
        #[cfg(target_os = "macos")]
        if self.panels {
            let folder = self.path.as_deref().and_then(Path::parent);
            let md = self.ed.buf.syntax == Syntax::Markdown;
            let first = if md { "md" } else { "fountain" };
            let mut file = self.path.clone().unwrap_or_else(|| Path::new("Untitled").with_extension(first));
            let up = match want {
                Want::Open => guion_mac::open(folder),
                Want::Save(_) => {
                    let own = file.extension().map(|e| e.to_string_lossy().into_owned());
                    let own = own.as_deref().unwrap_or(first);
                    guion_mac::save(folder, &name(&file), &[own, "fountain", "md", "markdown", "txt"])
                }
                Want::Pdf => {
                    file.set_extension("pdf");
                    guion_mac::save(folder, &name(&file), &["pdf"])
                }
            };
            if up {
                self.prompt = Some(Prompt::Panel(want));
                return;
            }
        }
        self.prompt = match want {
            Want::Open => Some(Prompt::Open(String::new())),
            Want::Save(then) => Some(Prompt::SaveAs(String::new(), then)),
            Want::Pdf => None,
        };
    }
    /// The file window closed. It has already asked about overwriting.
    #[cfg_attr(not(target_os = "macos"), allow(dead_code))]
    fn picked(&mut self, file: Option<PathBuf>) {
        let (Some(Prompt::Panel(want)), Some(p)) = (self.prompt.take(), file) else { return };
        match want {
            Want::Open => self.leave(Then::Open(p)),
            Want::Save(then) => self.write(p, then),
            Want::Pdf => self.write_pdf(&p),
        }
    }
    fn write(&mut self, p: PathBuf, then: Then) {
        match file::save(&p, &self.ed.buf.text(), self.crlf) {
            Ok(stamp) => {
                self.drop_recovery();
                self.stamp = stamp;
                self.ed.buf.syntax = file::syntax(&p);
                self.path = Some(p);
                self.ed.buf.mark_saved();
                self.msg = "saved".into();
                self.title();
                self.then(then);
            }
            Err(e) => self.msg = format!("not saved: {e}"),
        }
    }
    /// Do `then`, asking first if there is unsaved work.
    fn leave(&mut self, then: Then) {
        if self.ed.buf.dirty() {
            self.prompt = Some(Prompt::Unsaved(then));
        } else {
            self.then(then);
        }
    }
    fn then(&mut self, then: Then) {
        match then {
            Then::Stay => {}
            Then::Quit => self.quit = true,
            Then::New => self.new_script(),
            Then::Export => self.export(),
            Then::Open(p) => self.open(&p),
        }
    }
    /// Make a PDF next to the script, asking first if another one is there.
    fn export(&mut self) {
        if self.sandboxed {
            return self.ask(Want::Pdf);
        }
        let Some(p) = &self.path else { return self.save(Then::Export) };
        let to = p.with_extension("pdf");
        if to == *p {
            self.msg = "the script itself is called .pdf".into();
        } else if ours(&to) {
            self.write_pdf(&to);
        } else {
            self.prompt = Some(Prompt::Pdf(to));
        }
    }
    fn write_pdf(&mut self, to: &Path) {
        let (bytes, n, missing) = pdf::pdf(&script::parse(self.ed.buf.lines()));
        if let Err(e) = file::replace(to, &bytes) {
            self.msg = format!("no PDF: {e}");
            return;
        }
        self.msg = format!("{}, {n} page{}", name(to), if n == 1 { "" } else { "s" });
        if missing > 0 {
            self.msg += &format!(", {missing} letters not in the font");
        }
        self.show(to, false);
    }
    /// Open a file in the system's app for it, or in the text editor.
    fn show(&mut self, p: &Path, as_text: bool) {
        if cfg!(test) {
            return;
        }
        #[cfg(target_os = "macos")]
        if !guion_mac::show(p, as_text) {
            self.msg = format!("cannot open {}", name(p));
        }
        #[cfg(not(target_os = "macos"))]
        match std::process::Command::new("xdg-open").arg(p).spawn() {
            Ok(mut child) => drop(std::thread::spawn(move || child.wait())),
            Err(e) => self.msg = format!("cannot open {}{}: {e}", name(p), if as_text { " as text" } else { "" }),
        }
    }
    fn recovery(&self) -> Option<PathBuf> {
        file::recovery(self.path.as_deref())
    }
    fn drop_recovery(&mut self) {
        if let Some(r) = self.recovery() {
            let _ = std::fs::remove_file(r);
        }
        self.recover_at = None;
        self.recovered_rev = self.ed.buf.rev;
    }
    fn write_recovery(&mut self) {
        self.recover_at = None;
        if !self.ed.buf.dirty() {
            return self.drop_recovery();
        }
        self.recovered_rev = self.ed.buf.rev;
        if let Some(r) = self.recovery() {
            if let Err(e) = file::write_recovery(&r, &self.ed.buf.text()) {
                self.msg = format!("no crash backup: {e}");
            }
        }
    }

    fn title(&self) {
        if let Some((w, _)) = &self.win {
            w.set_title(&self.path.as_deref().map_or("untitled".into(), name));
        }
    }

    // looks

    /// Read the settings again and apply what changed.
    fn configure(&mut self) {
        if matches!(self.prompt, Some(Prompt::Pick(_))) {
            return;
        }
        let (new, trouble) = config::load(config::dir().as_deref());
        if new != self.config {
            self.config = new;
            self.dress();
        }
        if trouble != self.trouble {
            self.msg = trouble.clone().unwrap_or_default();
            self.trouble = trouble;
        }
    }
    fn light(&self) -> bool {
        self.config.auto && self.win.as_ref().and_then(|(w, _)| w.theme()) == Some(Theme::Light)
    }
    fn library(&mut self) -> &mut Library {
        self.library.get_or_insert_default()
    }
    fn pick(&mut self, font: bool) {
        self.help = None;
        let all = if font { self.library().monospaced() } else { config::theme_names() };
        let now = match (font, self.light()) {
            (true, _) => &self.look.font,
            (_, true) => &self.config.light_name,
            _ => &self.config.dark_name,
        };
        let at = all.iter().position(|n| n.eq_ignore_ascii_case(now)).unwrap_or(0);
        let hits = (0..all.len()).collect();
        let before = self.config.clone();
        self.prompt = Some(Prompt::Pick(Box::new(Picker { font, typed: String::new(), all, hits, at, before, color: None })));
    }
    fn picker_key(&mut self, mut p: Box<Picker>, key: &Key, text: Option<&str>) {
        let n = p.hits.len();
        match key {
            Key::Named(NamedKey::Enter) => {
                if n == 0 {
                    return;
                }
                let kept = match p.color {
                    _ if p.font => config::keep_font(&p.all[p.hits[p.at]]),
                    Some(on) => config::keep_theme(&self.config).and_then(|_| config::keep_color(on)),
                    None => config::keep_theme(&self.config),
                };
                match kept {
                    Ok(()) => self.configure(),
                    Err(e) => self.msg = format!("not kept: {e}"),
                }
                return;
            }
            Key::Named(NamedKey::Tab) if !p.font => p.color = Some(!p.color.or(self.look.color).unwrap_or(false)),
            Key::Named(NamedKey::ArrowDown) if n > 0 => p.at = (p.at + 1) % n,
            Key::Named(NamedKey::ArrowUp) if n > 0 => p.at = (p.at + n - 1) % n,
            _ => {
                if *key == Key::Named(NamedKey::Backspace) {
                    p.typed.pop();
                } else if let Some(t) = text {
                    p.typed.extend(t.chars().filter(|c| !c.is_control()));
                }
                let want = p.typed.to_lowercase();
                let was = p.hits.get(p.at).copied();
                p.hits = (0..p.all.len()).filter(|&i| p.all[i].to_lowercase().contains(&want)).collect();
                p.at = p.hits.iter().position(|&i| Some(i) == was).unwrap_or(0);
            }
        }
        if let Some(&i) = p.hits.get(p.at) {
            self.config = if p.font {
                config::preview_font(&self.config, &p.all[i])
            } else {
                config::preview(config::dir().as_deref(), &self.config, &p.all[i], self.light(), p.color)
            };
            self.dress();
        } else {
            self.config = p.before.clone();
            self.dress();
        }
        self.prompt = Some(Prompt::Pick(p));
    }
    fn outline(&mut self) {
        self.help = None;
        let all = self.ed.outline();
        let Some(here) = all.iter().rposition(|h| h.0 <= self.ed.buf.cur.y).or((!all.is_empty()).then_some(0)) else {
            let md = self.ed.buf.syntax == Syntax::Markdown;
            self.msg = if md { "no headings yet" } else { "no scenes or sections yet" }.into();
            return;
        };
        let (list, view) = (Buffer::new(""), self.view.like());
        let mut o = Outline { typed: String::new(), all, hits: vec![], at: 0, list, view };
        o.filter(here);
        self.prompt = Some(Prompt::Jump(Box::new(o)));
    }
    fn outline_key(&mut self, mut o: Box<Outline>, key: &Key, text: Option<&str>) {
        let (n, page) = (o.hits.len(), o.view.page_rows());
        match key {
            Key::Named(NamedKey::Enter) => {
                if let Some(y) = o.line() {
                    return self.jump(y);
                }
            }
            Key::Named(NamedKey::ArrowDown) if n > 0 => o.mark((o.at + 1) % n),
            Key::Named(NamedKey::ArrowUp) if n > 0 => o.mark((o.at + n - 1) % n),
            Key::Named(NamedKey::PageDown) if n > 0 => o.mark((o.at + page).min(n - 1)),
            Key::Named(NamedKey::PageUp) if n > 0 => o.mark(o.at.saturating_sub(page)),
            _ => {
                let was = o.typed.clone();
                if *key == Key::Named(NamedKey::Backspace) {
                    o.typed.pop();
                } else if let Some(t) = text {
                    o.typed.extend(t.chars().filter(|c| !c.is_control()));
                }
                if o.typed != was {
                    let want = o.hits.get(o.at).copied().unwrap_or(0);
                    o.filter(want);
                }
            }
        }
        self.prompt = Some(Prompt::Jump(o));
    }
    /// Go to a heading and show what follows it.
    fn jump(&mut self, y: usize) {
        self.prompt = None;
        self.go(pos(0, y), false);
        self.view.forget_column();
        self.view.scroll = f32::MAX;
        self.view.update(&self.ed.buf);
        self.view.follow(self.ed.buf.cur);
    }
    fn cancel_prompt(&mut self) {
        if let Some(Prompt::Pick(p)) = self.prompt.take() {
            self.config = p.before;
            self.dress();
        }
    }
    fn colors(&self) -> Colors {
        if self.light() { self.config.light.clone() } else { self.config.dark.clone() }
    }
    fn dress(&mut self) {
        if let Some((w, _)) = &self.win {
            let dark = is_dark(self.config.dark.bg);
            let fixed = if dark { Theme::Dark } else { Theme::Light };
            w.set_theme((!self.config.auto).then_some(fixed));
        }
        self.recolor();
    }
    fn recolor(&mut self) {
        self.look = self.colors();
        if self.look.font != self.font {
            self.font = self.look.font.clone();
            let name = self.font.clone();
            self.fonts = Rc::new(self.library().load(&name).unwrap_or_else(|e| {
                self.msg = e;
                Fonts::built_in()
            }));
        }
        self.view.dress(self.fonts.clone(), self.look.clone());
        if let Some((_, _, v)) = &mut self.help {
            v.dress(self.fonts.clone(), self.look.clone());
        }
        if let Some(Prompt::Jump(o)) = &mut self.prompt {
            o.view.dress(self.fonts.clone(), self.look.clone());
        }
        self.resized();
    }
    /// Open the config file in the system's text editor.
    fn settings(&mut self) {
        match config::complete() {
            Ok(p) => self.show(&p, true),
            Err(e) => self.msg = format!("settings: {e}"),
        }
    }

    // drawing

    fn px(&self, w: &Window) -> f32 {
        self.look.size * self.zoom * w.scale_factor() as f32
    }

    fn draw(&mut self) {
        let Some((win, _)) = &self.win else { return };
        let (win, size) = (win.clone(), win.inner_size());
        let (Some(w), Some(h)) = (NonZeroU32::new(size.width), NonZeroU32::new(size.height)) else { return };
        let (pw, ph, px) = (size.width as usize, size.height as usize, self.px(&win));

        let (page, pages) = {
            self.view.update(&self.ed.buf);
            self.view.pages(self.ed.buf.cur)
        };
        let file = self.path.as_deref().map_or("untitled".into(), name);
        let star = if self.ed.buf.dirty() { " +" } else { "" };
        let (left, prompt) = match &self.prompt {
            Some(Prompt::Panel(_)) => (self.msg.clone(), false),
            Some(Prompt::Open(s)) => (format!("open: {s}"), true),
            Some(Prompt::SaveAs(s, _)) => (format!("save as: {s}"), true),
            Some(Prompt::Find(s, _)) => (format!("find: {s}"), true),
            Some(Prompt::Replace(p, _)) if self.path.as_ref() == Some(p) => {
                ("changed on disk. overwrite? y/n ".into(), true)
            }
            Some(Prompt::Replace(p, _)) => (format!("{} exists. overwrite? y/n ", name(p)), true),
            Some(Prompt::Pdf(p)) => (format!("{} is not from Guion. overwrite? y/n ", name(p)), true),
            Some(Prompt::Unsaved(_)) => ("unsaved changes: s save, d discard, esc cancel ".into(), true),
            Some(Prompt::Pick(p)) => (format!("{}: {}", if p.font { "font" } else { "theme" }, p.typed), true),
            Some(Prompt::Jump(o)) => (format!("go to: {}", o.typed), true),
            None if self.msg.is_empty() => (file + star, false),
            None => (self.msg.clone(), false),
        };
        let right = match &self.prompt {
            Some(Prompt::Pick(p)) => match p.hits.get(p.at) {
                Some(&i) => {
                    let which = format!("{}  {}/{}", p.all[i], p.at + 1, p.hits.len());
                    let tab = match (self.look.color, p.color) {
                        _ if p.font => "",
                        (None, Some(true)) => "   no colors",
                        (Some(true), _) => "   Tab: mono",
                        _ => "   Tab: color",
                    };
                    let fits = left.chars().count() + which.chars().count() + tab.len() + 2 <= WIDTH;
                    if fits { which + tab } else { which }
                }
                None => "no match".into(),
            },
            Some(Prompt::Jump(o)) if o.hits.is_empty() => "no match".into(),
            Some(Prompt::Jump(o)) => format!("{}/{}", o.at + 1, o.hits.len()),
            Some(_) => String::new(),
            None => format!("F1 help   {page}/{pages}"),
        };
        let bar = Bar { left: &left, right: &right, prompt, lit: self.blink.lit };

        let Some((_, surface)) = &mut self.win else { return };
        if surface.resize(w, h).is_err() {
            return;
        }
        let Ok(mut out) = surface.buffer_mut() else { return };
        match (&mut self.help, &mut self.prompt) {
            (Some((_, buf, view)), _) => {
                view.resize(pw, ph, px, self.look.line);
                view.paint(&mut out, buf, false, "", &bar);
            }
            (_, Some(Prompt::Jump(o))) => {
                o.view.resize(pw, ph, px, self.look.line);
                o.view.paint(&mut out, &o.list, false, "", &bar);
            }
            _ => {
                self.view.paint(&mut out, &self.ed.buf, !prompt, &self.preedit, &bar);
                let (x, y) = self.view.caret(self.ed.buf.cur);
                let (cw, ch) = (self.view.cw as u32, self.view.ch as u32);
                win.set_ime_cursor_area(PhysicalPosition::new(x, y), PhysicalSize::new(cw, ch));
            }
        }
        win.pre_present_notify();
        let _ = out.present();
    }

    fn resized(&mut self) {
        let Some((win, _)) = &self.win else { return };
        let (win, size) = (win.clone(), win.inner_size());
        self.view.resize(size.width as usize, size.height as usize, self.px(&win), self.look.line);
        self.view.update(&self.ed.buf);
        self.view.follow(self.ed.buf.cur);
    }

    // input

    fn toggle_help(&mut self, sheet: Sheet) {
        if self.help.as_ref().is_some_and(|h| h.0 == sheet) {
            self.help = None;
            return;
        }
        let md = sheet == Sheet::Markup && self.ed.buf.syntax == Syntax::Markdown;
        let text = match sheet {
            Sheet::Markup if md => include_str!("../help/markdown.md").into(),
            Sheet::Keys => include_str!("../help/keys.md").replace("MOD", if MAC { "Cmd" } else { "Ctrl" }),
            Sheet::Markup => {
                let t = include_str!("../../micro/help/fountain.md");
                let body = t.split_once('\n').map_or(t, |(_, b)| b);
                format!("# Fountain{}(F2 or Esc closes, F1 keys)\n{body}", sp(14))
            }
        };
        let mut text = Buffer::new(&text);
        if md {
            text.syntax = Syntax::Markdown;
        }
        self.help = Some((sheet, text, self.view.like()));
    }

    fn copy(&mut self) -> bool {
        let Some((a, b)) = self.ed.buf.selection() else { return false };
        let text = self.ed.buf.slice(a, b);
        match self.clipboard().and_then(|c| c.set_text(text)) {
            Ok(()) => true,
            Err(e) => {
                self.msg = format!("copy failed: {e}");
                false
            }
        }
    }
    fn clipboard(&mut self) -> Result<&mut arboard::Clipboard, arboard::Error> {
        if self.clip.is_none() {
            self.clip = Some(arboard::Clipboard::new()?);
        }
        self.clip.as_mut().ok_or(arboard::Error::ClipboardNotSupported)
    }
    fn paste(&mut self) {
        let Ok(text) = self.clipboard().and_then(|c| c.get_text()) else { return };
        match &mut self.prompt {
            Some(Prompt::Open(s) | Prompt::SaveAs(s, _) | Prompt::Find(s, _)) => {
                s.extend(text.lines().next().unwrap_or("").chars().filter(|c| !c.is_control()));
                self.find_typed();
            }
            Some(_) => {}
            None => self.ed.paste(&text),
        }
    }

    fn find_typed(&mut self) {
        if let Some(Prompt::Find(s, from)) = &self.prompt {
            let (s, from) = (s.clone(), *from);
            self.select(&s, from, false);
        }
    }
    fn select(&mut self, what: &str, from: Pos, back: bool) {
        if let Some((a, b)) = self.ed.buf.find(what, from, back) {
            self.ed.buf.anchor = Some(a);
            self.ed.buf.cur = b;
            self.msg.clear();
        } else {
            self.ed.buf.go(from);
            if !what.is_empty() {
                self.msg = format!("not found: {what}");
            }
        }
    }
    fn find_next(&mut self, back: bool) {
        let what = match &self.prompt {
            Some(Prompt::Find(s, _)) => s.clone(),
            _ => self.found.clone(),
        };
        let cur = self.ed.buf.cur;
        let from = self.ed.buf.selection().map_or(cur, |(a, b)| if back { a } else { b });
        self.select(&what, from, back);
        self.found = what;
    }

    /// Keys while a prompt is open.
    fn prompt_key(&mut self, key: &Key, text: Option<&str>) {
        let shift = self.mods.shift_key();
        if *key == Key::Named(NamedKey::Escape) {
            return self.cancel_prompt();
        }
        let Some(mut p) = self.prompt.take() else { return };
        if let Prompt::Pick(p) = p {
            return self.picker_key(p, key, text);
        }
        if let Prompt::Jump(o) = p {
            return self.outline_key(o, key, text);
        }
        let dir = base(self.path.as_deref());
        match &mut p {
            Prompt::Unsaved(then) => {
                let then = then.clone();
                match text.map(str::to_lowercase).as_deref() {
                    Some("s") => self.save(then),
                    Some("d") => {
                        self.drop_recovery();
                        self.then(then);
                    }
                    _ => self.prompt = Some(p),
                }
                return;
            }
            Prompt::Pick(_) | Prompt::Jump(_) | Prompt::Panel(_) => return, // handled above
            Prompt::Replace(path, then) => {
                match text.map(str::to_lowercase).as_deref() {
                    Some("y") => self.write(path.clone(), then.clone()),
                    Some("n") => {}
                    _ => self.prompt = Some(p),
                }
                return;
            }
            Prompt::Pdf(to) => {
                match text.map(str::to_lowercase).as_deref() {
                    Some("y") => self.write_pdf(&to.clone()),
                    Some("n") => {}
                    _ => self.prompt = Some(p),
                }
                return;
            }
            Prompt::Open(s) | Prompt::SaveAs(s, _) if *key == Key::Named(NamedKey::Tab) => {
                if let Some(full) = file::complete(s, &dir) {
                    *s = full;
                }
            }
            Prompt::Open(s) if *key == Key::Named(NamedKey::Enter) => {
                if !s.trim().is_empty() {
                    let to = file::resolve(s, &dir);
                    self.leave(Then::Open(to));
                }
                return;
            }
            Prompt::SaveAs(s, then) if *key == Key::Named(NamedKey::Enter) => {
                if !s.trim().is_empty() {
                    let to = file::resolve(s, &dir);
                    if file::stamp(&to).is_some() {
                        self.prompt = Some(Prompt::Replace(to, then.clone()));
                    } else {
                        self.write(to, then.clone());
                    }
                }
                return;
            }
            Prompt::Find(..) if *key == Key::Named(NamedKey::Enter) => {
                self.prompt = Some(p);
                return self.find_next(shift);
            }
            Prompt::Open(s) | Prompt::SaveAs(s, _) | Prompt::Find(s, _) => {
                if *key == Key::Named(NamedKey::Backspace) {
                    s.pop();
                } else if let Some(t) = text {
                    s.extend(t.chars().filter(|c| !c.is_control()));
                }
            }
        }
        if let Prompt::Find(s, _) = &p {
            self.found = s.clone();
        }
        self.prompt = Some(p);
        self.find_typed();
    }

    fn shortcut(&mut self, c: &str, shift: bool) {
        // these work anywhere
        match c {
            "+" | "=" => return self.zoom_by(1.1),
            "-" | "_" => return self.zoom_by(1.0 / 1.1),
            "0" => return self.zoom_by(0.0),
            "v" => return self.paste(),
            "," => return self.settings(),
            "p" if matches!(self.prompt, Some(Prompt::Jump(_))) => return self.cancel_prompt(),
            "g" => return self.find_next(shift),
            _ => {}
        }
        if self.prompt.is_some() {
            return;
        }
        match c {
            "s" if shift => self.ask(Want::Save(Then::Stay)),
            "s" => self.save(Then::Stay),
            "o" => self.ask(Want::Open),
            "t" => self.pick(shift),
            "p" => self.outline(),
            "n" => self.leave(Then::New),
            "q" | "w" => self.leave(Then::Quit),
            "f" => {
                self.help = None;
                let from = self.ed.buf.selection().map_or(self.ed.buf.cur, |s| s.0);
                self.prompt = Some(Prompt::Find(String::new(), from));
            }
            _ if self.help.is_some() => {}
            "z" if shift => drop(self.ed.buf.redo()),
            "z" => drop(self.ed.buf.undo()),
            "y" => drop(self.ed.buf.redo()),
            "c" => drop(self.copy()),
            "x" => {
                if self.copy() {
                    self.ed.delete(false);
                }
            }
            "a" => {
                self.ed.buf.anchor = Some(Pos::default());
                self.ed.buf.cur = self.ed.buf.end();
            }
            "r" | "l" | "e" if self.ed.buf.syntax == Syntax::Markdown => self.msg = "only for scripts".into(),
            "r" => self.ed.reflow(),
            "l" => self.ed.format(),
            "e" => self.export(),
            _ => {}
        }
    }
    fn zoom_by(&mut self, k: f32) {
        self.zoom = if k == 0.0 { 1.0 } else { (self.zoom * k).clamp(0.5, 4.0) };
        self.resized();
    }

    fn go(&mut self, p: Pos, shift: bool) {
        let b = &mut self.ed.buf;
        b.seal();
        if shift {
            b.anchor = b.anchor.or(Some(b.cur));
            b.cur = p;
        } else {
            b.go(p);
        }
    }

    fn key(&mut self, key: &Key, typed: Option<&str>) {
        if matches!(self.prompt, Some(Prompt::Panel(_))) {
            return;
        }
        let m = self.mods;
        let (shift, alt) = (m.shift_key(), m.alt_key());
        let main = if MAC { m.super_key() } else { m.control_key() };
        let word = if MAC { alt } else { main };
        let was = self.ed.buf.rev;
        self.msg.clear();

        match key {
            Key::Named(NamedKey::F1) => return self.toggle_help(Sheet::Keys),
            Key::Named(NamedKey::F2) => return self.toggle_help(Sheet::Markup),
            Key::Named(NamedKey::F3) => {
                self.find_next(shift);
                return self.view.follow(self.ed.buf.cur);
            }
            Key::Character(c) if main && (MAC || !alt) => {
                let (cur, was) = (self.ed.buf.cur, self.ed.buf.rev);
                self.shortcut(&c.to_lowercase(), shift);
                self.view.forget_column();
                if (self.ed.buf.cur, self.ed.buf.rev) != (cur, was) {
                    self.view.update(&self.ed.buf);
                    self.view.follow(self.ed.buf.cur);
                }
                return;
            }
            _ => {}
        }
        // Ctrl on a Mac and Super on Linux never type
        let text = typed.filter(|_| !m.super_key() && (!m.control_key() || alt));
        if self.prompt.is_some() {
            self.prompt_key(key, text);
            self.view.update(&self.ed.buf);
            return self.view.follow(self.ed.buf.cur);
        }
        if let Some((_, buf, view)) = &mut self.help {
            let page = view.page_rows() as f32;
            let by = match key {
                Key::Named(NamedKey::Escape) => {
                    self.help = None;
                    return;
                }
                Key::Named(NamedKey::ArrowUp) => -1.0,
                Key::Named(NamedKey::ArrowDown) => 1.0,
                Key::Named(NamedKey::PageUp) => -page,
                Key::Named(NamedKey::PageDown | NamedKey::Space) => page,
                _ => 0.0,
            };
            view.scroll += by * view.ch as f32;
            return view.update(buf);
        }

        self.view.update(&self.ed.buf);
        let b = &self.ed.buf;
        let cur = b.cur;
        if let Key::Named(k) = key {
            let page = self.view.page_rows() as isize;
            let up_down = |v: &mut View, by| Some(v.vertical(cur, by));
            let sel = b.selection().filter(|_| !shift);
            let to = match k {
                NamedKey::ArrowUp | NamedKey::ArrowDown if alt => self.ed.scene(*k == NamedKey::ArrowUp),
                NamedKey::ArrowUp if main => Some(Pos::default()),
                NamedKey::ArrowDown if main => Some(b.end()),
                NamedKey::ArrowUp => up_down(&mut self.view, -1),
                NamedKey::ArrowDown => up_down(&mut self.view, 1),
                NamedKey::PageUp => up_down(&mut self.view, -page),
                NamedKey::PageDown => up_down(&mut self.view, page),
                NamedKey::Home if main => Some(Pos::default()),
                NamedKey::End if main => Some(b.end()),
                NamedKey::Home => Some(self.view.row_ends(cur).0),
                NamedKey::End => Some(self.view.row_ends(cur).1),
                NamedKey::ArrowLeft if MAC && main => Some(self.view.row_ends(cur).0),
                NamedKey::ArrowRight if MAC && main => Some(self.view.row_ends(cur).1),
                NamedKey::ArrowLeft if word => Some(b.word_left(cur)),
                NamedKey::ArrowRight if word => Some(b.word_right(cur)),
                NamedKey::ArrowLeft => Some(sel.map_or_else(|| b.left(cur), |s| s.0)),
                NamedKey::ArrowRight => Some(sel.map_or_else(|| b.right(cur), |s| s.1)),
                _ => None,
            };
            if let Some(p) = to {
                self.go(p, shift);
                if !matches!(k, NamedKey::ArrowUp | NamedKey::ArrowDown | NamedKey::PageUp | NamedKey::PageDown) {
                    self.view.forget_column();
                }
                return self.view.follow(p);
            }
        }
        match key {
            Key::Named(NamedKey::Enter) if shift || alt => self.ed.soft_break(),
            Key::Named(NamedKey::Enter) => self.ed.enter(),
            Key::Named(NamedKey::Tab) if shift => self.ed.back_tab(),
            Key::Named(NamedKey::Tab) => self.ed.tab(),
            Key::Named(NamedKey::Backspace) => self.ed.backspace(word),
            Key::Named(NamedKey::Delete) => self.ed.delete(word),
            Key::Named(NamedKey::Escape) => self.ed.buf.anchor = None,
            _ => {
                if let Some(t) = text.filter(|t| !t.chars().any(char::is_control)) {
                    self.ed.type_text(t);
                }
            }
        }
        if self.ed.buf.rev != was || self.ed.buf.cur != cur {
            self.view.forget_column();
            self.view.update(&self.ed.buf);
            self.view.follow(self.ed.buf.cur);
        }
    }

    /// Do what a menu item says by pressing its keys: a letter with Cmd, a
    /// capital with Shift-Cmd, or the name of another key.
    #[cfg_attr(not(target_os = "macos"), allow(dead_code))]
    fn chosen(&mut self, id: &str) {
        #[cfg(target_os = "macos")]
        if matches!(self.prompt, Some(Prompt::Panel(_))) {
            return guion_mac::edit(id);
        }
        let main = if MAC { ModifiersState::SUPER } else { ModifiersState::CONTROL };
        let (mods, key) = match id {
            "F1" => (ModifiersState::empty(), Key::Named(NamedKey::F1)),
            "F2" => (ModifiersState::empty(), Key::Named(NamedKey::F2)),
            "Up" => (ModifiersState::ALT, Key::Named(NamedKey::ArrowUp)),
            "Down" => (ModifiersState::ALT, Key::Named(NamedKey::ArrowDown)),
            c => {
                let shift = c.chars().any(char::is_uppercase);
                let mods = if shift { main | ModifiersState::SHIFT } else { main };
                (mods, Key::Character(c.to_lowercase().into()))
            }
        };
        let held = std::mem::replace(&mut self.mods, mods);
        self.key(&key, None);
        self.mods = held;
    }

    /// A file dropped on the window or opened from the Finder.
    fn visit(&mut self, p: PathBuf) {
        self.cancel_prompt();
        self.help = None;
        if self.path.as_ref() != Some(&p) {
            self.leave(Then::Open(p));
        }
    }

    /// Keys typed after a menu shortcut can arrive before its wake-up call, so
    /// every event looks here first.
    fn menu_first(&mut self) {
        #[cfg(target_os = "macos")]
        {
            for id in menu::take() {
                self.chosen(&id);
            }
            if let Some(file) = guion_mac::picked() {
                self.picked(file);
            }
            if !matches!(self.prompt, Some(Prompt::Panel(_))) {
                if let Some(p) = guion_mac::opened().pop() {
                    self.visit(p);
                }
            }
        }
    }

    fn press(&mut self) {
        if self.help.is_some() || matches!(self.prompt, Some(Prompt::Unsaved(_) | Prompt::Replace(..) | Prompt::Panel(_))) {
            return;
        }
        if let Some(Prompt::Jump(o)) = &mut self.prompt {
            let row = o.view.hit(self.mouse.x, self.mouse.y).y;
            let top = o.view.caret(pos(0, row)).1 as f64;
            if row < o.hits.len() && (top..top + o.view.ch as f64).contains(&self.mouse.y) {
                o.mark(row);
                if let Some(y) = o.line() {
                    self.jump(y);
                }
            }
            return;
        }
        self.cancel_prompt();
        self.msg.clear();
        self.view.update(&self.ed.buf);
        let p = self.view.hit(self.mouse.x, self.mouse.y);
        let (n, when, at) = self.clicks;
        let n = if when.elapsed() < Duration::from_millis(400) && at == p { n % 3 + 1 } else { 1 };
        self.clicks = (n, Instant::now(), p);
        self.view.forget_column();
        self.go(p, self.mods.shift_key());
        self.drag = n == 1;
        let b = &mut self.ed.buf;
        if n > 1 {
            let (a, z) = if n == 2 { b.word_at(p) } else { (Pos { x: 0, ..p }, b.clamp(Pos { x: usize::MAX, ..p })) };
            b.anchor = Some(a);
            b.cur = z;
        }
    }
}

fn name(p: &Path) -> String {
    p.file_name().unwrap_or(p.as_os_str()).to_string_lossy().into_owned()
}

impl App {
    /// After any event: quit, plan the next crash backup, draw.
    fn settle(&mut self, el: &ActiveEventLoop, redraw: bool) {
        if self.quit {
            return el.exit();
        }
        if self.ed.buf.rev != self.recovered_rev && self.recover_at.is_none() {
            self.recover_at = Some(Instant::now() + RECOVER);
        }
        if let (true, Some((w, _))) = (redraw, &self.win) {
            w.request_redraw();
            // steady while typing or moving
            self.blink.start(Instant::now(), self.focused && self.look.blink && self.help.is_none());
        }
    }
}

impl ApplicationHandler for App {
    fn user_event(&mut self, el: &ActiveEventLoop, _: ()) {
        self.menu_first();
        self.settle(el, true);
    }

    fn resumed(&mut self, el: &ActiveEventLoop) {
        if self.win.is_some() {
            return;
        }
        #[cfg(target_os = "macos")]
        match menu::show() {
            Ok(m) => self.menu = Some(m),
            Err(e) => eprintln!("guion: no menu: {e}"),
        }
        let px = self.look.size;
        let cell = (self.fonts.width(px) as f64, (px * self.look.line) as f64);
        let size = LogicalSize::new(cell.0 * (WIDTH + 14) as f64, cell.1 * 34.0);
        let attrs = Window::default_attributes()
            .with_title("guion")
            .with_inner_size(size)
            .with_min_inner_size(LogicalSize::new(240.0, 160.0));
        #[cfg(target_os = "macos")]
        let attrs = {
            use winit::platform::macos::WindowAttributesExtMacOS;
            attrs
                .with_titlebar_transparent(true)
                .with_title_hidden(true)
                .with_fullsize_content_view(true)
        };
        #[cfg(target_os = "linux")]
        let attrs = {
            use winit::platform::wayland::WindowAttributesExtWayland;
            attrs.with_name("guion", "guion")
        };
        let made = (|| -> Result<_, Box<dyn std::error::Error>> {
            let w = Rc::new(el.create_window(attrs)?);
            let ctx = softbuffer::Context::new(w.clone())?;
            let s = softbuffer::Surface::new(&ctx, w.clone())?;
            Ok((w, s))
        })();
        match made {
            Ok((w, s)) => {
                w.set_ime_allowed(true);
                w.set_cursor(CursorIcon::Text);
                self.win = Some((w.clone(), s));
                self.title();
                self.dress();
                w.request_redraw();
            }
            Err(e) => {
                eprintln!("guion: cannot open a window: {e}");
                self.quit = true;
                el.exit();
            }
        }
    }

    fn window_event(&mut self, el: &ActiveEventLoop, _: WindowId, ev: WindowEvent) {
        self.menu_first();
        let mut redraw = true;
        let busy = matches!(self.prompt, Some(Prompt::Panel(_)));
        match ev {
            WindowEvent::CloseRequested | WindowEvent::DroppedFile(_) | WindowEvent::Ime(_) if busy => {}
            WindowEvent::RedrawRequested => {
                self.draw();
                redraw = false;
            }
            WindowEvent::CloseRequested => self.leave(Then::Quit),
            WindowEvent::Resized(_) | WindowEvent::ScaleFactorChanged { .. } => self.resized(),
            WindowEvent::ModifiersChanged(m) => {
                self.mods = m.state();
                redraw = false;
            }
            WindowEvent::KeyboardInput { event, .. } if event.state == ElementState::Pressed => {
                self.key(&event.logical_key, event.text.as_deref())
            }
            WindowEvent::Ime(Ime::Preedit(s, _)) => self.preedit = s,
            WindowEvent::Ime(Ime::Commit(s)) => {
                self.preedit.clear();
                if self.prompt.is_some() {
                    self.prompt_key(&Key::Unidentified(winit::keyboard::NativeKey::Unidentified), Some(&s));
                } else if self.help.is_none() {
                    self.ed.type_text(&s);
                }
                self.view.forget_column();
                self.view.update(&self.ed.buf);
                self.view.follow(self.ed.buf.cur);
            }
            WindowEvent::Focused(on) => {
                self.focused = on;
                if on {
                    self.configure();
                }
            }
            WindowEvent::ThemeChanged(_) => self.recolor(),
            WindowEvent::DroppedFile(p) => self.visit(p),
            WindowEvent::MouseWheel { delta, .. } => {
                let (view, buf) = match (&mut self.help, &mut self.prompt) {
                    (Some((_, b, v)), _) => (v, &*b),
                    (_, Some(Prompt::Jump(o))) => (&mut o.view, &o.list),
                    _ => (&mut self.view, &self.ed.buf),
                };
                view.scroll -= match delta {
                    MouseScrollDelta::LineDelta(_, y) => y * 3.0 * view.ch as f32,
                    MouseScrollDelta::PixelDelta(p) => p.y as f32,
                };
                view.update(buf);
            }
            WindowEvent::CursorMoved { position, .. } => {
                self.mouse = position;
                redraw = self.drag;
                if self.drag {
                    let p = self.view.hit(position.x, position.y);
                    self.go(p, true);
                    self.view.follow(p);
                }
            }
            WindowEvent::MouseInput { state, button: MouseButton::Left, .. } => match state {
                ElementState::Pressed => self.press(),
                ElementState::Released => self.drag = false,
            },
            _ => redraw = false,
        }
        self.settle(el, redraw);
    }

    fn about_to_wait(&mut self, el: &ActiveEventLoop) {
        if self.recover_at.is_some_and(|t| t <= Instant::now()) {
            self.write_recovery();
        }
        if let (true, Some((w, _))) = (self.blink.tick(Instant::now()), &self.win) {
            w.request_redraw();
        }
        let next = self.recover_at.into_iter().chain(self.blink.next).min();
        el.set_control_flow(next.map_or(ControlFlow::Wait, ControlFlow::WaitUntil));
    }

    /// Also reached when the system ends the app, e.g. on logout.
    fn exiting(&mut self, _: &ActiveEventLoop) {
        if !self.quit {
            self.write_recovery();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn the_cursor_blinks_then_rests() {
        let t = Instant::now();
        let mut b = Blink { lit: true, next: None, until: t };
        assert!(!b.tick(t + Blink::REST) && b.lit); // off: never changes
        b.start(t, true);
        assert!(!b.tick(t) && b.lit);
        let (mut now, mut changes) = (t, 0);
        while let Some(n) = b.next {
            now = n;
            assert!(b.tick(now));
            changes += 1;
            assert_eq!(b.lit, changes % 2 == 0);
        }
        assert!(b.lit && now >= t + Blink::REST && now < t + Blink::REST + Blink::HALF * 2);
        b.start(now, true);
        b.tick(now + Blink::HALF);
        b.start(now + Blink::HALF, false); // a key or losing focus lights it
        assert!(b.lit && b.next.is_none());
    }

    impl App {
        fn named(&mut self, k: NamedKey) {
            self.key(&Key::Named(k), None);
        }
        fn text(&mut self, s: &str) {
            for c in s.chars() {
                let c = c.to_string();
                self.key(&Key::Character(c.as_str().into()), Some(&c));
            }
        }
        fn cmd(&mut self, c: &str, shift: bool) {
            let main = if MAC { ModifiersState::SUPER } else { ModifiersState::CONTROL };
            self.mods = main | if shift { ModifiersState::SHIFT } else { ModifiersState::empty() };
            self.key(&Key::Character(c.into()), Some(c));
            self.mods = ModifiersState::empty();
        }
        fn view_bg(&self) -> u32 {
            self.colors().bg
        }
        fn body(&self) -> String {
            self.ed.buf.text()
        }
    }

    /// One test, because HOME is shared by the whole process.
    #[test]
    fn a_working_day() {
        use NamedKey::*;
        let d = std::env::temp_dir().join(format!("guion-app-{}", std::process::id()));
        fs::create_dir_all(&d).unwrap();
        std::env::set_var("HOME", &d);
        std::env::remove_var("XDG_STATE_HOME");
        std::env::remove_var("XDG_CONFIG_HOME");
        let mut a = App::new();
        a.view.resize(900, 700, 16.0, 1.5);
        a.new_script();

        // write, undo, save under a new name
        a.text("int. a - day");
        a.named(Enter);
        a.text("Rain falls. Rain stops.");
        assert_eq!(a.body(), "INT. A - DAY\n\nRain falls. Rain stops.");
        a.cmd("z", false);
        assert_eq!(a.body(), "INT. A - DAY\n\nRain falls. Rain ");
        a.cmd("z", true);
        a.cmd("s", false);
        assert!(matches!(a.prompt, Some(Prompt::SaveAs(..))));
        a.text("~/one");
        a.named(Enter);
        let one = d.join("one.fountain");
        assert_eq!(fs::read_to_string(&one).unwrap(), "INT. A - DAY\n\nRain falls. Rain stops.\n");
        assert!(!a.ed.buf.dirty());

        // find, find next, replace the match by typing
        a.cmd("f", false);
        a.text("rain");
        a.named(Enter);
        a.named(Escape);
        a.text("Snow");
        assert_eq!(a.body(), "INT. A - DAY\n\nRain falls. Snow stops.");

        // quitting asks; escape cancels; the crash backup is on disk
        a.cmd("q", false);
        assert!(!a.quit && matches!(a.prompt, Some(Prompt::Unsaved(_))));
        a.text("x"); // not an answer
        assert!(a.prompt.is_some());
        a.named(Escape);
        assert!(!a.quit && a.prompt.is_none());
        a.write_recovery();
        let mut b = App::new();
        b.view.resize(900, 700, 16.0, 1.5);
        b.open(&one);
        assert!(b.msg.contains("recovered") && b.ed.buf.dirty());
        assert_eq!(b.body(), a.body());
        b.cmd("z", false);
        assert_eq!(b.body(), "INT. A - DAY\n\nRain falls. Rain stops.\n");
        b.write_recovery(); // clean again, so the backup goes
        assert!(!b.recovery().unwrap().exists());

        // a PDF beside the script; one from elsewhere is not lost silently
        let pdf = d.join("one.pdf");
        fs::write(&pdf, "%PDF someone else's").unwrap();
        a.cmd("e", false);
        assert!(matches!(a.prompt, Some(Prompt::Pdf(_))));
        a.text("n");
        assert_eq!(fs::read(&pdf).unwrap(), b"%PDF someone else's");
        a.cmd("e", false);
        a.text("y");
        assert_eq!(a.msg, "one.pdf, 1 page");
        assert!(guion::pdf::is_ours(&fs::read(&pdf).unwrap()));
        a.cmd("e", false);
        assert!(a.prompt.is_none());
        fs::remove_file(&pdf).unwrap();
        assert!(a.ed.buf.dirty()); // exporting does not save
        let mut c = App::new(); // no name yet: save first
        c.view.resize(900, 700, 16.0, 1.5);
        c.new_script();
        c.text("Rain.");
        c.cmd("e", false);
        c.text("~/two");
        c.named(Enter);
        assert!(d.join("two.fountain").exists() && d.join("two.pdf").exists());
        c.ed.buf.syntax = Syntax::Markdown;
        c.cmd("e", false);
        assert_eq!(c.msg, "only for scripts");

        // the system's file window: what was picked is used as is
        let three = d.join("three.md");
        let mut p = App::new();
        p.view.resize(900, 700, 16.0, 1.5);
        p.new_script();
        p.text("Rain.");
        p.prompt = Some(Prompt::Panel(Want::Save(Then::New)));
        p.text("typed behind it");
        p.cmd("q", false);
        assert_eq!(p.body(), "Rain.");
        p.picked(None); // cancelled
        assert!(p.prompt.is_none() && !three.exists() && !p.quit);
        p.prompt = Some(Prompt::Panel(Want::Save(Then::Stay)));
        p.picked(Some(three.clone()));
        assert_eq!(fs::read_to_string(&three).unwrap(), "Rain.\n");
        assert_eq!(p.ed.buf.syntax, Syntax::Markdown);
        p.text("More.");
        p.prompt = Some(Prompt::Panel(Want::Open));
        p.picked(Some(one.clone()));
        assert!(matches!(p.prompt, Some(Prompt::Unsaved(_))));
        p.text("d");
        assert_eq!(p.path.as_ref(), Some(&one));
        p.prompt = Some(Prompt::Panel(Want::Pdf));
        p.picked(Some(d.join("elsewhere.pdf")));
        assert!(guion::pdf::is_ours(&fs::read(d.join("elsewhere.pdf")).unwrap()));
        p.text("x");
        p.visit(one.clone()); // already open: keep the changes
        assert!(p.prompt.is_none() && p.ed.buf.dirty());
        p.visit(three);
        assert!(matches!(p.prompt, Some(Prompt::Unsaved(_))));
        p.drop_recovery();

        // someone else changed the file: ask before overwriting
        fs::write(&one, "from elsewhere, longer than it was before").unwrap();
        a.cmd("s", false);
        assert!(matches!(a.prompt, Some(Prompt::Replace(..))));
        a.text("n");
        assert!(fs::read_to_string(&one).unwrap().starts_with("from elsewhere"));
        a.cmd("s", false);
        a.text("y");
        assert!(fs::read_to_string(&one).unwrap().contains("Snow"));

        // save as onto an existing file asks too
        fs::write(d.join("two.fountain"), "two").unwrap();
        a.cmd("s", true);
        a.text("tw");
        a.named(Tab);
        a.named(Enter);
        assert!(matches!(a.prompt, Some(Prompt::Replace(..))));
        a.named(Escape);
        assert_eq!(fs::read_to_string(d.join("two.fountain")).unwrap(), "two");

        // open with unsaved work: discard, then a bad file keeps the current one
        a.text("!");
        a.cmd("o", false);
        a.text("two.fountain");
        a.named(Enter);
        a.text("d");
        assert_eq!(a.body(), "two");
        fs::write(d.join("bad.bin"), [0xffu8, 0]).unwrap();
        a.cmd("o", false);
        a.text("bad.bin");
        a.named(Enter);
        assert!(a.msg.contains("UTF-8") && a.body() == "two");

        // help takes the keys and gives them back
        a.named(F1);
        a.text("zzz");
        a.named(F2);
        assert!(a.help.as_ref().is_some_and(|h| h.0 == Sheet::Markup));
        a.named(Escape);
        assert!(a.help.is_none() && a.body() == "two");

        // shift+enter, select all, shift+arrows
        a.named(End);
        a.mods = ModifiersState::SHIFT;
        a.named(Enter);
        a.named(ArrowUp);
        a.mods = ModifiersState::empty();
        a.text("X");
        assert_eq!(a.body(), "X");

        // settings apply on the way back to the window, without touching the text
        let config = config::ensure().unwrap();
        assert!(config.starts_with(&d));
        a.configure();
        assert!(a.trouble.is_none());
        fs::write(&config, "theme = paper\nfont = Nope Mono\n").unwrap();
        a.configure();
        assert_eq!((a.config.dark.bg, a.msg.as_str()), (0xf6f3ea, "no font called Nope Mono"));
        a.msg.clear();
        a.configure(); // reported once
        assert!(a.msg.is_empty());
        fs::write(&config, "theme = amber\n").unwrap();
        a.configure();
        config::complete().unwrap(); // what Settings opens
        let full = fs::read_to_string(&config).unwrap();
        assert!(full.starts_with("theme = amber\n") && full.contains("\ncursor-blink = on\n"));
        fs::write(&config, "theme = amber\n").unwrap();
        assert!(a.trouble.is_none() && a.config.dark.bg == 0x14100a);
        assert!(a.body() == "X" && a.ed.buf.dirty());

        // the switcher: filter, preview, back out, keep
        a.cmd("t", false);
        a.text("PAP");
        assert_eq!((a.config.dark_name.as_str(), a.view_bg()), ("paper", 0xf6f3ea));
        a.named(Escape);
        assert_eq!(a.view_bg(), 0x14100a);
        assert_eq!(fs::read_to_string(&config).unwrap(), "theme = amber\n");
        fs::write(&config, "# mine\ntheme = amber\nnote = #ff0000\n").unwrap();
        a.cmd("t", false);
        a.named(ArrowDown); // the one after amber
        a.named(Enter);
        assert_eq!(fs::read_to_string(&config).unwrap(), "# mine\ntheme = green\nnote = #ff0000\n");
        a.configure();
        assert!(a.prompt.is_none() && a.view_bg() == 0x0b120d);
        a.cmd("t", false);
        a.text("zzzz"); // nothing matches: stays as it was
        a.named(Enter);
        assert_eq!(a.config.dark_name, "green");
        fs::write(&config, "theme = light:paper,dark:mono\n").unwrap();
        a.configure();
        a.cmd("t", false);
        a.text("amber");
        a.named(Enter);
        assert_eq!(fs::read_to_string(&config).unwrap(), "theme = light:paper,dark:amber\n");
        assert!(a.body() == "X");

        // menu items press the keys
        a.chosen("a");
        assert_eq!(a.ed.buf.selection().map(|s| s.0), Some(Pos::default()));
        a.chosen("F1");
        assert!(a.help.is_some() && a.mods.is_empty());
        a.chosen("F1");
        a.chosen("T");
        assert!(matches!(&a.prompt, Some(Prompt::Pick(p)) if p.font));
        a.named(Escape);
        a.chosen("w");
        assert!(!a.quit && matches!(a.prompt, Some(Prompt::Unsaved(_))));
        a.named(Escape);

        // Tab in the switcher turns color on and off
        fs::write(&config, "theme = night\n").unwrap();
        a.configure();
        assert_eq!(a.look.color, Some(true)); // the theme asks for it
        a.cmd("t", false);
        a.named(Tab);
        assert_eq!(a.look.color, Some(false));
        a.named(Escape);
        assert_eq!((a.look.color, fs::read_to_string(&config).unwrap().as_str()), (Some(true), "theme = night\n"));
        a.cmd("t", false);
        a.named(Tab);
        a.named(ArrowDown);
        a.named(Enter);
        assert_eq!(fs::read_to_string(&config).unwrap(), "theme = day\ncolor = off\n");
        a.cmd("t", false);
        a.text("mono"); // has none, but Tab still counts for the next one
        a.named(Tab);
        assert_eq!(a.look.color, None);
        for _ in 0..4 {
            a.named(Backspace);
        }
        a.text("day");
        a.named(Enter);
        assert!(fs::read_to_string(&config).unwrap().contains("color = on") && a.look.color == Some(true));

        // themes can bring a font; the config wins over it; the font switcher
        fs::write(d.join(".config/guion/themes/typed"), "background = #000\nfont = Nope\nfont-size = 20\n").unwrap();
        fs::write(&config, "theme = typed\n").unwrap();
        a.configure();
        assert_eq!((a.look.size, a.msg.as_str()), (20.0, "no font called Nope"));
        fs::write(&config, "font-size = 18\ntheme = typed\nfont = IBM Plex Mono\n").unwrap();
        a.configure();
        assert_eq!((a.look.size, a.font.as_str()), (18.0, "IBM Plex Mono"));
        a.cmd("t", true);
        assert!(matches!(&a.prompt, Some(Prompt::Pick(p)) if p.font && p.all[0] == "IBM Plex Mono"));
        if cfg!(target_os = "macos") {
            a.text("menlo");
            assert_eq!(a.font, "Menlo");
            a.named(Escape);
            assert_eq!(a.font, "IBM Plex Mono");
            a.cmd("t", true);
            a.text("menlo");
            a.named(Enter);
            assert_eq!(fs::read_to_string(&config).unwrap(), "font-size = 18\ntheme = typed\nfont = Menlo\n");
            a.configure();
            assert_eq!(a.font, "Menlo");
        } else {
            a.named(Escape);
        }

        // the outline: filter, jump, back out
        a.view.resize(900, 700, 16.0, 1.5);
        a.cmd("a", false);
        a.ed.paste(&format!("# One\n\nINT. A - DAY\n{}# Two\n\nINT. B - DAY\n", "\n".repeat(80)));
        a.cmd("p", false);
        assert!(matches!(&a.prompt, Some(Prompt::Jump(o)) if o.at == 3 && o.hits.len() == 4));
        a.text("int");
        a.named(ArrowUp);
        a.named(Enter);
        assert!(a.prompt.is_none() && a.ed.buf.cur == pos(0, 2));
        a.cmd("p", false);
        a.text("zzz");
        a.named(Enter); // nothing to go to
        assert!(matches!(&a.prompt, Some(Prompt::Jump(o)) if o.hits.is_empty()));
        for _ in 0..3 {
            a.named(Backspace);
        }
        a.text("two");
        a.named(Escape);
        assert!(a.prompt.is_none() && a.ed.buf.cur == pos(0, 2));
        a.cmd("p", false);
        let y = if let Some(Prompt::Jump(o)) = &a.prompt { o.view.caret(pos(0, 2)).1 } else { panic!() };
        a.mouse = PhysicalPosition::new(300.0, y as f64 + 3.0);
        a.press();
        assert!(a.prompt.is_none() && a.ed.buf.line(a.ed.buf.cur.y) == "# Two");

        // the file name decides the mode, also when saving under a new one
        a.cmd("s", true);
        a.text("~/notes.md");
        a.named(Enter);
        a.cmd("a", false);
        a.text("- int. x");
        a.named(Enter);
        a.text("y");
        assert_eq!(a.body(), "- int. x\n- y");
        a.cmd("l", false);
        assert!(a.msg == "only for scripts" && a.body() == "- int. x\n- y");
        a.cmd("p", false);
        assert!(a.prompt.is_none() && a.msg == "no headings yet");
        a.cmd("s", false);
        a.open(&one);
        assert_eq!(a.ed.buf.syntax, Syntax::Fountain);
        a.open(&d.join("notes.md"));
        assert!(a.ed.buf.syntax == Syntax::Markdown && a.body() == "- int. x\n- y\n");

        a.cmd("a", false);
        a.named(Backspace);
        assert_eq!(a.body(), "");
        a.cmd("q", false);
        a.text("d");
        assert!(a.quit);
        fs::remove_dir_all(&d).unwrap();
    }

    /// Pictures of the outline and of Markdown, for GUION_SHOTS.
    #[test]
    fn outline_looks() {
        let shot = |name: &str, view: &mut View, buf: &Buffer, left: &str, right: &str, prompt| {
            let (w, h) = (1300, 1100);
            view.reset();
            view.resize(w, h, 28.0, 1.5);
            let mut px = vec![0u32; w * h];
            view.paint(&mut px, buf, false, "", &Bar { left, right, prompt, lit: true });
            if let Ok(dir) = std::env::var("GUION_SHOTS") {
                let mut out = format!("P6 {w} {h} 255\n").into_bytes();
                out.extend(px.iter().flat_map(|p| [(p >> 16) as u8, (p >> 8) as u8, *p as u8]));
                fs::write(format!("{dir}/{name}.ppm"), out).unwrap();
            }
        };
        let mut a = App::new();
        a.view.resize(1300, 1100, 28.0, 1.5);
        let long = "INT. A VERY LONG CORRIDOR THAT GOES ON AND ON UNDER THE OLD HOUSE - NIGHT";
        a.ed = Editor::new(&format!("# Act One\n\n## The kettle\n\nINT. KITCHEN - NIGHT\n\n### Mara\n\nEXT. ROAD - DAY\n\n{long}\n\n# Act Two\n\nINT. CAR - DAY"));
        a.outline();
        a.named(NamedKey::ArrowUp);
        let Some(Prompt::Jump(o)) = &mut a.prompt else { panic!() };
        assert!(o.list.line(5).trim_end().ends_with('…'));
        shot("outline", &mut o.view, &o.list, "go to: ", "7/8", true);
        a.prompt = None;
        a.ed = Editor::new(include_str!("../help/markdown.md"));
        a.ed.buf.syntax = Syntax::Markdown;
        a.toggle_help(Sheet::Markup);
        let (_, b, v) = a.help.as_mut().unwrap();
        shot("mdhelp", v, b, "", "", false);
        let mut b = Buffer::new("# Notes on *Kettle*\n\nA short film about **waiting**. See [the draft](kettle.fountain) or\nhttps://fountain.io, and `INT.` headings.\n\n## To do\n\n- [x] name the neighbour\n- [ ] the second scene needs a reason for Mara to stay in the kitchen after the kettle stops\n  - maybe the _letter_\n\n1. first\n2. second\n\n### Quotes\n\n> Nobody in the house gets up to stop it, because nobody in the house can.\n\n```\nguion kettle\n```");
        b.syntax = Syntax::Markdown;
        let mut t = Buffer::new("# Locations\n\nWhere we shoot, and when.\n\n|Place|Scenes|Days|Notes|\n|---|:-:|--:|---|\n|Kitchen|1, 4, 9|3|The kettle has to be **loud**; ask the neighbours first|\n|Road|2|1|Night only|\n|Garden|3, 7|12|See [the map](map.png), *weather* permitting|\n\nNothing else is booked.\n\n| Short | One |\n| --- | --- |\n| a | `b` |\n|  |  |");
        t.syntax = Syntax::Markdown;
        shot("mdtable", v, &t, "locations.md", "F1 help   1/1", false);
        shot("mdnotes", v, &b, "notes.md", "F1 help   1/1", false);
    }

    #[test]
    fn help_fits_the_page() {
        let mut a = App::new();
        for (sheet, syntax) in [(Sheet::Keys, Syntax::Fountain), (Sheet::Markup, Syntax::Fountain), (Sheet::Markup, Syntax::Markdown)] {
            a.help = None;
            a.ed.buf.syntax = syntax;
            a.toggle_help(sheet);
            for l in a.help.as_ref().unwrap().1.lines() {
                assert!(l.chars().count() <= WIDTH, "{l}");
            }
        }
    }
}
