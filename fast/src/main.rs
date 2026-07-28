use std::io;
use std::sync::atomic::{AtomicBool, AtomicI64, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};
use std::thread;

use crossterm::event::{self, Event, KeyCode};
use crossterm::terminal::{self, EnterAlternateScreen, LeaveAlternateScreen};
use crossterm::ExecutableCommand;
use ratatui::prelude::*;
use ratatui::widgets::{Block, Padding, Paragraph};

mod fast;
mod sparkline;

const CONNECTIONS: usize = 5;
const DURATION: Duration = Duration::from_secs(10);
const SPARK_WIDTH: usize = 20;
const TICK_INTERVAL: Duration = Duration::from_millis(100);
const ACCENT_COLOR: Color = Color::Rgb(46, 248, 187);

fn mbps(bytes: i64, elapsed: Duration) -> f64 {
    let secs = elapsed.as_secs_f64();
    if secs <= 0.0 {
        return 0.0;
    }
    bytes as f64 * 8.0 / secs / 1_000_000.0
}

fn scale(speed: f64) -> (f64, &'static str) {
    if speed >= 999.95 {
        (speed / 1000.0, "Gbps")
    } else {
        (speed, "Mbps")
    }
}

struct State {
    speed: f64,
    speeds: Vec<f64>,
    peak: f64,
    done: bool,
}

fn render(frame: &mut Frame, state: &State) {
    let (speed_val, unit) = scale(state.speed);

    let mut line = Vec::new();
    line.push(Span::styled(
        format!("{:5.1}", speed_val),
        Style::default().bold(),
    ));
    line.push(Span::styled(
        format!(" {}", unit),
        Style::default().fg(Color::Indexed(240)),
    ));
    line.push(Span::raw(" "));
    line.push(Span::styled(
        sparkline::sparkline(&state.speeds, state.peak, SPARK_WIDTH),
        Style::default().fg(ACCENT_COLOR),
    ));

    if state.peak > 0.0 {
        let (peak_val, peak_unit) = scale(state.peak);
        let mut label = format!("  peak {:.0}", peak_val);
        if peak_unit != unit {
            label.push(' ');
            label.push_str(peak_unit);
        }
        line.push(Span::styled(
            label,
            Style::default().fg(Color::Indexed(240)),
        ));
    }

    let bottom = if state.done { 2u16 } else { 1u16 };
    let paragraph = Paragraph::new(Line::from(line))
        .block(Block::default().padding(Padding::new(2, 2, 1, bottom)));

    frame.render_widget(paragraph, frame.area());
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let urls = fast::targets(CONNECTIONS)
        .map_err(|_| "No internet connection.")?;

    let bytes = Arc::new(AtomicI64::new(0));
    let cancel = Arc::new(AtomicBool::new(false));

    for url in &urls {
        let bytes = Arc::clone(&bytes);
        let cancel = Arc::clone(&cancel);
        let url = url.clone();
        thread::spawn(move || fast::download(&url, bytes, cancel));
    }

    terminal::enable_raw_mode()?;
    let mut stdout = io::stdout();
    stdout.execute(EnterAlternateScreen)?;
    let mut terminal = Terminal::new(CrosstermBackend::new(stdout))?;
    terminal.clear()?;

    let start = Instant::now();
    let mut state = State {
        speed: 0.0,
        speeds: Vec::new(),
        peak: 0.0,
        done: false,
    };
    let mut last_tick = Instant::now();

    loop {
        terminal.draw(|f| render(f, &state))?;

        let timeout = TICK_INTERVAL
            .checked_sub(last_tick.elapsed())
            .unwrap_or_default();

        if event::poll(timeout)? {
            if let Event::Key(key) = event::read()? {
                match key.code {
                    KeyCode::Char('q') | KeyCode::Esc => break,
                    KeyCode::Char('c') if key.modifiers == crossterm::event::KeyModifiers::CONTROL => break,
                    _ => {}
                }
            }
        }

        if last_tick.elapsed() >= TICK_INTERVAL {
            let elapsed = start.elapsed();
            state.speed = mbps(bytes.load(Ordering::Relaxed), elapsed);
            state.speeds.push(state.speed);
            state.peak = state.peak.max(state.speed);
            last_tick = Instant::now();

            if elapsed >= DURATION && !state.done {
                state.done = true;
                cancel.store(true, Ordering::Relaxed);
                terminal.draw(|f| render(f, &state))?;
                thread::sleep(Duration::from_millis(300));
                break;
            }
        }
    }

    terminal::disable_raw_mode()?;
    io::stdout().execute(LeaveAlternateScreen)?;

    Ok(())
}
