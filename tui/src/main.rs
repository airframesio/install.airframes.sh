//! The Airframes Installer's full-screen terminal interface.
//!
//! It asks what to set up, then runs the bash installer (embedded in this
//! binary, or the copy named with --engine) unattended and shows its work.

mod ansi;
mod app;
mod catalog;
mod engine;
mod intro;
mod theme;

use app::App;
use ratatui::crossterm::event::{self, Event, KeyEventKind};
use std::io;
use std::process::Command;
use std::time::{Duration, Instant};

const VERSION: &str = env!("CARGO_PKG_VERSION");

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.iter().any(|a| a == "--check") {
        // The installer runs this first to see that the binary works here
        println!("ok");
        return;
    }
    if args.iter().any(|a| a == "--version" || a == "-v") {
        println!("Airframes Installer TUI v{VERSION}");
        return;
    }
    if args.iter().any(|a| a == "--help" || a == "-h") {
        println!("Airframes Installer TUI v{VERSION}\n\nUsage: airframes-installer-tui [--no-intro] [--engine PATH]\n\n  --no-intro      Skip the opening animation\n  --engine PATH   Use this copy of the installer script instead of the built-in one\n\nFor questions on a plain terminal, run the installer with --plain.");
        return;
    }
    let engine = match engine::Engine::new(engine::engine_arg(&args)) {
        Ok(e) => e,
        Err(e) => {
            eprintln!("The installer couldn't be unpacked: {e}");
            std::process::exit(1);
        }
    };
    let show_intro = !args.iter().any(|a| a == "--no-intro") && std::env::var_os("AIRFRAMES_NO_INTRO").is_none();
    let code = match run(engine, show_intro) {
        Ok(code) => code,
        Err(e) => {
            ratatui::restore();
            eprintln!("The full-screen installer stopped: {e}");
            1
        }
    };
    std::process::exit(code);
}

fn run(engine: engine::Engine, show_intro: bool) -> io::Result<i32> {
    let mut terminal = ratatui::init();
    let mut app = App::new(engine, VERSION);

    // Look the machine over while the animation plays
    let script = app.engine.script.clone();
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        if let Ok(e) = engine::Engine::new(Some(script)) {
            let _ = tx.send(e.detect());
        }
    });

    let size = terminal.size()?;
    if show_intro && intro::Intro::fits(size.width, size.height) {
        let mut scene = intro::Intro::new(size.width, size.height);
        let start = Instant::now();
        loop {
            let t = start.elapsed().as_secs_f32();
            if t >= intro::DURATION {
                break;
            }
            terminal.draw(|f| {
                let area = f.area();
                scene.render(f.buffer_mut(), area, t, VERSION)
            })?;
            if event::poll(Duration::from_millis(28))? {
                if let Event::Key(k) = event::read()? {
                    if k.kind == KeyEventKind::Press {
                        break;
                    }
                }
            }
        }
    }
    let det = rx.recv_timeout(Duration::from_secs(20)).unwrap_or_default();
    app.set_detect(det);

    while !app.quit {
        app.tick();
        terminal.draw(|f| app.draw(f))?;
        if event::poll(Duration::from_millis(80))? {
            if let Event::Key(k) = event::read()? {
                if k.kind == KeyEventKind::Press {
                    app.key(k);
                }
            }
        }
        if let Some(p) = app.pending_sudo.take() {
            // sudo asks for the password on the ordinary screen
            ratatui::restore();
            println!("\nThe installer needs administrator rights for this step.\n");
            let ok = Command::new("sudo").arg("-v").status().map(|s| s.success()).unwrap_or(false);
            terminal = ratatui::init();
            terminal.clear()?;
            if ok {
                app.start_run(&p.title, p.args);
            } else {
                app.message = "Administrator rights weren't given, so nothing was changed.".into();
            }
        }
    }
    ratatui::restore();
    Ok(app.result)
}
