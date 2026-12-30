use lowkye::{initialize, rotate_owner, router, App, Store};
use std::{
    path::PathBuf,
    sync::{Arc, Mutex},
};
#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = std::env::args().collect();
    let val = |name: &str| {
        args.iter()
            .position(|x| x == name)
            .and_then(|i| args.get(i + 1))
            .cloned()
    };
    let dir = PathBuf::from(
        val("--data")
            .or_else(|| std::env::var("LOWKYE_DATA").ok())
            .unwrap_or("./data".into()),
    );
    if args.get(1).map(String::as_str) == Some("init") {
        let origin = val("--origin").ok_or("init requires --origin")?;
        let name = val("--owner-name").unwrap_or("owner".into());
        initialize(&dir, &origin, &name)?;
        println!("Initialized. Private owner link is in owner-link.txt inside the data directory; do not share or commit it.");
        return Ok(());
    }
    if args.get(1).map(String::as_str) == Some("rotate-owner") {
        rotate_owner(&dir)?;
        println!("Owner key rotated; all sessions and guest grants revoked. Read the private owner-link.txt on the host.");
        return Ok(());
    }
    if args.get(1).map(String::as_str) != Some("serve") {
        return Err("Usage: lowkye init --origin https://chat.example --owner-name NAME [--data DIR] | lowkye serve [--data DIR] [--bind IP:PORT]".into());
    }
    let bind = val("--bind")
        .or_else(|| std::env::var("LOWKYE_BIND").ok())
        .unwrap_or("127.0.0.1:8080".into());
    let proxy = std::env::var("LOWKYE_PROXY_IP")
        .ok()
        .map(|x| x.parse())
        .transpose()?;
    let app = App {
        store: Arc::new(Mutex::new(Store::open(&dir)?)),
        proxy,
    };
    let listener = tokio::net::TcpListener::bind(&bind).await?;
    println!("lowkye Rust server listening on {bind}");
    axum::serve(
        listener,
        router(app).into_make_service_with_connect_info::<std::net::SocketAddr>(),
    )
    .await?;
    Ok(())
}
