mod modules;

use modules::core::{self, AppResult, Settings};
use std::{env, path::PathBuf};

fn main() {
    if let Err(error) = run() {
        eprintln!("[!] {error}");
        std::process::exit(1);
    }
}

fn run() -> AppResult<()> {
    let mut dry_run = false;
    let mut settings_path =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("settings").join("settings.json");
    let args: Vec<String> = env::args().skip(1).collect();
    let mut index = 0;

    while index < args.len() {
        match args[index].as_str() {
            "--dry-run" => dry_run = true,
            "--settings" => {
                index += 1;
                let Some(path) = args.get(index) else {
                    return Err("--settings requires a file path".into());
                };
                settings_path = PathBuf::from(path.as_str());
            }
            "--help" | "-h" => {
                println!(
                    "Etherean Arch configuration wizard\n\nUsage: etherean [--dry-run] [--settings PATH]"
                );
                return Ok(());
            }
            other => return Err(format!("Unknown argument: {other}").into()),
        }
        index += 1;
    }

    if settings_path.is_relative() {
        settings_path = env::current_dir()?.join(settings_path);
    }
    if !dry_run {
        core::check_for_updates();
    }

    let settings: Settings = core::load_settings(&settings_path)?;
    let info = core::system_info();
    let selection = match modules::ui::run_wizard(&settings, &info, dry_run) {
        Ok(Some(selection)) => selection,
        Ok(None) => {
            println!("[*] Cancelled - nothing was installed.");
            return Ok(());
        }
        Err(error) => {
            return Err(format!(
                "Could not start the terminal UI or load available keymaps ({error}). Run it from a real terminal on a system with localectl."
            )
            .into())
        }
    };

    let plan = modules::plan::build_plan(&settings, &selection);
    let failures = modules::plan::execute_plan(&plan, dry_run);
    if dry_run {
        println!("\n[*] Dry run finished - nothing was changed.");
        return Ok(());
    }
    if !failures.is_empty() {
        println!("\n[!] These steps reported problems:");
        for label in failures {
            println!("    - {label}");
        }
    }

    println!("\n[*] Installation completed!");
    core::print_credits();
    core::ask_reboot();
    Ok(())
}
