//! Serves the anagrams page and search API.

use anagrams::Dictionary;
use anagrams_server::{AppState, Assets, leptos_options, router};
use clap::Parser;
use std::net::{IpAddr, SocketAddr};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;
use tokio::net::TcpListener;
use tokio::sync::Semaphore;

#[derive(Parser, Debug)]
#[command(name = "anagrams_server", version = build_info::PROGRAM_VERSION)]
struct Args {
    /// Address to listen on.
    #[arg(long, default_value = "0.0.0.0")]
    address: IpAddr,
    /// Port to listen on. 0 asks the OS for a free port.
    #[arg(long, default_value_t = 3000)]
    port: u16,
    /// Dictionary file of whitespace-separated Russian words.
    #[arg(long, default_value = "dict.utf8")]
    dict: PathBuf,
    /// Maximum search time, in milliseconds (at most one hour).
    #[arg(long, default_value_t = 5000)]
    search_timeout_ms: u64,
    /// Maximum number of matches in one response.
    #[arg(long, default_value_t = 2000)]
    max_matches: usize,
    /// How many searches may run at once. Defaults to the number of CPUs.
    #[arg(long)]
    max_concurrent_searches: Option<usize>,
}

fn main() {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info")),
        )
        .init();
    if let Err(error) = run() {
        eprintln!("error: {error}");
        std::process::exit(1);
    }
}

#[tokio::main]
async fn run() -> Result<(), Box<dyn std::error::Error>> {
    let args = Args::parse();
    if args.search_timeout_ms > 3_600_000 {
        return Err("search timeout must be at most 3600000 milliseconds".into());
    }
    if args.max_matches == 0 {
        return Err("max matches must be at least 1".into());
    }
    if args.max_concurrent_searches == Some(0) {
        return Err("max concurrent searches must be at least 1".into());
    }
    let dict = resolve_dict(&args.dict);
    let dictionary = Dictionary::load(&dict)?;
    let workers = args.max_concurrent_searches.unwrap_or_else(|| {
        std::thread::available_parallelism()
            .map(|count| count.get())
            .unwrap_or(1)
    });
    let state = AppState {
        options: leptos_options(),
        dictionary: Arc::new(dictionary),
        searches: Arc::new(Semaphore::new(workers)),
        timeout: Duration::from_millis(args.search_timeout_ms),
        max_matches: args.max_matches,
        assets: embedded_assets(),
    };
    let app = router(state);
    let listener = TcpListener::bind(SocketAddr::from((args.address, args.port))).await?;
    let addr = listener.local_addr()?;
    // Printed without a tracing prefix so tests can find the address.
    eprintln!("listening on http://{addr}");
    tracing::info!("listening on http://{addr}");
    axum::serve(listener, app)
        .with_graceful_shutdown(shutdown())
        .await?;
    Ok(())
}

fn resolve_dict(path: &Path) -> PathBuf {
    if path.is_file() {
        return path.to_path_buf();
    }
    if let Some(dir) = std::env::var_os("RUNFILES_DIR") {
        let dir = PathBuf::from(dir);
        for candidate in [
            dir.join(path),
            dir.join("_main").join(path),
            dir.join("anagrams").join(path),
        ] {
            if candidate.is_file() {
                return candidate;
            }
        }
    }
    path.to_path_buf()
}

fn embedded_assets() -> Assets {
    #[cfg(feature = "embed_assets")]
    {
        Assets {
            js: include_bytes!(env!("ANAGRAMS_APP_JS")),
            wasm: include_bytes!(env!("ANAGRAMS_APP_WASM")),
        }
    }
    #[cfg(not(feature = "embed_assets"))]
    {
        Assets { js: &[], wasm: &[] }
    }
}

async fn shutdown() {
    let ctrl_c = tokio::signal::ctrl_c();
    #[cfg(unix)]
    {
        use tokio::signal::unix::{SignalKind, signal};
        let mut terminate = signal(SignalKind::terminate()).expect("SIGTERM handler");
        tokio::select! {
            _ = ctrl_c => {}
            _ = terminate.recv() => {}
        }
    }
    #[cfg(not(unix))]
    {
        let _ = ctrl_c.await;
    }
}
