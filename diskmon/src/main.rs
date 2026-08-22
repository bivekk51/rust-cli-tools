use std::collections::HashMap;
use std::io;
use std::thread;
use std::time::Duration;

use crossterm::event::{self, Event, KeyCode, KeyModifiers};
use crossterm::terminal::{self, EnterAlternateScreen, LeaveAlternateScreen};
use crossterm::ExecutableCommand;
use ratatui::prelude::*;
use ratatui::widgets::{Block, Borders, Cell, Paragraph, Row, Table};

mod disk;
use disk::{read_block_devices, read_disk_io, read_mounts, DiskIo, SECTOR_SIZE};

const UPDATE_INTERVAL: Duration = Duration::from_secs(1);

struct App {
    mounts: Vec<disk::Mount>,
    devices: Vec<DiskIo>,
    prev_devices: HashMap<String, DiskIo>,
    selected: usize,
}

impl App {
    fn new() -> Self {
        let devices = read_block_devices()
            .iter()
            .filter_map(|d| read_disk_io(d))
            .collect();
        App {
            mounts: read_mounts(),
            devices,
            prev_devices: HashMap::new(),
            selected: 0,
        }
    }

    fn refresh(&mut self) {
        self.mounts = read_mounts();
        let dev_names = read_block_devices();
        let mut new_devices = Vec::new();
        for d in &dev_names {
            if let Some(io) = read_disk_io(d) {
                new_devices.push(io);
            }
        }
        self.prev_devices = self
            .devices
            .iter()
            .map(|d| (d.name.clone(), d.clone()))
            .collect();
        self.devices = new_devices;
        if self.selected >= self.devices.len() {
            self.selected = self.devices.len().saturating_sub(1);
        }
    }

    fn rates(&self, dev: &DiskIo) -> (f64, f64) {
        let interval = UPDATE_INTERVAL.as_secs_f64();
        match self.prev_devices.get(&dev.name) {
            Some(prev) => {
                let r = (dev.read_sectors.saturating_sub(prev.read_sectors)) as f64
                    * SECTOR_SIZE as f64
                    / interval;
                let w = (dev.write_sectors.saturating_sub(prev.write_sectors)) as f64
                    * SECTOR_SIZE as f64
                    / interval;
                (r, w)
            }
            None => (0.0, 0.0),
        }
    }
}

fn fmt_bytes(bytes: u64) -> String {
    let gb = bytes as f64 / 1_073_741_824.0;
    if gb >= 1.0 {
        format!("{:.1}G", gb)
    } else {
        format!("{:.0}M", bytes / 1_048_576)
    }
}

fn fmt_rate(bytes: f64) -> String {
    if bytes >= 1_000_000_000.0 {
        format!("{:.1} GB/s", bytes / 1_000_000_000.0)
    } else if bytes >= 1_000_000.0 {
        format!("{:.1} MB/s", bytes / 1_000_000.0)
    } else if bytes >= 1_000.0 {
        format!("{:.1} KB/s", bytes / 1_000.0)
    } else {
        format!("{} B/s", bytes as u64)
    }
}

fn current_time() -> String {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    format!("{:02}:{:02}:{:02}", (now / 3600) % 24, (now / 60) % 60, now % 60)
}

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

fn render(frame: &mut Frame, app: &App) {
    let area = frame.area();
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Length(3), Constraint::Length(10), Constraint::Min(3), Constraint::Length(1)])
        .split(area);

    let header = Paragraph::new(Line::from(vec![
        Span::styled(" DISKMON ", Style::default().bold()),
        Span::raw(" "),
        Span::styled(current_time(), Style::default().fg(Color::DarkGray)),
    ]))
    .block(Block::default().borders(Borders::BOTTOM))
    .alignment(Alignment::Center);
    frame.render_widget(header, chunks[0]);

    let mut rows: Vec<Row> = Vec::new();
    for m in &app.mounts {
        let pct = if m.total > 0 {
            100.0 * m.used as f64 / m.total as f64
        } else {
            0.0
        };
        let color = if pct >= 90.0 {
            Color::Red
        } else if pct >= 70.0 {
            Color::Yellow
        } else {
            Color::Green
        };
        rows.push(Row::new(vec![
            Cell::from(m.device.clone()),
            Cell::from(m.target.clone()),
            Cell::from(m.fstype.clone()),
            Cell::from(Span::styled(
                format!(" {}%", pct as u32),
                Style::default().fg(color),
            )),
            Cell::from(progress_bar(pct, 12)),
            Cell::from(format!("{}/{}", fmt_bytes(m.used), fmt_bytes(m.total))),
            Cell::from(format!("{} free", fmt_bytes(m.avail))),
        ]));
    }
    let mounts_table = Table::new(
        rows,
        [
            Constraint::Length(14),
            Constraint::Min(14),
            Constraint::Length(8),
            Constraint::Length(6),
            Constraint::Length(14),
            Constraint::Length(16),
            Constraint::Length(12),
        ],
    )
    .header(
        Row::new(vec![" DEVICE", " MOUNT", " TYPE", " USE", " BAR", " USED/TOTAL", " AVAIL"])
            .style(Style::default().bold()),
    )
    .block(Block::default().borders(Borders::ALL).title(" Mounts "));
    frame.render_widget(mounts_table, chunks[1]);

    let mut rows: Vec<Row> = Vec::new();
    for (i, dev) in app.devices.iter().enumerate() {
        let (r, w) = app.rates(dev);
        let style = if i == app.selected {
            Style::default().bg(Color::DarkGray).fg(Color::White)
        } else {
            Style::default()
        };
        rows.push(Row::new(vec![
            Cell::from(dev.name.clone()),
            Cell::from(if r > 0.0 {
                format!("↓ {}", fmt_rate(r))
            } else {
                "↓ -".to_string()
            }),
            Cell::from(if w > 0.0 {
                format!("↑ {}", fmt_rate(w))
            } else {
                "↑ -".to_string()
            }),
            Cell::from(format!("{} rd", dev.reads)),
            Cell::from(format!("{} wr", dev.writes)),
        ]).style(style));
    }
    let io_table = Table::new(
        rows,
        [
            Constraint::Length(10),
            Constraint::Length(16),
            Constraint::Length(16),
            Constraint::Length(10),
            Constraint::Length(10),
        ],
    )
    .header(
        Row::new(vec![" DEVICE", " READ", " WRITE", " READS", " WRITES"])
            .style(Style::default().bold()),
    )
    .block(Block::default().borders(Borders::ALL).title(" Disk I/O "));
    frame.render_widget(io_table, chunks[2]);

    let footer = Paragraph::new(" ↑/↓ select device · q quit ")
        .block(Block::default().borders(Borders::TOP))
        .alignment(Alignment::Center);
    frame.render_widget(footer, chunks[3]);
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    terminal::enable_raw_mode()?;
    let mut stdout = io::stdout();
    stdout.execute(EnterAlternateScreen)?;
    let mut terminal = Terminal::new(CrosstermBackend::new(stdout))?;
    terminal.clear()?;

    let mut app = App::new();
    app.refresh();

    loop {
        terminal.draw(|f| render(f, &app))?;

        let timeout = Duration::from_millis(100);
        while event::poll(timeout)? {
            if let Event::Key(key) = event::read()? {
                let ctrl_c = key.modifiers.contains(KeyModifiers::CONTROL)
                    && key.code == KeyCode::Char('c');
                if ctrl_c || key.code == KeyCode::Char('q') || key.code == KeyCode::Esc {
                    return cleanup();
                }
                match key.code {
                    KeyCode::Down => {
                        if app.selected + 1 < app.devices.len() {
                            app.selected += 1;
                        }
                    }
                    KeyCode::Up => app.selected = app.selected.saturating_sub(1),
                    _ => {}
                }
            }
        }

        thread::sleep(UPDATE_INTERVAL);
        app.refresh();
    }
}

fn cleanup() -> Result<(), Box<dyn std::error::Error>> {
    terminal::disable_raw_mode()?;
    io::stdout().execute(LeaveAlternateScreen)?;
    Ok(())
}
