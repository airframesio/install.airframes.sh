//! The Airframes Installer's full-screen terminal interface.
//!
//! It asks what to set up, then runs the bash installer (embedded in this
//! binary, or the copy named with --engine) unattended and shows its work.

mod ansi;
mod app;
mod catalog;
mod engine;
mod export;
mod feeds;
#[cfg(test)]
mod interaction_tests;
mod intro;
mod radio;
mod settings;
mod theme;

use app::App;
use ratatui::crossterm::event::{self, Event, KeyEventKind};
use std::io::{self, IsTerminal};
use std::process::Command;
use std::time::{Duration, Instant};

const VERSION: &str = env!("CARGO_PKG_VERSION");

// Only launcher flags select the UI. Everything else goes to the same CLI
// parser as the one-line installer, even when called from a terminal.
fn launch_options(args: &[String]) -> Option<(bool, Option<std::path::PathBuf>)> {
    let mut intro = true;
    let mut script = None;
    let mut iter = args.iter();
    while let Some(arg) = iter.next() {
        match arg.as_str() {
            "--no-intro" => intro = false,
            "--engine" if script.is_none() => {
                let path = iter.next()?;
                if path.is_empty() || path.starts_with('-') {
                    return None;
                }
                script = Some(path.into());
            }
            _ => return None,
        }
    }
    Some((intro, script))
}

fn run_cli(engine: engine::Engine, args: &[String]) -> io::Result<i32> {
    use std::os::unix::process::ExitStatusExt;
    // Inherit the caller's three streams. In particular, --config - needs
    // stdin and JSON errors must retain their own exit code and stdout.
    let mut command = Command::new("bash");
    command
        .arg(&engine.script)
        .args(args)
        .env("AIRFRAMES_ENGINE", "1");
    if !io::stdin().is_terminal() {
        command.env("AIRFRAMES_NO_TTY", "1");
    }
    let status = command.status()?;
    Ok(status
        .code()
        .unwrap_or_else(|| 128 + status.signal().unwrap_or(1)))
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args == ["--check"] {
        println!("ok");
        return;
    }
    if args == ["--version"] || args == ["-v"] {
        println!("Airframes Installer TUI v{VERSION}");
        return;
    }
    if args == ["--help"] || args == ["-h"] {
        println!("Airframes Installer v{VERSION}\n\n  airframes-installer-tui [--no-intro] [--engine PATH]\n  airframes-installer-tui detect --json\n  airframes-installer-tui plan --config station.json --json\n  airframes-installer-tui help [CLIENT]\n\nRun without arguments for guided setup. Use --no-intro to skip the animation or --engine PATH to drive a local installer in the TUI. All installer commands are available directly. Use schema --json for automation.");
        return;
    }
    let Some((intro, script)) =
        launch_options(&args).filter(|_| io::stdin().is_terminal() && io::stdout().is_terminal())
    else {
        let code = engine::Engine::new(None)
            .and_then(|engine| run_cli(engine, &args))
            .unwrap_or_else(|e| {
                eprintln!("Unable to run the bundled installer with Bash: {e}");
                1
            });
        std::process::exit(code);
    };
    let engine = match engine::Engine::new(script) {
        Ok(e) => e,
        Err(e) => {
            eprintln!("The installer couldn't be unpacked: {e}");
            std::process::exit(1);
        }
    };
    let show_intro = intro && std::env::var_os("AIRFRAMES_NO_INTRO").is_none();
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
    // A terminal can pass is_terminal() yet deny raw mode. Fallback is
    // safe only before the UI has started a scan or an installation.
    let mut terminal = match ratatui::try_init() {
        Ok(terminal) => terminal,
        Err(error) => {
            let _ = ratatui::try_restore();
            eprintln!("Full-screen mode unavailable ({error}). Starting plain setup.");
            return run_cli(engine, &["--plain".into()]);
        }
    };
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
            terminal = ratatui::try_init()?;
            terminal.clear()?;
            if ok {
                app.start_run(&p.title, p.args);
            } else {
                app.message = "Administrator rights weren't given, so nothing was changed.".into();
            }
        }
    }
    ratatui::restore();
    // Preserve copyable commands after leaving the alternate screen, even over SSH.
    for receipt in app.exported {
        eprintln!("\n{receipt}");
    }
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
