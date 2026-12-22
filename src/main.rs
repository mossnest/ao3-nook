mod config;
mod database;
mod epub;
mod indexer;
mod maintenance;
mod parser;
mod paths;
mod server;
mod theme;

use std::path::PathBuf;

use anyhow::Result;
use clap::{Parser, Subcommand};
use tracing::{Level, info};
use tracing_subscriber::filter::Targets;
use tracing_subscriber::prelude::*;

use config::Config;

/// A small, fast, local-first reader and library for your downloaded AO3 works.
#[derive(Parser)]
#[command(version)]
struct Cli {
    /// Log debug messages
    #[arg(short, long, global = true)]
    verbose: bool,

    #[command(subcommand)]
    command: Option<Command>,
}

#[derive(Subcommand)]
enum Command {
    /// Add folders to the list of folders to index
    Add {
        #[arg(required = true)]
        dirs: Vec<PathBuf>,
    },
    /// Remove folders from the list. Their works leave the library at the next `index`
    Remove {
        #[arg(required = true)]
        dirs: Vec<PathBuf>,
    },
    /// Read the listed folders and update the database
    Index,
    /// Show the config, the paths, the listed folders, and what is stored
    Stat,
    /// Delete the database (not the config or your HTML files).
    /// Stop `serve` first. Run `index` afterwards.
    Reset,
    /// Start the web UI on 127.0.0.1 (the default with no command)
    Serve {
        /// Port to listen on (default: config, else 7600)
        #[arg(long)]
        port: Option<u16>,
    },
}

fn main() -> Result<()> {
    let cli = Cli::parse();
    // Only our own messages: the web libraries are noisy at debug level.
    let level = if cli.verbose {
        Level::DEBUG
    } else {
        Level::INFO
    };
    tracing_subscriber::registry()
        .with(
            tracing_subscriber::fmt::layer()
                .with_target(false)
                .without_time(),
        )
        .with(Targets::new().with_target(env!("CARGO_CRATE_NAME"), level))
        .init();

    let config_path = paths::config_path()?;
    match cli.command.unwrap_or(Command::Serve { port: None }) {
        Command::Add { dirs } => {
            let mut config = Config::load(&config_path)?;
            for dir in &dirs {
                if config.add_dir(dir)? {
                    info!("Added {}", dir.display());
                } else {
                    info!("Already listed: {}", dir.display());
                }
            }
            config.save(&config_path)
        }
        Command::Remove { dirs } => {
            let mut config = Config::load(&config_path)?;
            for dir in &dirs {
                if config.remove_dir(dir)? {
                    info!("Removed {}", dir.display());
                } else {
                    info!("Not listed: {}", dir.display());
                }
            }
            config.save(&config_path)
        }
        Command::Index => {
            let config = Config::load(&config_path)?;
            let mut conn = database::open(&paths::db_path()?)?;
            indexer::index(&mut conn, &config.dirs)?;
            Ok(())
        }
        Command::Stat => {
            let config = Config::load(&config_path)?;
            print!(
                "{}",
                maintenance::stat(&config_path, &config, &paths::db_path()?)?
            );
            Ok(())
        }
        Command::Reset => maintenance::reset(&paths::db_path()?),
        Command::Serve { port } => {
            let config = Config::load(&config_path)?;
            let db_path = paths::db_path()?;
            let conn = database::open(&db_path)?;
            server::run(conn, config_path, db_path, port.unwrap_or(config.port))
        }
    }
}
