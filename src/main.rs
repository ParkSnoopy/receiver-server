//! A command-line server that receives files without serving the destination directory.

mod tls;
mod upload;

use std::{
    io::{
        self,
        Write,
    },
    net::SocketAddr,
    path::PathBuf,
    time::Duration,
};

use axum_server::{
    Server,
    tls_openssl::OpenSSLAcceptor,
};
use clap::Parser;
use tokio::net::TcpListener;

#[derive(Debug, Parser)]
#[command(version, about)]
struct Args {
    /// Port to listen on. Use 0 to pick a free port.
    #[arg(default_value_t = 8000)]
    port: u16,

    /// Local IP address or hostname to bind.
    #[arg(short, long, default_value = "0.0.0.0")]
    bind: String,

    /// Existing destination directory.
    #[arg(short, long, default_value = ".")]
    directory: PathBuf,

    /// Maximum bytes per file. Omit this option for no server size limit.
    #[arg(long, value_name = "BYTES")]
    max_bytes: Option<u64>,

    /// Enable HTTPS and generate a self-signed certificate.
    #[arg(long)]
    https: bool,
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args = Args::parse();
    let directory = args.directory.canonicalize()?;
    if !directory.is_dir() {
        return Err(io::Error::new(
            io::ErrorKind::NotADirectory,
            directory.display().to_string(),
        )
        .into());
    }
    let listener = TcpListener::bind((args.bind.as_str(), args.port)).await?;
    let address = listener.local_addr()?;
    let tls = args.https.then(|| tls::configure(&args.bind)).transpose()?;
    let scheme = if tls.is_some() { "https" } else { "http" };

    {
        let mut stdout = io::stdout().lock();
        if !address.ip().is_loopback() {
            writeln!(
                stdout,
                "Warning: anyone who can connect can upload. Use a trusted network."
            )?;
        }
        writeln!(stdout, "Destination: {}", directory.display())?;
        if let Some((_, certificate)) = &tls {
            writeln!(stdout, "Certificate: {}", certificate.path().display())?;
        }
        writeln!(stdout, "Listening on {scheme}://{address}")?;
        stdout.flush()?;
    }

    let app = upload::router(directory, args.max_bytes).into_make_service();
    let mut server = Server::<SocketAddr>::from_listener(listener).http1_only();
    server
        .http_builder()
        .http1()
        .header_read_timeout(Duration::from_secs(30));
    let handle = axum_server::Handle::new();
    let server = server.handle(handle.clone());
    tokio::spawn(async move {
        if tokio::signal::ctrl_c().await.is_ok() {
            handle.graceful_shutdown(Some(Duration::from_secs(5)));
        }
    });
    if let Some((config, _certificate)) = tls {
        server
            .acceptor(OpenSSLAcceptor::new(config))
            .serve(app)
            .await?;
    } else {
        server.serve(app).await?;
    }
    Ok(())
}
