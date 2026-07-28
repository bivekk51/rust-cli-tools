use std::io;
use std::time::Duration;
use std::thread;

use crossterm::event::{self, Event, KeyCode};
use crossterm::terminal::{self, EnterAlternateScreen, LeaveAlternateScreen};
use crossterm::ExecutableCommand;
use ratatui::prelude::*;
use ratatui::widgets::{Block, Borders, Paragraph};

mod system;
use system::{gather, CpuSnapshot};

const UPDATE_INTERVAL: Duration = Duration::from_secs(2);

fn progress_bar(percent: f64, width: usize) -> String {
    let filled = ((percent / 100.0) * width as f64).round() as usize;
    let filled = filled.min(width);
    let empty = width - filled;
    let mut s = String::with_capacity(width);
    for _ in 0..filled {
        s.push('█');
    }
    for _ in 0..empty {
        s.push('░');
    }
    s
}

fn fmt_bytes(bytes: u64) -> String {
    let gb = bytes as f64 / 1_073_741_824.0;
    format!("{:.1}", gb)
}

fn render(frame: &mut Frame, state: &system::SystemState) {
    let area = frame.area();

    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(3),
            Constraint::Min(5),
            Constraint::Length(1),
        ])
        .split(area);

    let header = Paragraph::new(Line::from(vec![
        Span::styled(" SYSMON ", Style::default().bold()),
        Span::raw(" "),
        Span::styled(
            current_time(),
            Style::default().fg(Color::DarkGray),
        ),
    ]))
    .block(Block::default().borders(Borders::BOTTOM))
    .alignment(Alignment::Center);
    frame.render_widget(header, chunks[0]);

    let cpu_pct = state.cpu.usage;
    let mem_used_kb = state.mem.total_kb.saturating_sub(state.mem.available_kb);
    let mem_pct = if state.mem.total_kb > 0 {
        100.0 * mem_used_kb as f64 / state.mem.total_kb as f64
    } else {
        0.0
    };

    let disk_used = state.disk.total.saturating_sub(state.disk.available);
    let disk_pct = if state.disk.total > 0 {
        100.0 * disk_used as f64 / state.disk.total as f64
    } else {
        0.0
    };

    let cpu_line = Line::from(vec![
        Span::styled("  CPU ", Style::default().bold()),
        Span::raw(format!(" {}  {:>5.1}%", progress_bar(cpu_pct, 14), cpu_pct)),
    ]);

    let mem_line = Line::from(vec![
        Span::styled("  MEM ", Style::default().bold()),
        Span::raw(format!(
            " {}  {:>5.1}%  {}/{}",
            mem_pct as u64,
            progress_bar(mem_pct, 14),
            fmt_bytes(mem_used_kb * 1024),
            fmt_bytes(state.mem.total_kb * 1024)
        )),
    ]);

    let disk_line = Line::from(vec![
        Span::styled(" DISK ", Style::default().bold()),
        Span::raw(format!(
            " {}  {:>5.1}%  {}/{}",
            disk_pct as u64,
            progress_bar(disk_pct, 14),
            fmt_bytes(disk_used),
            fmt_bytes(state.disk.total)
        )),
    ]);

    let rx_pretty = fmt_rate(state.net.rx_bytes);
    let tx_pretty = fmt_rate(state.net.tx_bytes);
    let net_line = Line::from(vec![
        Span::styled("  NET ", Style::default().bold()),
        Span::styled(
            format!(" ↑ {}  ↓ {}", rx_pretty, tx_pretty),
            Style::default().fg(Color::DarkGray),
        ),
    ]);

    let temp_text = match &state.temp {
        Some(t) => format!(" {}°C", t.millidegrees / 1000),
        None => "  N/A".to_string(),
    };
    let temp_line = Line::from(vec![
        Span::styled(" TEMP ", Style::default().bold()),
        Span::raw(temp_text),
    ]);

    let bat_text = match &state.battery {
        Some(b) => {
            let icon = if b.charging { "⚡" } else { "🔋" };
            format!(" {} {}%", icon, b.capacity)
        }
        None => "  N/A".to_string(),
    };
    let bat_line = Line::from(vec![
        Span::styled(" BAT  ", Style::default().bold()),
        Span::raw(bat_text),
    ]);

    let content = Paragraph::new(vec![
        cpu_line,
        mem_line,
        disk_line,
        net_line,
        temp_line,
        bat_line,
    ])
    .block(Block::default().borders(Borders::ALL).title(" System "))
    .alignment(Alignment::Left);

    frame.render_widget(content, chunks[1]);

    let footer = Paragraph::new(" press q to quit ")
        .block(Block::default().borders(Borders::TOP))
        .alignment(Alignment::Center);
    frame.render_widget(footer, chunks[2]);
}

fn current_time() -> String {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default();
    let secs = now.as_secs();
    let hours = (secs / 3600) % 24;
    let mins = (secs / 60) % 60;
    let s = secs % 60;
    format!("{:02}:{:02}:{:02}", hours, mins, s)
}

fn fmt_rate(bytes: u64) -> String {
    let b = bytes as f64;
    if b >= 1_000_000_000.0 {
        format!("{:.1} GB/s", b / 1_000_000_000.0)
    } else if b >= 1_000_000.0 {
        format!("{:.1} MB/s", b / 1_000_000.0)
    } else if b >= 1_000.0 {
        format!("{:.1} KB/s", b / 1_000.0)
    } else {
        format!("{} B/s", bytes)
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    terminal::enable_raw_mode()?;
    let mut stdout = io::stdout();
    stdout.execute(EnterAlternateScreen)?;
    let mut terminal = Terminal::new(CrosstermBackend::new(stdout))?;
    terminal.clear()?;

    let mut prev_cpu = CpuSnapshot { idle: 0, total: 0 };
    let mut state = gather(&prev_cpu);
    prev_cpu = system::read_cpu_snapshot();

    loop {
        terminal.draw(|f| render(f, &state))?;

        let mut exit = false;
        let timeout = Duration::from_millis(100);

        while event::poll(timeout)? {
            if let Event::Key(key) = event::read()? {
                match key.code {
                    KeyCode::Char('q') | KeyCode::Esc => {
                        exit = true;
                    }
                    _ => {}
                }
            }
        }

        if exit {
            break;
        }

        state = gather(&prev_cpu);
        prev_cpu = system::read_cpu_snapshot();

        thread::sleep(UPDATE_INTERVAL);
    }

    terminal::disable_raw_mode()?;
    io::stdout().execute(LeaveAlternateScreen)?;

    Ok(())
}
