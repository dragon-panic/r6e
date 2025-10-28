use clap::{Parser, Subcommand};

mod coord;
mod kv;
mod log;

pub use coord::CoordCommands;
pub use kv::KvCommands;
pub use log::LogCommands;

#[derive(Parser)]
#[command(name = "r6ectl")]
#[command(about = "Ratosyne CLI tool", long_about = None)]
struct Cli {
    /// Server address
    #[arg(long, default_value = "http://127.0.0.1:6380")]
    server: String,

    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    /// Log operations
    Log {
        #[command(subcommand)]
        command: LogCommands,
    },
    /// Key-Value operations
    Kv {
        #[command(subcommand)]
        command: KvCommands,
    },
    /// Coordination operations
    Coord {
        #[command(subcommand)]
        command: CoordCommands,
    },
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let cli = Cli::parse();

    match cli.command {
        Commands::Log { command } => log::handle_log_command(&cli.server, command).await?,
        Commands::Kv { command } => kv::handle_kv_command(&cli.server, command).await?,
        Commands::Coord { command } => coord::handle_coord_command(&cli.server, command).await?,
    }

    Ok(())
}

