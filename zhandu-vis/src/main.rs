mod data;
use clap::Parser;
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    path::PathBuf,
    sync::{Arc, Mutex, mpsc},
    thread,
};
use tiny_http::{Header, Response, Server, StatusCode};

#[derive(Parser)]
#[command(
    version,
    about = "Explore zhandu caches with eight browser lenses; never modifies the source cache"
)]
struct Args {
    /// Existing zhandu scan database (defaults to the platform's zhandu cache)
    #[arg(long)]
    database: Option<PathBuf>,
    /// Loopback port; 0 chooses an available port
    #[arg(long, default_value_t = 0)]
    port: u16,
    /// Print the URL without opening a browser
    #[arg(long)]
    no_open: bool,
}
#[derive(Deserialize)]
struct ViewRequest {
    snapshot: i64,
    #[serde(default)]
    node: i64,
    #[serde(default = "all")]
    kind: String,
    #[serde(default)]
    owner: String,
    #[serde(default = "allocated")]
    metric: String,
    #[serde(default)]
    files: bool,
    #[serde(default)]
    metadata: bool,
    #[serde(default)]
    refresh: bool,
}
fn all() -> String {
    "all".into()
}
fn allocated() -> String {
    "allocated".into()
}
struct Job {
    id: u64,
    request: ViewRequest,
}
struct State {
    id: u64,
    progress: String,
    result: Option<Value>,
}
fn main() -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let args = Args::parse();
    let database = args
        .database
        .or_else(data::default_database)
        .ok_or("No default cache path; pass --database")?;
    // Fail helpfully without creating a source database.
    data::snapshots(&database).map_err(|e| {
        format!(
            "{}: {e}. Scan with zhandu first, or pass --database.",
            database.display()
        )
    })?;
    let server = Server::http(("127.0.0.1", args.port))?;
    let address = server
        .server_addr()
        .to_ip()
        .ok_or("Missing loopback address")?;
    let origin = format!("http://{address}");
    let mut random = [0u8; 32];
    getrandom::fill(&mut random).map_err(|e| format!("Random token: {e}"))?;
    let token: String = random.iter().map(|b| format!("{b:02x}")).collect();
    let url = format!("{origin}/#{token}");
    let state = Arc::new(Mutex::new(State {
        id: 0,
        progress: "Ready".into(),
        result: None,
    }));
    let (send, receive) = mpsc::sync_channel::<Job>(1);
    let shared = Arc::clone(&state);
    let path = database.clone();
    let worker = thread::Builder::new()
        .name("zhandu-vis-data".into())
        .spawn(move || {
            let mut store: Option<data::Store> = None;
            for job in receive {
                let update = |message: String| {
                    let mut s = shared.lock().unwrap();
                    if s.id == job.id {
                        s.progress = message;
                    }
                };
                let result = (|| -> Result<Value, Box<dyn std::error::Error + Send + Sync>> {
                    let r = job.request;
                    if r.refresh || store.as_ref().is_none_or(|s| s.snapshot.id != r.snapshot) {
                        store = None;
                        store = Some(data::Store::import(&path, r.snapshot, &update)?);
                    }
                    let s = store.as_mut().unwrap();
                    s.filter(&r.kind, &r.owner, &update)?;
                    update(
                        if r.metadata {
                            "Reading live timestamps for at most 512 large files (2 workers)"
                        } else {
                            "Preparing bounded visualization"
                        }
                        .into(),
                    );
                    s.view(r.node, &r.metric, r.files, r.metadata)
                })();
                let mut s = shared.lock().unwrap();
                if s.id == job.id {
                    s.result = Some(match result {
                        Ok(v) => json!({"data":v}),
                        Err(e) => json!({"error":e.to_string()}),
                    });
                    s.progress = "Ready".into();
                }
            }
        })?;
    println!("zhandu-vis: {url}\nSource cache is read-only. Press Ctrl-C to stop.");
    if !args.no_open {
        open_browser(&url);
    }
    let running = Arc::new(std::sync::atomic::AtomicBool::new(true));
    let flag = Arc::clone(&running);
    ctrlc::set_handler(move || flag.store(false, std::sync::atomic::Ordering::Relaxed))?;
    let mut next = 0;
    while running.load(std::sync::atomic::Ordering::Relaxed) {
        let Some(mut request) = server.recv_timeout(std::time::Duration::from_millis(100))? else {
            continue;
        };
        let header = |name: &'static str| {
            request
                .headers()
                .iter()
                .find(|h| h.field.equiv(name))
                .map(|h| h.value.as_str())
        };
        if header("Host") != Some(address.to_string().as_str())
            || header("Origin").is_some_and(|v| v != origin)
        {
            respond(
                request,
                403,
                "application/json",
                br#"{"error":"Loopback origin required"}"#.to_vec(),
            );
            continue;
        }
        let route = request.url().to_string();
        let method = request.method().as_str().to_string();
        if route.starts_with("/api/")
            && header("Authorization") != Some(format!("Bearer {token}").as_str())
        {
            respond(
                request,
                403,
                "application/json",
                br#"{"error":"Open the complete URL printed by zhandu-vis"}"#.to_vec(),
            );
            continue;
        }
        let (status, mime, body) = match (method.as_str(), route.as_str()) {
            ("GET", "/") => (
                200,
                "text/html; charset=utf-8",
                include_bytes!("../web/index.html").to_vec(),
            ),
            ("GET", "/app.js") => (
                200,
                "text/javascript",
                include_bytes!("../web/app.js").to_vec(),
            ),
            ("GET", "/layouts.js") => (
                200,
                "text/javascript",
                include_bytes!("../web/layouts.js").to_vec(),
            ),
            ("GET", "/voronoi-worker.js") => (
                200,
                "text/javascript",
                include_bytes!("../web/voronoi-worker.js").to_vec(),
            ),
            ("GET", "/vendor.js") => (
                200,
                "text/javascript",
                include_bytes!("../web/vendor.js").to_vec(),
            ),
            ("GET", "/style.css") => (200, "text/css", include_bytes!("../web/style.css").to_vec()),
            ("GET", "/api/snapshots") => match data::snapshots(&database) {
                Ok(v) => (200, "application/json", serde_json::to_vec(&v)?),
                Err(e) => (
                    400,
                    "application/json",
                    serde_json::to_vec(&json!({"error":e.to_string()}))?,
                ),
            },
            ("GET", "/api/result") => {
                let s = state.lock().unwrap();
                (
                    200,
                    "application/json",
                    serde_json::to_vec(
                        &json!({"id":s.id,"progress":s.progress,"result":s.result}),
                    )?,
                )
            }
            ("POST", "/api/view") => {
                let mut body = Vec::new();
                use std::io::Read;
                let read = request.as_reader().take(4097).read_to_end(&mut body);
                match read.and_then(|_| {
                    serde_json::from_slice::<ViewRequest>(&body).map_err(std::io::Error::other)
                }) {
                    Ok(r)
                        if body.len() <= 4096
                            && ["all", "uid", "gid"].contains(&r.kind.as_str())
                            && ["allocated", "apparent"].contains(&r.metric.as_str())
                            && r.node >= 0 =>
                    {
                        next += 1;
                        // The server is responsive while one bounded data worker runs.
                        let mut s = state.lock().unwrap();
                        match send.try_send(Job {
                            id: next,
                            request: r,
                        }) {
                            Ok(()) => {
                                s.id = next;
                                s.progress = "Queued".into();
                                s.result = None;
                                (
                                    202,
                                    "application/json",
                                    serde_json::to_vec(&json!({"id":next}))?,
                                )
                            }
                            Err(_) => (
                                429,
                                "application/json",
                                br#"{"error":"Viewer busy; retry shortly"}"#.to_vec(),
                            ),
                        }
                    }
                    _ => (
                        400,
                        "application/json",
                        br#"{"error":"Invalid view request"}"#.to_vec(),
                    ),
                }
            }
            _ => (
                404,
                "application/json",
                br#"{"error":"Not found"}"#.to_vec(),
            ),
        };
        respond(request, status, mime, body);
    }
    drop(send);
    let _ = worker.join();
    Ok(())
}
fn respond(request: tiny_http::Request, status: u16, mime: &str, body: Vec<u8>) {
    let mut response = Response::from_data(body).with_status_code(StatusCode(status));
    for (name, value) in [
        ("Content-Type", mime),
        ("Cache-Control", "no-store"),
        ("X-Content-Type-Options", "nosniff"),
        ("Referrer-Policy", "no-referrer"),
        (
            "Content-Security-Policy",
            "default-src 'self'; script-src 'self'; style-src 'self' 'unsafe-inline'; connect-src 'self'; worker-src 'self'; img-src 'self' data:; frame-ancestors 'none'; base-uri 'none'; form-action 'none'",
        ),
    ] {
        response.add_header(Header::from_bytes(name, value).unwrap());
    }
    let _ = request.respond(response);
}
fn open_browser(url: &str) {
    #[cfg(target_os = "macos")]
    let result = std::process::Command::new("open").arg(url).spawn();
    #[cfg(all(unix, not(target_os = "macos")))]
    let result = std::process::Command::new("xdg-open").arg(url).spawn();
    #[cfg(windows)]
    let result = std::process::Command::new("rundll32")
        .args(["url.dll,FileProtocolHandler", url])
        .spawn();
    if let Err(e) = result {
        eprintln!("Could not open browser ({e}); open the printed URL manually.");
    }
}
