use std::io;
use std::thread;
use std::time::Duration;

use crossterm::event::{self, Event, KeyCode, KeyModifiers};
use crossterm::terminal::{self, EnterAlternateScreen, LeaveAlternateScreen};
use crossterm::ExecutableCommand;
use ratatui::prelude::*;
use ratatui::widgets::{Block, Borders, Cell, Paragraph, Row, Table};

mod system;
use system::{gather, CpuSnapshot, ProcInfo, ProcTicks, SystemState};

const UPDATE_INTERVAL: Duration = Duration::from_secs(2);

#[derive(Clone, Copy, PartialEq)]
enum Tab {
    System,
    Procs,
    Temps,
}

#[derive(Clone, Copy, PartialEq)]
enum SortMode {
    Cpu,
    Mem,
    Pid,
}

struct App {
    tab: Tab,
    state: Option<SystemState>,
    prev_cpu: CpuSnapshot,
    prev_system_ticks: u64,
    proc_prev: ProcTicks,
    procs: Vec<ProcInfo>,
    selected: usize,
    sort: SortMode,
    message: Option<(String, Instant)>,
}

type Instant = std::time::Instant;

impl App {
    fn new() -> Self {
        let prev_cpu = system::read_cpu_snapshot();
        let proc_prev = system::read_proc_ticks();
        let prev_system_ticks = system::read_system_ticks();
        App {
            tab: Tab::System,
            state: None,
            prev_cpu,
            prev_system_ticks,
            proc_prev,
            procs: Vec::new(),
            selected: 0,
            sort: SortMode::Cpu,
            message: None,
        }
    }

    fn refresh(&mut self) {
        let sys_delta =
            system::read_system_ticks().saturating_sub(self.prev_system_ticks);
        self.prev_system_ticks = system::read_system_ticks();
        let state = gather(&self.prev_cpu);
        self.prev_cpu = system::read_cpu_snapshot();
        let (mut procs, proc_prev) = system::read_process_list(&self.proc_prev, sys_delta);
        self.sort_procs(&mut procs);
        self.procs = procs;
        self.proc_prev = proc_prev;
        if self.selected >= self.procs.len() {
            self.selected = self.procs.len().saturating_sub(1);
        }
        self.state = Some(state);
    }

    fn sort_procs(&self, procs: &mut [ProcInfo]) {
        match self.sort {
            SortMode::Cpu => procs.sort_by(|a, b| {
                b.cpu_pct
                    .partial_cmp(&a.cpu_pct)
                    .unwrap()
                    .then(b.mem_kb.cmp(&a.mem_kb))
            }),
            SortMode::Mem => procs
                .sort_by(|a, b| b.mem_kb.cmp(&a.mem_kb).then(b.cpu_pct.partial_cmp(&a.cpu_pct).unwrap())),
            SortMode::Pid => procs.sort_by_key(|p| p.pid),
        }
    }

    fn kill_selected(&mut self, force: bool) {
        if let Some(proc_info) = self.procs.get(self.selected).cloned() {
            match system::kill_process(proc_info.pid, force) {
                Ok(()) => self.set_message(format!(
                    "sent SIG{} to {} ({})",
                    if force { "KILL" } else { "TERM" },
                    proc_info.name,
                    proc_info.pid
                )),
                Err(e) => self.set_message(format!("kill failed: {}", e)),
            }
            self.refresh();
        }
    }

    fn set_message(&mut self, msg: String) {
        self.message = Some((msg, Instant::now()));
    }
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

fn fmt_bytes(bytes: u64) -> String {
    let gb = bytes as f64 / 1_073_741_824.0;
    format!("{:.1}", gb)
}

fn fmt_mem(kb: u64) -> String {
    let mb = kb as f64 / 1024.0;
    if mb >= 1024.0 {
        format!("{:.1}G", mb / 1024.0)
    } else {
        format!("{:.0}M", mb)
    }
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

fn tab_title(tab: Tab, active: bool) -> Span<'static> {
    let label = match tab {
        Tab::System => "[1] System",
        Tab::Procs => "[2] Processes",
        Tab::Temps => "[3] Temperatures",
    };
    if active {
        Span::styled(label.to_string(), Style::default().bold().fg(Color::Cyan))
    } else {
        Span::styled(
            label.to_string(),
            Style::default().fg(Color::DarkGray),
        )
    }
}

fn render_system(f: &mut Frame, area: Rect, state: &SystemState) {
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

    let content = Paragraph::new(vec![cpu_line, mem_line, disk_line, net_line, temp_line, bat_line])
        .block(Block::default().borders(Borders::ALL).title(" System "))
        .alignment(Alignment::Left);

    f.render_widget(content, area);
}

fn render_procs(f: &mut Frame, area: Rect, app: &App) {
    let header = Row::new(vec![" PID", " NAME", " CPU%", " MEM"])
        .style(Style::default().bold())
        .bottom_margin(0);

    let rows: Vec<Row> = app
        .procs
        .iter()
        .enumerate()
        .map(|(i, p)| {
            let style = if i == app.selected {
                Style::default().bg(Color::DarkGray).fg(Color::White)
            } else if p.cpu_pct > 50.0 {
                Style::default().fg(Color::LightRed)
            } else {
                Style::default()
            };
            Row::new(vec![
                Cell::from(format!("{}", p.pid)),
                Cell::from(p.name.clone()),
                Cell::from(format!("{:>5.1}", p.cpu_pct)),
                Cell::from(fmt_mem(p.mem_kb)),
            ])
            .style(style)
        })
        .collect();

    let table = Table::new(
        rows,
        [
            Constraint::Length(8),
            Constraint::Min(20),
            Constraint::Length(7),
            Constraint::Length(9),
        ],
    )
    .header(header)
    .block(Block::default().borders(Borders::ALL).title(" Processes "));

    f.render_widget(table, area);
}

fn render_temps(f: &mut Frame, area: Rect, state: &SystemState) {
    let lines: Vec<Line> = state
        .temp_zones
        .iter()
        .map(|z| {
            let celsius = z.millidegrees as f64 / 1000.0;
            let color = if celsius >= 70.0 {
                Color::Red
            } else if celsius >= 50.0 {
                Color::Yellow
            } else {
                Color::Green
            };
            let bar_width = 20;
            let pct = (celsius / 100.0 * 100.0).min(100.0);
            Line::from(vec![
                Span::raw(format!(" {:<28}", z.name)),
                Span::styled(progress_bar(pct, bar_width), Style::default().fg(color)),
                Span::styled(format!(" {:>6.1}°C", celsius), Style::default().fg(color)),
            ])
        })
        .collect();

    let body = if lines.is_empty() {
        Paragraph::new(" no thermal zones found")
    } else {
        Paragraph::new(lines)
    };

    f.render_widget(
        body.block(Block::default().borders(Borders::ALL).title(" Temperatures ")),
        area,
    );
}

fn render(frame: &mut Frame, app: &App) {
    let area = frame.area();

    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Length(3), Constraint::Min(5), Constraint::Length(1)])
        .split(area);

    let mut header_spans = vec![
        Span::styled(" SYSMON ", Style::default().bold()),
        Span::raw(" "),
        tab_title(Tab::System, app.tab == Tab::System),
        Span::raw(" "),
        tab_title(Tab::Procs, app.tab == Tab::Procs),
        Span::raw(" "),
        tab_title(Tab::Temps, app.tab == Tab::Temps),
        Span::raw("   "),
        Span::styled(current_time(), Style::default().fg(Color::DarkGray)),
    ];
    header_spans.push(Span::default());
    let header = Paragraph::new(Line::from(header_spans))
        .block(Block::default().borders(Borders::BOTTOM))
        .alignment(Alignment::Center);
    frame.render_widget(header, chunks[0]);

    if let Some(state) = &app.state {
        match app.tab {
            Tab::System => render_system(frame, chunks[1], state),
            Tab::Procs => render_procs(frame, chunks[1], app),
            Tab::Temps => render_temps(frame, chunks[1], state),
        }
    }

    let footer_text = match app.tab {
        Tab::Procs => {
            let msg = match &app.message {
                Some((m, at)) if at.elapsed() < Duration::from_secs(5) => format!(" | {}", m),
                _ => String::new(),
            };
            format!(" ↑/↓ select · s sort · k kill · K kill -9 · tab switch · q quit {}", msg)
        }
        _ => " 1/2/3 or tab switch · q quit ".to_string(),
    };
    let footer = Paragraph::new(footer_text)
        .block(Block::default().borders(Borders::TOP))
        .alignment(Alignment::Center);
    frame.render_widget(footer, chunks[2]);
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

        let mut exit = false;
        let timeout = Duration::from_millis(100);

        while event::poll(timeout)? {
            if let Event::Key(key) = event::read()? {
                let ctrl_c = key.modifiers.contains(KeyModifiers::CONTROL)
                    && key.code == KeyCode::Char('c');
                if ctrl_c || key.code == KeyCode::Char('q') || key.code == KeyCode::Esc {
                    exit = true;
                    continue;
                }
                match key.code {
                    KeyCode::Char('1') => app.tab = Tab::System,
                    KeyCode::Char('2') => app.tab = Tab::Procs,
                    KeyCode::Char('3') => app.tab = Tab::Temps,
                    KeyCode::Tab => {
                        app.tab = match app.tab {
                            Tab::System => Tab::Procs,
                            Tab::Procs => Tab::Temps,
                            Tab::Temps => Tab::System,
                        }
                    }
                    KeyCode::Down if app.tab == Tab::Procs => {
                        if app.selected + 1 < app.procs.len() {
                            app.selected += 1;
                        }
                    }
                    KeyCode::Up if app.tab == Tab::Procs => {
                        app.selected = app.selected.saturating_sub(1);
                    }
                    KeyCode::Char('s') if app.tab == Tab::Procs => {
                        app.sort = match app.sort {
                            SortMode::Cpu => SortMode::Mem,
                            SortMode::Mem => SortMode::Pid,
                            SortMode::Pid => SortMode::Cpu,
                        };
                        let mut procs = std::mem::take(&mut app.procs);
                        app.sort_procs(&mut procs);
                        app.procs = procs;
                        app.selected = 0;
                    }
                    KeyCode::Char('k') if app.tab == Tab::Procs => app.kill_selected(false),
                    KeyCode::Char('K') if app.tab == Tab::Procs => app.kill_selected(true),
                    _ => {}
                }
            }
        }

        if exit {
            break;
        }

        thread::sleep(UPDATE_INTERVAL);
        app.refresh();
    }

    terminal::disable_raw_mode()?;
    io::stdout().execute(LeaveAlternateScreen)?;

    Ok(())
}
