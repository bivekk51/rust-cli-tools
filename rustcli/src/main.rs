use std::env;
use std::path::PathBuf;
use std::process::{exit, Command};

const VERSION: &str = "0.1.0";

/// Subcommands this dispatcher knows how to launch. Each name maps to a
/// sibling binary built alongside `rustcli` (same target dir) or, as a
/// fallback, resolved from the user's PATH.
const TOOLS: &[&str] = &["fast", "sysmon", "netwatch", "diskmon"];

fn main() {
    let args: Vec<String> = env::args().collect();

    if args.len() < 2 {
        print_help();
        exit(0);
    }

    let cmd = args[1].as_str();
    let rest = &args[2..];

    match cmd {
        "help" | "-h" | "--help" => {
            print_help();
            exit(0);
        }
        "--version" | "-V" => {
            println!("rustcli {}", VERSION);
            exit(0);
        }
        name if TOOLS.contains(&name) => run_tool(name, rest),
        other => {
            eprintln!("error: unknown command '{}'\n", other);
            print_help();
            exit(1);
        }
    }
}

fn print_help() {
    println!("rustcli {}", VERSION);
    println!();
    println!("A launcher for the rust-cli-tools collection.");
    println!();
    println!("USAGE:");
    println!("    rustcli <tool> [tool-args]");
    println!();
    println!("TOOLS:");
    for t in TOOLS {
        println!("    {}", t);
    }
    println!();
    println!("Run `rustcli <tool> --help` for tool-specific options,");
    println!("or just invoke a tool directly (e.g. `sysmon`) once installed.");
}

/// Locate the tool binary: prefer the sibling next to this executable, then
/// fall back to PATH (so `rustcli sysmon` works even if only `sysmon` is on PATH).
fn resolve_binary(name: &str) -> PathBuf {
    if let Ok(exe) = env::current_exe() {
        if let Some(dir) = exe.parent() {
            let sibling = dir.join(name);
            if sibling.exists() {
                return sibling;
            }
        }
    }
    PathBuf::from(name)
}

fn run_tool(name: &str, args: &[String]) {
    let bin = resolve_binary(name);
    let status = Command::new(&bin).args(args).status();

    match status {
        Ok(s) => exit(s.code().unwrap_or(0)),
        Err(e) => {
            eprintln!("error: failed to run '{}': {}", name, e);
            exit(1);
        }
    }
}
