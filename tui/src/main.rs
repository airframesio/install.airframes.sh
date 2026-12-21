//! The Airframes Installer's full-screen terminal interface.
//!
//! It asks what to set up, then runs the bash installer (embedded in this
//! binary, or the copy named with --engine) unattended and shows its work.

mod ansi;
mod app;
mod catalog;
mod engine;
mod feeds;
#[cfg(test)]
mod interaction_tests;
mod intro;
mod radio;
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

    let rx = start_scan(&app);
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
    let Some(det) = wait_for_scan(&mut terminal, rx)? else {
        ratatui::restore();
        return Ok(0);
    };
    app.set_detect(det);

    while !app.quit {
        if std::mem::take(&mut app.rescan) {
            let Some(det) = wait_for_scan(&mut terminal, start_scan(&app))? else { break };
            app.refresh(det);
        }
        app.tick();
        terminal.draw(|f| app.draw(f))?;
        let delay = if app.running() { 80 } else { 1000 };
        if event::poll(Duration::from_millis(delay))? {
            if let Event::Key(k) = event::read()? {
                if k.kind == KeyEventKind::Press {
                    let size = terminal.size()?;
                    if size.width >= 60 && size.height >= 16 {
                        app.key(k);
                    } else if !app.running() && matches!(k.code, event::KeyCode::Esc | event::KeyCode::Char('q')) {
                        app.quit = true;
                    }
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


fn start_scan(app: &App) -> std::sync::mpsc::Receiver<engine::Detect> {
    // Look the machine over while the animation plays
    let script = app.engine.script.clone();
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        if let Ok(e) = engine::Engine::new(Some(script)) {
            let _ = tx.send(e.detect());
        }
    });

    rx
}

fn wait_for_scan(
    terminal: &mut ratatui::DefaultTerminal,
    rx: std::sync::mpsc::Receiver<engine::Detect>,
) -> io::Result<Option<engine::Detect>> {
    // Devices and existing services can take a few seconds to enumerate on
    // a Pi. Keep the terminal responsive and never treat a failed scan as a
    // clean machine: that could overwrite a returning operator's choices.
    let started = Instant::now();
    let det = loop {
        match rx.recv_timeout(Duration::from_millis(120)) {
            Ok(det) if !det.os.is_empty() => break det,
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) if started.elapsed().as_secs() < 30 => {}
            _ => return Err(io::Error::other("Receiver scan failed. Run installer detect to check the system.")),
        }
        terminal.draw(|f| {
            use ratatui::{layout::Alignment, style::Style, widgets::Paragraph};
            let area = f.area();
            let dots = ".".repeat((started.elapsed().as_millis() / 300 % 4) as usize);
            let message = format!("{}AIRFRAMES    Checking USB radios and station settings{dots}\n\nEsc  Cancel", "\n".repeat((area.height / 2).saturating_sub(1) as usize));
            f.render_widget(Paragraph::new(message).alignment(Alignment::Center).style(Style::default().fg(theme::cyan()).bg(theme::navy())), area);
        })?;
        if event::poll(Duration::ZERO)? {
            if let Event::Key(k) = event::read()? {
                use event::{KeyCode, KeyModifiers};
                if matches!(k.code, KeyCode::Esc | KeyCode::Char('q'))
                    || (k.code == KeyCode::Char('c') && k.modifiers.contains(KeyModifiers::CONTROL)) {
                    return Ok(None);
                }
            }
        }
    };
    Ok(Some(det))
}
