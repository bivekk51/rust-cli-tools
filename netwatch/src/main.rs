use std::io;
use std::thread;
use std::time::{Duration, Instant};

use crossterm::event::{self, Event, KeyCode, KeyModifiers};
use crossterm::terminal::{self, EnterAlternateScreen, LeaveAlternateScreen};
use crossterm::ExecutableCommand;
use ratatui::prelude::*;
use ratatui::widgets::{Block, Borders, Cell, Paragraph, Row, Table};

mod net;
use net::{read_connections, read_iface_stats, Connection, IfaceStat};

const UPDATE_INTERVAL: Duration = Duration::from_secs(1);

#[derive(Clone, Copy, PartialEq)]
enum Filter {
    All,
    Established,
}

struct App {
    ifaces: Vec<IfaceStat>,
    prev_ifaces: Vec<IfaceStat>,
    conns: Vec<Connection>,
    filter: Filter,
    search: String,
    selected: usize,
    message: Option<(String, Instant)>,
}

use std::collections::HashMap;

impl App {
    fn new() -> Self {
        App {
            ifaces: read_iface_stats(),
            prev_ifaces: read_iface_stats(),
            conns: read_connections(),
            filter: Filter::All,
            search: String::new(),
            selected: 0,
            message: None,
        }
    }

    fn refresh(&mut self) {
        self.prev_ifaces = self.ifaces.clone();
        self.ifaces = read_iface_stats();
        self.conns = read_connections();
        let filtered = self.visible_conns();
        if self.selected >= filtered.len() {
            self.selected = filtered.len().saturating_sub(1);
        }
    }

    fn rate(iface: &IfaceStat, prev: Option<&IfaceStat>, interval: f64) -> (f64, f64) {
        match prev {
            Some(p) => {
                let rx = (iface.rx_bytes.saturating_sub(p.rx_bytes)) as f64 / interval;
                let tx = (iface.tx_bytes.saturating_sub(p.tx_bytes)) as f64 / interval;
                (rx, tx)
            }
            None => (0.0, 0.0),
        }
    }

    fn visible_conns(&self) -> Vec<&Connection> {
        self.conns
            .iter()
            .filter(|c| match self.filter {
                Filter::All => true,
                Filter::Established => c.state == "ESTABLISHED",
            })
            .filter(|c| {
                if self.search.is_empty() {
                    true
                } else {
                    let q = self.search.to_lowercase();
                    c.local_addr.contains(&q)
                        || c.remote_addr.contains(&q)
                        || c.state.to_lowercase().contains(&q)
                        || format!("{}", c.local_port).contains(&q)
                        || format!("{}", c.remote_port).contains(&q)
                        || c.pid.map_or(false, |p| format!("{}", p).contains(&q))
                }
            })
            .collect()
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

fn render(frame: &mut Frame, app: &App) {
    let area = frame.area();
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(3),
            Constraint::Length(9),
            Constraint::Min(5),
            Constraint::Length(1),
        ])
        .split(area);

    let header = Paragraph::new(Line::from(vec![
        Span::styled(" NETWATCH ", Style::default().bold()),
        Span::raw(" "),
        Span::styled(current_time(), Style::default().fg(Color::DarkGray)),
        Span::raw("    filter: "),
        Span::styled(
            match app.filter {
                Filter::All => "ALL",
                Filter::Established => "ESTABLISHED",
            },
            Style::default().fg(Color::Cyan),
        ),
        Span::raw("  search: "),
        Span::styled(
            if app.search.is_empty() {
                "<none>".to_string()
            } else {
                app.search.clone()
            },
            Style::default().fg(Color::Yellow),
        ),
    ]))
    .block(Block::default().borders(Borders::BOTTOM))
    .alignment(Alignment::Center);
    frame.render_widget(header, chunks[0]);

    let interval = UPDATE_INTERVAL.as_secs_f64();
    let prev_map: HashMap<&str, &IfaceStat> = app.prev_ifaces.iter().map(|i| (i.name.as_str(), i)).collect();
    let mut rows: Vec<Row> = Vec::new();
    for iface in &app.ifaces {
        if iface.name == "lo" {
            continue;
        }
        let prev = prev_map.get(iface.name.as_str()).copied();
        let (rx, tx) = App::rate(iface, prev, interval);
        rows.push(Row::new(vec![
            Cell::from(iface.name.clone()),
            Cell::from(fmt_rate(rx)),
            Cell::from(fmt_rate(tx)),
            Cell::from(format!("{} pkts", iface.rx_packets + iface.tx_packets)),
        ]));
    }
    let table = Table::new(
        rows,
        [
            Constraint::Length(12),
            Constraint::Length(14),
            Constraint::Length(14),
            Constraint::Length(16),
        ],
    )
    .header(
        Row::new(vec![" IFACE", " ↓ RX", " ↑ TX", " PACKETS"])
            .style(Style::default().bold()),
    )
    .block(Block::default().borders(Borders::ALL).title(" Interfaces "));
    frame.render_widget(table, chunks[1]);

    let visible = app.visible_conns();
    let rows: Vec<Row> = visible
        .iter()
        .enumerate()
        .map(|(i, c)| {
            let style = if i == app.selected {
                Style::default().bg(Color::DarkGray).fg(Color::White)
            } else if c.proto.starts_with("tcp") {
                Style::default().fg(Color::Green)
            } else {
                Style::default().fg(Color::Blue)
            };
            Row::new(vec![
                Cell::from(c.proto),
                Cell::from(format!("{}:{}", c.local_addr, c.local_port)),
                Cell::from(format!("{}:{}", c.remote_addr, c.remote_port)),
                Cell::from(c.state.clone()),
                Cell::from(match c.pid {
                    Some(p) => format!("{}", p),
                    None => "-".to_string(),
                }),
            ])
            .style(style)
        })
        .collect();

    let conns_table = Table::new(
        rows,
        [
            Constraint::Length(6),
            Constraint::Length(22),
            Constraint::Length(22),
            Constraint::Length(14),
            Constraint::Length(8),
        ],
    )
    .header(
        Row::new(vec!["PROT", " LOCAL", " REMOTE", " STATE", " PID"])
            .style(Style::default().bold()),
    )
    .block(
        Block::default()
            .borders(Borders::ALL)
            .title(format!(" Connections ({}) ", visible.len())),
    );
    frame.render_widget(conns_table, chunks[2]);

    let footer_text = match &app.message {
        Some((m, at)) if at.elapsed() < Duration::from_secs(5) => {
            format!(" {} · ↑/↓ select · f filter · / search · q quit", m)
        }
        _ => " ↑/↓ select · f toggle established filter · / search (esc clears) · q quit ".to_string(),
    };
    let footer = Paragraph::new(footer_text)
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
    let mut searching = false;

    loop {
        terminal.draw(|f| render(f, &app))?;

        let timeout = Duration::from_millis(100);
        while event::poll(timeout)? {
            if let Event::Key(key) = event::read()? {
                let ctrl_c = key.modifiers.contains(KeyModifiers::CONTROL)
                    && key.code == KeyCode::Char('c');
                if ctrl_c || (key.code == KeyCode::Char('q') && !searching) {
                    return cleanup();
                }

                if searching {
                    match key.code {
                        KeyCode::Esc => {
                            searching = false;
                            app.search.clear();
                        }
                        KeyCode::Enter => searching = false,
                        KeyCode::Backspace => {
                            app.search.pop();
                        }
                        KeyCode::Char(c) => app.search.push(c),
                        _ => {}
                    }
                    continue;
                }

                match key.code {
                    KeyCode::Char('/') => searching = true,
                    KeyCode::Char('f') => {
                        app.filter = match app.filter {
                            Filter::All => Filter::Established,
                            Filter::Established => Filter::All,
                        };
                    }
                    KeyCode::Down => {
                        if app.selected + 1 < app.visible_conns().len() {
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
