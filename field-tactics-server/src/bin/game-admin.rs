//! `game-admin quiesce|release|status`: talks to the server's admin listener
//! on 127.0.0.1 from inside the container (`docker exec <service> game-admin
//! quiesce`). Plain HTTP/1.1 over a socket, so the image needs nothing else.

use std::io::{self, Read, Write};
use std::net::TcpStream;
use std::process::ExitCode;
use std::time::Duration;

use clap::{Parser, Subcommand};

#[derive(Parser, Debug)]
#[command(
    name = "game-admin",
    version,
    about = "Quiesce or release the game server for a deploy"
)]
struct Args {
    /// The server's admin port (on 127.0.0.1).
    #[arg(long, env = "FIELD_TACTICS_ADMIN_PORT", default_value_t = 9090)]
    port: u16,

    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand, Debug)]
enum Command {
    /// Stop every write and timer; returns once in-flight writes finish.
    Quiesce {
        /// Seconds before it releases itself (1 to 120).
        #[arg(long, default_value_t = 60)]
        ttl: u64,
    },
    /// Lift the quiesce; timers get the paused time back.
    Release,
    /// Report whether the server is quiesced.
    Status,
}

fn main() -> ExitCode {
    let args = Args::parse();
    let (method, path, body) = match args.command {
        Command::Quiesce { ttl } => ("POST", "/admin/quiesce", format!("{{\"ttl_secs\":{ttl}}}")),
        Command::Release => ("POST", "/admin/release", String::new()),
        Command::Status => ("GET", "/admin/status", String::new()),
    };
    match request(args.port, method, path, &body) {
        Ok((status, body)) if (200..300).contains(&status) => {
            println!("{body}");
            ExitCode::SUCCESS
        }
        Ok((status, body)) => {
            eprintln!("game-admin: HTTP {status}: {body}");
            ExitCode::from(1)
        }
        Err(error) => {
            eprintln!("game-admin: {error}");
            ExitCode::from(2)
        }
    }
}

fn request(port: u16, method: &str, path: &str, body: &str) -> io::Result<(u16, String)> {
    let mut stream = TcpStream::connect(("127.0.0.1", port))?;
    // A quiesce waits for in-flight writes, which take milliseconds; this is
    // only a backstop.
    stream.set_read_timeout(Some(Duration::from_secs(30)))?;
    write!(
        stream,
        "{method} {path} HTTP/1.1\r\nHost: 127.0.0.1\r\nContent-Type: application/json\r\n\
         Content-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    )?;
    let mut response = String::new();
    stream.read_to_string(&mut response)?;
    let (head, body) = response.split_once("\r\n\r\n").unwrap_or((&response, ""));
    let status = head
        .split_whitespace()
        .nth(1)
        .and_then(|code| code.parse().ok())
        .ok_or_else(|| io::Error::other("the server sent no HTTP status"))?;
    Ok((status, body.trim().to_string()))
}
