use gtk::glib;
use gtk::prelude::*;
use serde::{Deserialize, Serialize};
use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::rc::Rc;
use std::{env, fs};

#[derive(Serialize, Deserialize, Clone)]
struct Game {
    name: String,
    exe: String,
    #[serde(default)]
    prefix: Option<String>,
}

fn xdg(var: &str, fallback: &str) -> PathBuf {
    env::var_os(var)
        .map(PathBuf::from)
        .or_else(|| env::var_os("HOME").map(|h| PathBuf::from(h).join(fallback)))
        .unwrap_or_else(|| PathBuf::from("."))
}

fn config_file() -> PathBuf {
    xdg("XDG_CONFIG_HOME", ".config").join("rgl").join("games.json")
}

fn data_dir() -> PathBuf {
    xdg("XDG_DATA_HOME", ".local/share").join("rgl")
}

fn load() -> Vec<Game> {
    fs::read_to_string(config_file())
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

fn save(games: &[Game]) {
    let p = config_file();
    if let Some(dir) = p.parent() {
        let _ = fs::create_dir_all(dir);
    }
    if let Ok(s) = serde_json::to_string_pretty(games) {
        let _ = fs::write(p, s);
    }
}

fn in_path(bin: &str) -> bool {
    env::var_os("PATH")
        .map(|p| env::split_paths(&p).any(|d| d.join(bin).is_file()))
        .unwrap_or(false)
}

fn slug(s: &str) -> String {
    s.chars()
        .map(|c| if c.is_ascii_alphanumeric() { c.to_ascii_lowercase() } else { '_' })
        .collect()
}

fn launch(g: &Game) -> Result<(), String> {
    let exe = PathBuf::from(&g.exe);
    if !exe.is_file() {
        return Err(format!("File not found: {}", g.exe));
    }
    let dir = exe.parent().unwrap_or_else(|| Path::new("."));
    let prefix = g
        .prefix
        .clone()
        .map(PathBuf::from)
        .unwrap_or_else(|| data_dir().join("prefixes").join(slug(&g.name)));
    let _ = fs::create_dir_all(&prefix);

    let mut cmd = if in_path("umu-run") {
        let mut c = Command::new("umu-run");
        c.env("PROTONPATH", "GE-Proton"); // umu auto-downloads it on first run
        c
    } else if in_path("wine") {
        Command::new("wine")
    } else {
        return Err("Neither umu-run nor wine found in PATH".into());
    };

    let mut child = cmd
        .arg(&exe)
        .env("WINEPREFIX", &prefix)
        .current_dir(dir)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| e.to_string())?;

    // reap the child so it doesn't become a zombie
    std::thread::spawn(move || {
        let _ = child.wait();
    });
    Ok(())
}

fn refresh(list: &gtk::ListBox, games: &[Game]) {
    for c in list.children() {
        list.remove(&c);
    }
    for g in games {
        let l = gtk::Label::new(None);
        l.set_markup(&format!(
            "<b>{}</b>\n<small>{}</small>",
            glib::markup_escape_text(&g.name),
            glib::markup_escape_text(&g.exe)
        ));
        l.set_halign(gtk::Align::Start);
        l.set_ellipsize(gtk::pango::EllipsizeMode::Middle);
        l.set_margin(6);
        list.add(&l);
    }
    list.show_all();
}

fn selected(list: &gtk::ListBox) -> Option<usize> {
    list.selected_row().map(|r| r.index() as usize)
}

fn play(games: &Rc<RefCell<Vec<Game>>>, idx: usize, status: &gtk::Label) {
    let g = games.borrow().get(idx).cloned();
    if let Some(g) = g {
        match launch(&g) {
            Ok(()) => status.set_text(&format!("Launched {}", g.name)),
            Err(e) => status.set_text(&format!("Error: {e}")),
        }
    }
}

fn build_ui(app: &gtk::Application) {
    let games = Rc::new(RefCell::new(load()));

    let win = gtk::ApplicationWindow::builder()
        .application(app)
        .title("Game Launcher")
        .default_width(420)
        .default_height(480)
        .build();

    let list = gtk::ListBox::new();
    let scroll = gtk::ScrolledWindow::builder().vexpand(true).build();
    scroll.add(&list);

    let add_btn = gtk::Button::with_label("Add");
    let rm_btn = gtk::Button::with_label("Remove");
    let play_btn = gtk::Button::with_label("Play");
    play_btn.style_context().add_class("suggested-action");
    let status = gtk::Label::new(None);
    status.set_halign(gtk::Align::Start);

    let bar = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    bar.pack_start(&add_btn, false, false, 0);
    bar.pack_start(&rm_btn, false, false, 0);
    bar.pack_end(&play_btn, false, false, 0);

    let vbox = gtk::Box::new(gtk::Orientation::Vertical, 8);
    vbox.set_margin(10);
    vbox.pack_start(&scroll, true, true, 0);
    vbox.pack_start(&bar, false, false, 0);
    vbox.pack_start(&status, false, false, 0);
    win.add(&vbox);

    refresh(&list, &games.borrow());

    // Play (button)
    {
        let (games, list, status) = (games.clone(), list.clone(), status.clone());
        play_btn.connect_clicked(move |_| {
            if let Some(i) = selected(&list) {
                play(&games, i, &status);
            }
        });
    }
    // Play (double-click / Enter)
    {
        let (games, status) = (games.clone(), status.clone());
        list.connect_row_activated(move |_, row| play(&games, row.index() as usize, &status));
    }
    // Remove
    {
        let (games, list) = (games.clone(), list.clone());
        rm_btn.connect_clicked(move |_| {
            if let Some(i) = selected(&list) {
                games.borrow_mut().remove(i);
                save(&games.borrow());
                refresh(&list, &games.borrow());
            }
        });
    }
    // Add
    {
        let (games, list, win2) = (games.clone(), list.clone(), win.clone());
        add_btn.connect_clicked(move |_| {
            let dlg = gtk::FileChooserNative::new(
                Some("Select game .exe"),
                Some(&win2),
                gtk::FileChooserAction::Open,
                Some("Add"),
                Some("Cancel"),
            );
            let filter = gtk::FileFilter::new();
            filter.set_name(Some("Windows executables"));
            filter.add_pattern("*.exe");
            filter.add_pattern("*.EXE");
            dlg.add_filter(filter);

            let (games, list) = (games.clone(), list.clone());
            let keep = dlg.clone(); // keep the native dialog alive until response
            dlg.connect_response(move |_, resp| {
                let _ = &keep;
                if resp == gtk::ResponseType::Accept {
                    if let Some(path) = keep.filename() {
                        let name = path
                            .file_stem()
                            .map(|s| s.to_string_lossy().into_owned())
                            .unwrap_or_else(|| "Game".into());
                        games.borrow_mut().push(Game {
                            name,
                            exe: path.to_string_lossy().into_owned(),
                            prefix: None,
                        });
                        save(&games.borrow());
                        refresh(&list, &games.borrow());
                    }
                }
            });
            dlg.show();
        });
    }

    win.show_all();
}

fn main() {
    let app = gtk::Application::builder()
        .application_id("dev.local.rgl")
        .build();
    app.connect_activate(build_ui);
    app.run();
}
