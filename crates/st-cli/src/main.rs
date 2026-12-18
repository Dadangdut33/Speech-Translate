use clap::{Parser, Subcommand};
use st_core::AppConfig;
use st_ipc::{IpcCommand, send_ipc_command};
use st_models::ModelRegistry;

#[derive(Parser)]
#[command(name = "stctl", version, about = "Speech-Translate v2 IPC & Model CLI")]
struct Cli {
    /// Custom IPC socket name (defaults to config setting)
    #[arg(long)]
    socket: Option<String>,

    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    /// Check if Speech-Translate GUI is running
    Ping,
    /// Query live status, active profile, and hardware telemetry
    Status,
    /// Start, stop, or toggle live recording
    Record {
        #[arg(value_parser = ["start", "stop", "toggle"])]
        action: String,
    },
    /// Clear live subtitle overlays (#85)
    ClearSubtitles,
    /// Toggle floating subtitle overlay window
    ToggleOverlay,
    /// List or switch named profiles
    Profile {
        #[command(subcommand)]
        action: ProfileCmd,
    },
    /// Inspect transparent model registry directly from CLI
    Model {
        #[command(subcommand)]
        action: ModelCmd,
    },
}

#[derive(Subcommand)]
enum ProfileCmd {
    List,
    Use { profile_id: String },
}

#[derive(Subcommand)]
enum ModelCmd {
    List,
    Path,
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let cli = Cli::parse();
    let paths = st_core::AppPaths::resolve(None, None);
    let cfg = AppConfig::load_or_create(&paths.config_file());
    let socket = cli.socket.unwrap_or(cfg.ipc.socket_name.clone());

    match cli.command {
        Commands::Ping => print_ipc(send_ipc_command(&socket, &IpcCommand::Ping).await),
        Commands::Status => print_ipc(send_ipc_command(&socket, &IpcCommand::Status).await),
        Commands::Record { action } => {
            let cmd = match action.as_str() {
                "start" => IpcCommand::RecordStart,
                "stop" => IpcCommand::RecordStop,
                _ => IpcCommand::RecordToggle,
            };
            print_ipc(send_ipc_command(&socket, &cmd).await);
        }
        Commands::ClearSubtitles => {
            print_ipc(send_ipc_command(&socket, &IpcCommand::SubtitleClear).await)
        }
        Commands::ToggleOverlay => {
            print_ipc(send_ipc_command(&socket, &IpcCommand::OverlayToggle).await)
        }
        Commands::Profile { action } => match action {
            ProfileCmd::List => {
                print_ipc(send_ipc_command(&socket, &IpcCommand::ProfileList).await)
            }
            ProfileCmd::Use { profile_id } => print_ipc(
                send_ipc_command(&socket, &IpcCommand::ProfileUse { profile_id }).await,
            ),
        },
        Commands::Model { action } => {
            let resolved = cfg.paths();
            let reg = ModelRegistry::load(resolved.user_models_file(), resolved.models_dir.clone());
            match action {
                ModelCmd::List => {
                    for m in reg.list(None) {
                        println!(
                            "{:<36} | {:<28} | {:<18} | {}",
                            m.spec.id,
                            m.spec.runtime.label(),
                            m.state.badge_label(),
                            m.spec.display_name
                        );
                    }
                }
                ModelCmd::Path => {
                    println!("Models dir: {}", reg.models_dir().display());
                    println!("User models config: {}", reg.user_file().display());
                }
            }
        }
    }

    Ok(())
}

fn print_ipc(res: Result<st_ipc::IpcResponse, st_ipc::IpcError>) {
    match res {
        Ok(r) => {
            println!("{}", serde_json::to_string_pretty(&r).unwrap_or(r.message));
        }
        Err(e) => {
            eprintln!("IPC error (is Speech-Translate running?): {e}");
            std::process::exit(1);
        }
    }
}
