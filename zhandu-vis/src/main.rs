mod data;
mod latest;
mod preview;
use clap::Parser;
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr},
    path::PathBuf,
    sync::{Arc, Mutex},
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
    /// Bind IP address (or localhost); use 0.0.0.0 for all IPv4 interfaces
    #[arg(long, default_value = "127.0.0.1", value_parser = parse_host)]
    host: IpAddr,
    /// Listening port; 0 chooses an available port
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
    refresh_metadata: bool,
    #[serde(default)]
    refresh: bool,
    #[serde(default)]
    top: bool,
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
    preview: Option<Value>,
    revision: u64,
}
fn parse_host(value: &str) -> Result<IpAddr, String> {
    if value.eq_ignore_ascii_case("localhost") {
        Ok(Ipv4Addr::LOCALHOST.into())
    } else {
        value
            .parse()
            .map_err(|_| "Use an IPv4/IPv6 bind address or localhost".into())
    }
}

fn browser_address(mut address: SocketAddr) -> SocketAddr {
    if address.ip().is_unspecified() {
        address.set_ip(if address.is_ipv4() {
            Ipv4Addr::LOCALHOST.into()
        } else {
            Ipv6Addr::LOCALHOST.into()
        });
    }
    address
}

// A wildcard listener must accept the LAN IP/hostname used by the browser, not
// the non-routable bind address. Tokens still protect every data API. Restrict
// loopback listeners to loopback authorities to retain DNS-rebinding protection.
fn request_origin_allowed(address: SocketAddr, host: Option<&str>, origin: Option<&str>) -> bool {
    let Some(host) = host else {
        return false;
    };
    let authority = if host.starts_with('[') {
        host.parse::<SocketAddr>()
            .ok()
            .or_else(|| {
                host.strip_prefix('[')?
                    .strip_suffix(']')?
                    .parse::<Ipv6Addr>()
                    .ok()
                    .map(|ip| SocketAddr::new(ip.into(), 80))
            })
            .map(|a| (a.ip().to_string(), a.port()))
    } else {
        let (name, port) = host.rsplit_once(':').unwrap_or((host, "80"));
        let valid_name = !name.is_empty()
            && name.len() <= 253
            && name.split('.').all(|label| {
                !label.is_empty()
                    && label.len() <= 63
                    && !label.starts_with('-')
                    && !label.ends_with('-')
                    && label
                        .bytes()
                        .all(|c| c.is_ascii_alphanumeric() || c == b'-')
            });
        if valid_name {
            port.parse::<u16>().ok().map(|p| (name.to_owned(), p))
        } else {
            None
        }
    };
    let Some((name, port)) = authority else {
        return false;
    };
    if port != address.port() {
        return false;
    }
    if address.ip().is_loopback()
        && !name.eq_ignore_ascii_case("localhost")
        && name.parse::<IpAddr>().ok() != Some(address.ip())
    {
        return false;
    }
    origin.is_none_or(|value| value.eq_ignore_ascii_case(&format!("http://{host}")))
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
    let server = Server::http(SocketAddr::new(args.host, args.port))?;
    let address = server
        .server_addr()
        .to_ip()
        .ok_or("Missing listening address")?;
    let origin = format!("http://{}", browser_address(address));
    let mut random = [0u8; 32];
    getrandom::fill(&mut random).map_err(|e| format!("Random token: {e}"))?;
    let token: String = random.iter().map(|b| format!("{b:02x}")).collect();
    let url = format!("{origin}/#{token}");
    let state = Arc::new(Mutex::new(State {
        id: 0,
        progress: "Ready".into(),
        result: None,
        preview: None,
        revision: 0,
    }));
    let interrupts = Arc::new(Mutex::new(Vec::<rusqlite::InterruptHandle>::new()));
    let worker_interrupts = Arc::clone(&interrupts);
    // Metadata enrichment never occupies the import/query worker. One active
    // job plus one queued job bounds filesystem concurrency and retained data.
    type MetadataJob = (u64, Value, PathBuf, Vec<(PathBuf, (i64, i64))>, bool);
    let metadata_send = Arc::new(latest::Latest::<MetadataJob>::new());
    let metadata_receive = Arc::clone(&metadata_send);
    let metadata_state = Arc::clone(&state);
    thread::Builder::new()
        .name("zhandu-vis-metadata".into())
        .spawn(move || {
            let pool = rayon::ThreadPoolBuilder::new()
                .num_threads(2)
                .build()
                .unwrap();
            let in_flight=Arc::new(std::sync::atomic::AtomicUsize::new(0));
            let mut cache = std::collections::HashMap::<(PathBuf,(i64,i64)),(u64,std::time::Instant)>::new();
            while let Some((id, mut value, root, jobs, refresh)) = metadata_receive.recv() {
                if metadata_state.lock().unwrap().id != id {continue;}
                cache.retain(|_,(_,time)| time.elapsed()<std::time::Duration::from_secs(60));
                let (done, completions)=std::sync::mpsc::channel();
                let mut remaining=0;
                let mut pending=std::collections::VecDeque::new();
                for (index,(path,identity)) in jobs.iter().enumerate() {
                    let cached=if refresh {None} else {cache.get(&(path.clone(),*identity)).map(|v|v.0)};
                    if let Some(time)=cached {
                        value["files"][index]["modified"]=json!(time);
                        value["files"][index]["metadata_state"]=json!("ready");
                        continue;
                    }
                    remaining+=1;
                    pending.push_back(index);
                }
                let publish=|value:&Value| {
                    let mut state=metadata_state.lock().unwrap();
                    if state.id!=id {return;}
                    let files=value["files"].as_array().unwrap();
                    let ready=files.iter().filter(|f|f["metadata_state"]=="ready").count();
                    let unavailable=files.iter().filter(|f|f["metadata_state"]=="unavailable").count();
                    state.preview=Some(value.clone());state.revision+=1;
                    state.progress=format!("Reading live timestamps · {ready} ready · {} pending · {unavailable} unavailable",files.len()-ready-unavailable);
                };
                publish(&value);
                let mut last=std::time::Instant::now();let mut dirty=false;
                while remaining>0 {
                    if metadata_state.lock().unwrap().id!=id {break;}
                    while in_flight.load(std::sync::atomic::Ordering::Acquire)<2 {
                        let Some(index)=pending.pop_front() else {break;};
                    let done=done.clone();let state=Arc::clone(&metadata_state);
                    let (path,identity)=&jobs[index];
                    let path=path.clone();let root=root.clone();let identity=*identity;
                    let slots=Arc::clone(&in_flight);
                    slots.fetch_add(1,std::sync::atomic::Ordering::AcqRel);
                    pool.spawn(move || {
                        let current=state.lock().unwrap().id;
                        if current!=id {slots.fetch_sub(1,std::sync::atomic::Ordering::Release);return;}
                        #[cfg(debug_assertions)]
                        {
                            let delay_key=if index==0 && std::env::var_os("ZHANDU_VIS_TEST_METADATA_FIRST_DELAY_MS").is_some() {"ZHANDU_VIS_TEST_METADATA_FIRST_DELAY_MS"} else {"ZHANDU_VIS_TEST_METADATA_DELAY_MS"};
                            if let Ok(delay)=std::env::var(delay_key) && let Ok(ms)=delay.parse::<u64>() {
                                thread::sleep(std::time::Duration::from_millis(ms.min(5000)));
                            }
                        }
                        let time=data::live_mtime(&root,&path,identity);
                        let _=done.send((index,time));
                        slots.fetch_sub(1,std::sync::atomic::Ordering::Release);
                    });
                    }
                    match completions.recv_timeout(std::time::Duration::from_millis(50)) {
                        Ok((index,time))=> {
                            remaining-=1;dirty=true;
                            value["files"][index]["modified"]=json!(time);
                            value["files"][index]["metadata_state"]=json!(if time.is_some(){"ready"}else{"unavailable"});
                            if let Some(time)=time {
                                if cache.len()>=2048 && let Some(key)=cache.iter().min_by_key(|(_,v)|v.1).map(|(k,_)|k.clone()) {cache.remove(&key);}
                                cache.insert(jobs[index].clone(),(time,std::time::Instant::now()));
                            }
                        }
                        Err(std::sync::mpsc::RecvTimeoutError::Timeout)=>{},
                        Err(std::sync::mpsc::RecvTimeoutError::Disconnected)=>break,
                    }
                    if dirty && (last.elapsed()>=std::time::Duration::from_millis(250)||remaining==0) {
                        publish(&value);last=std::time::Instant::now();dirty=false;
                    }
                }
                let mut state=metadata_state.lock().unwrap();
                if state.id==id {state.result=Some(json!({"data":value}));state.progress="Ready".into();}
            }
        })?;
    let send = Arc::new(latest::Latest::<Job>::new());
    let receive = Arc::clone(&send);
    let shared = Arc::clone(&state);
    let path = database.clone();
    let worker = thread::Builder::new()
        .name("zhandu-vis-data".into())
        .spawn(move || {
            let mut store: Option<data::Store> = None;
            while let Some(job) = receive.recv() {
                let update = |message: String| {
                    let mut s = shared.lock().unwrap();
                    if s.id == job.id {
                        s.progress = message;
                    }
                };
                let result = (|| -> Result<Value, Box<dyn std::error::Error + Send + Sync>> {
                    let r = job.request;
                    let cancelled = || shared.lock().unwrap().id != job.id;
                    if cancelled() {
                        return Err("Request superseded".into());
                    }
                    let publish = |value: Value| {
                        let mut state = shared.lock().unwrap();
                        if state.id == job.id {
                            state.preview = Some(value);
                            state.revision += 1;
                        }
                    };
                    if r.refresh || store.as_ref().is_none_or(|s| s.snapshot.id != r.snapshot) {
                        store = None;
                        worker_interrupts.lock().unwrap().clear();
                        store = Some(data::Store::import_progress(
                            &path,
                            r.snapshot,
                            &update,
                            &r.metric,
                            &r.kind,
                            &r.owner,
                            &|value| {
                                if r.node == 0 {
                                    publish(value)
                                }
                            },
                            &cancelled,
                            &|connection| {
                                worker_interrupts
                                    .lock()
                                    .unwrap()
                                    .push(connection.get_interrupt_handle())
                            },
                        )?);
                    }
                    let s = store.as_mut().unwrap();
                    if cancelled() {
                        return Err("Request superseded".into());
                    }
                    s.filter(&r.kind, &r.owner, &update)?;
                    update(
                        if r.metadata {
                            "Reading live timestamps for at most 512 large files (2 workers)"
                        } else {
                            "Preparing bounded visualization"
                        }
                        .into(),
                    );
                    if cancelled() {
                        return Err("Request superseded".into());
                    }
                    let value = s.view(r.node, &r.metric, r.files || r.top)?;
                    let mut value = if r.top {
                        s.top_view(value, r.node, &r.metric)?
                    } else {
                        value
                    };
                    if r.metadata {
                        for file in value["files"].as_array_mut().unwrap() {
                            file["metadata_state"] = json!("pending");
                        }
                        publish(value.clone());
                        let jobs = s.metadata_jobs(&value)?;
                        metadata_send.replace((
                            job.id,
                            value,
                            s.snapshot.root_path.clone(),
                            jobs,
                            r.refresh_metadata,
                        ));
                        return Ok(Value::Null);
                    }
                    Ok(value)
                })();
                let mut s = shared.lock().unwrap();
                if s.id == job.id && !matches!(&result,Ok(v) if v.is_null()) {
                    s.result = Some(match result {
                        Ok(v) => json!({"data":v}),
                        Err(e) => json!({"error":e.to_string()}),
                    });
                    s.progress = "Ready".into();
                }
            }
        })?;
    println!("zhandu-vis: {url}\nSource cache is read-only. Press Ctrl-C to stop.");
    if !address.ip().is_loopback() {
        println!(
            "Listening on {address}. For remote access, use the server's reachable IP or hostname with port {} and the same #token. HTTP is unencrypted; use a trusted network or an SSH tunnel.",
            address.port()
        );
    }
    if !args.no_open {
        open_browser(&url);
    }
    let running = Arc::new(std::sync::atomic::AtomicBool::new(true));
    let flag = Arc::clone(&running);
    let stop_state = Arc::clone(&state);
    ctrlc::set_handler(move || {
        flag.store(false, std::sync::atomic::Ordering::Relaxed);
        stop_state.lock().unwrap().id = u64::MAX;
        for handle in interrupts.lock().unwrap().iter() {
            handle.interrupt();
        }
    })?;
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
        if !request_origin_allowed(address, header("Host"), header("Origin")) {
            respond(
                request,
                403,
                "application/json",
                br#"{"error":"Valid host and same origin required"}"#.to_vec(),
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
                        &json!({"id":s.id,"progress":s.progress,"result":s.result,"preview":s.preview,"revision":s.revision}),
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
                        s.id = next;
                        s.progress = "Queued".into();
                        s.result = None;
                        s.preview = None;
                        s.revision = 0;
                        send.replace(Job {
                            id: next,
                            request: r,
                        });
                        (
                            202,
                            "application/json",
                            serde_json::to_vec(&json!({"id":next}))?,
                        )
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
    state.lock().unwrap().id = u64::MAX;
    send.close();
    // A filesystem/OS call may be uninterruptible. Never make Ctrl-C wait
    // indefinitely for a worker; ordinary SQLite work is interrupted above.
    let deadline = std::time::Instant::now() + std::time::Duration::from_millis(250);
    while !worker.is_finished() && std::time::Instant::now() < deadline {
        thread::sleep(std::time::Duration::from_millis(10));
    }
    if worker.is_finished() {
        let _ = worker.join();
    }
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

#[cfg(test)]
mod network_tests {
    use super::*;
    #[test]
    fn host_defaults_and_browser_urls() {
        assert_eq!(
            Args::try_parse_from(["zhandu-vis"]).unwrap().host,
            IpAddr::V4(Ipv4Addr::LOCALHOST)
        );
        assert_eq!(
            parse_host("localhost").unwrap(),
            IpAddr::V4(Ipv4Addr::LOCALHOST)
        );
        assert!(parse_host("https://server").is_err());
        assert_eq!(
            browser_address("0.0.0.0:6174".parse().unwrap()).to_string(),
            "127.0.0.1:6174"
        );
        assert_eq!(
            browser_address("[::]:6174".parse().unwrap()).to_string(),
            "[::1]:6174"
        );
    }
    #[test]
    fn loopback_rejects_foreign_hosts_and_origins() {
        let bind = "127.0.0.1:6174".parse().unwrap();
        assert!(request_origin_allowed(
            bind,
            Some("localhost:6174"),
            Some("http://localhost:6174")
        ));
        assert!(!request_origin_allowed(
            bind,
            Some("evil.example:6174"),
            None
        ));
        assert!(!request_origin_allowed(
            bind,
            Some("127.0.0.1:6174"),
            Some("https://evil.example")
        ));
    }
    #[test]
    fn network_hosts_require_valid_authority_and_same_origin() {
        let bind = "0.0.0.0:6174".parse().unwrap();
        for host in [
            "192.168.1.12:6174",
            "disk-server.local:6174",
            "localhost:6174",
        ] {
            assert!(request_origin_allowed(
                bind,
                Some(host),
                Some(&format!("http://{host}"))
            ));
            assert!(request_origin_allowed(bind, Some(host), None));
            assert!(!request_origin_allowed(
                bind,
                Some(host),
                Some("http://elsewhere:6174")
            ));
        }
        for host in [
            "server:80",
            "user@server:6174",
            "server/path:6174",
            "server:6174/",
            "server:6174#x",
            "server:6174,evil",
            "-bad:6174",
            "",
        ] {
            assert!(!request_origin_allowed(bind, Some(host), None), "{host}");
        }
        assert!(request_origin_allowed(
            "[::]:80".parse().unwrap(),
            Some("[::1]"),
            Some("http://[::1]")
        ));
        assert!(!request_origin_allowed(bind, None, None));
        assert!(!request_origin_allowed(
            bind,
            Some("server:6174"),
            Some("null")
        ));
        assert!(request_origin_allowed(
            "[::]:6174".parse().unwrap(),
            Some("[2001:db8::1]:6174"),
            Some("http://[2001:db8::1]:6174")
        ));
    }
}
