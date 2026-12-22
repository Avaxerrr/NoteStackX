#![windows_subsystem = "windows"]
mod engine;
mod local;
mod platform;
#[cfg(test)]
mod tests;
mod transaction;
mod ui;
use anyhow::{Result, ensure};
use clap::Parser;
use engine::{Action, Engine};
use serde_json::json;
use std::path::PathBuf;

#[derive(Parser, Debug)]
#[command(
    version,
    about = "Offline per-user Windows setup. Launch without arguments for graphical setup."
)]
struct Args {
    #[arg(value_enum)]
    action: Option<Action>,
    #[arg(long)]
    dir: Option<PathBuf>,
    #[arg(long)]
    dry_run: bool,
    #[arg(long, conflicts_with = "interactive")]
    silent: bool,
    #[arg(long, conflicts_with = "interactive")]
    json: bool,
    #[arg(long)]
    interactive: bool,
    #[arg(long)]
    desktop: Option<bool>,
    #[arg(long)]
    start_menu: Option<bool>,
    #[arg(long)]
    associations: Option<bool>,
    /// Select declared extensions for Open with, e.g. txt,md,rs.
    #[arg(long, value_delimiter = ',', conflicts_with = "associations")]
    extensions: Option<Vec<String>>,
    /// Isolate installation, registration and shortcuts under a test folder.
    #[arg(long)]
    sandbox: Option<PathBuf>,
}
fn run(a: Args, gui: bool) -> Result<bool> {
    let host = platform::Host::new(a.sandbox.as_deref())?;
    let mut engine = Engine::open(std::env::current_exe()?, host, a.dir)?;
    engine.dry_run = a.dry_run;
    if let Some(v) = a.start_menu {
        engine.options.start_menu = v;
    }
    if let Some(v) = a.desktop {
        engine.options.desktop = v;
    }
    if let Some(v) = a.associations {
        engine.options.associations = v;
        engine.options.selected.clear();
    }
    if let Some(types) = a.extensions {
        ensure!(
            engine.pkg.index.config.schema_version >= 2,
            "Extension selection requires a version 2 package"
        );
        engine
            .options
            .select(&engine.pkg.index.config.associations, &types)?;
    }
    if gui {
        ensure!(!a.dry_run, "Dry runs require a command.");
        return ui::run(engine, a.action.unwrap_or(Action::Install));
    }
    let action = a.action.ok_or_else(|| {
        anyhow::anyhow!("Specify install, repair, upgrade, uninstall, status or verify")
    })?;
    let report = engine.run(action, &|_, _| Ok(()))?;
    if a.json {
        println!("{report}")
    } else if !a.silent {
        println!("{}", serde_json::to_string_pretty(&report)?)
    }
    Ok(report["success"] == true)
}
fn main() {
    let argv = std::env::args_os().collect::<Vec<_>>();
    let json = argv.iter().any(|v| v == "--json");
    let gui = argv.len() == 1 || (argv.iter().any(|v| v == "--interactive") && !json);
    if !gui {
        // SAFETY: a Windows GUI binary has no console on double-click.
        // Attach only to an existing terminal. Redirection is preserved.
        unsafe {
            windows_sys::Win32::System::Console::AttachConsole(
                windows_sys::Win32::System::Console::ATTACH_PARENT_PROCESS,
            );
        }
    }
    let args = Args::try_parse_from(argv).unwrap_or_else(|e| {
        if json && e.use_stderr() {
            println!(
                "{}",
                json!({"schema_version":1,"success":false,"error":e.to_string()})
            );
            std::process::exit(2)
        }
        e.exit()
    });
    match run(args, gui) {
        Ok(true) => {}
        Ok(false) => std::process::exit(3),
        Err(e) => {
            if gui {
                ui::error(&format!("{e:#}"))
            } else if json {
                println!(
                    "{}",
                    json!({"schema_version":1,"success":false,"error":format!("{e:#}")})
                )
            } else {
                eprintln!("{e:#}")
            }
            std::process::exit(1)
        }
    }
}
