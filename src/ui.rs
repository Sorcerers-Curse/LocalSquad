use crate::*;
use axum::{
    extract::{
        ws::{Message, WebSocket, WebSocketUpgrade},
        State,
    },
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    routing::get,
    Router,
};
use tokio::time::{interval, timeout};

fn asset(kind: &'static str, data: &'static str) -> impl IntoResponse {
    ([("content-type",kind),("cache-control","no-store"),("x-content-type-options","nosniff"),("referrer-policy","no-referrer"),("content-security-policy","default-src 'none'; script-src 'self'; style-src 'self' 'unsafe-inline'; img-src 'self' data:; connect-src 'self' ws://127.0.0.1:*; media-src 'self' blob:; frame-ancestors 'none'; base-uri 'none'; form-action 'none'; object-src 'none'")],data)
}
async fn upgrade(State(a): State<Shared>, h: HeaderMap, ws: WebSocketUpgrade) -> Response {
    let origin = format!("http://{}", a.host);
    if h.get("host").and_then(|v| v.to_str().ok()) != Some(a.host.as_str())
        || h.get("origin").and_then(|v| v.to_str().ok()) != Some(origin.as_str())
    {
        return StatusCode::FORBIDDEN.into_response();
    }
    ws.max_message_size(60000).on_upgrade(move |s| client(a, s))
}
async fn client(a: Shared, mut socket: WebSocket) {
    let Ok(Some(Ok(Message::Text(token)))) = timeout(Duration::from_secs(5), socket.recv()).await
    else {
        return;
    };
    if token.as_str() != a.token {
        return;
    }
    let languages = i18n::packet();
    let (tx, mut rx) = mpsc::channel::<Value>(256);
    {
        let mut c = a.lock();
        if c.ui.is_some() {
            return;
        }
        c.ui = Some(tx);
        c.emit(languages);
        if let Err(e) = c.contacts(&a.me.id) {
            c.emit(json!({"type":"error","key":i18n::error_key(&e)}))
        }
    }
    let mut ping = interval(Duration::from_secs(10));
    let mut last = Instant::now();
    loop {
        let output = tokio::select! {
          incoming=socket.recv()=>{
            last=Instant::now();
            match incoming{
              Some(Ok(Message::Text(s)))=>{
                 if let Ok(v)=serde_json::from_str::<Value>(&s){
                   let mut c=a.lock();
                   if let Err(e)=c.command(&a,v){c.emit(json!({"type":"error","key":i18n::error_key(&e)}))}
                 }
              }
              Some(Ok(Message::Pong(_)))=>{},
              _=>break
            }
            continue
          }
          Some(v)=rx.recv()=>Message::Text(v.to_string().into()),
          _=ping.tick()=>{
            if last.elapsed()>Duration::from_secs(40){break}
            Message::Ping(Default::default())
          }
        };
        if !matches!(
            timeout(Duration::from_secs(10), socket.send(output)).await,
            Ok(Ok(()))
        ) {
            break;
        }
    }
    let mut c = a.lock();
    c.ui = None;
    c.exit_at = Instant::now() + Duration::from_secs(6);
}
pub async fn serve(a: Shared, listener: tokio::net::TcpListener) -> Result<()> {
    let router = Router::new()
        .route(
            "/",
            get(|| async { asset("text/html; charset=utf-8", include_str!("../ui/index.html")) }),
        )
        .route(
            "/app.js",
            get(|| async {
                asset(
                    "text/javascript; charset=utf-8",
                    concat!(
                        "\"use strict\";\nconst builtinEnglish = ",
                        include_str!("../locales/en.json"),
                        ";\n",
                        include_str!("../ui/i18n.js"),
                        "\n",
                        include_str!("../ui/app.js"),
                        "\n",
                        include_str!("../ui/call.js")
                    ),
                )
            }),
        )
        .route(
            "/pcm.js",
            get(|| async {
                asset(
                    "text/javascript; charset=utf-8",
                    include_str!("../ui/pcm.js"),
                )
            }),
        )
        .route(
            "/style.css",
            get(|| async { asset("text/css; charset=utf-8", include_str!("../ui/style.css")) }),
        )
        .route("/ws", get(upgrade))
        .with_state(a.clone());
    launch(&format!("http://{}/#{}", a.host, a.token))?;
    tokio::select! {
      r=axum::serve(listener,router).into_future()=>r?,
      _=async{loop{
           tokio::time::sleep(Duration::from_secs(1)).await;
           let c=a.lock(); if c.ui.is_none() && Instant::now()>=c.exit_at{break}
      }}=>{}
    }
    Ok(())
}
use std::future::IntoFuture;
#[cfg(windows)]
fn launch(url: &str) -> Result<()> {
    use std::process::Command;
    for exe in [
        r"Microsoft\Edge\Application\msedge.exe",
        r"Google\Chrome\Application\chrome.exe",
    ] {
        for base in ["ProgramFiles(x86)", "ProgramFiles", "LOCALAPPDATA"] {
            if let Some(dir) = std::env::var_os(base) {
                let file = std::path::PathBuf::from(dir).join(exe);
                if file.is_file()
                    && Command::new(file)
                        .arg(format!("--app={url}"))
                        .arg("--window-size=1160,780")
                        .spawn()
                        .is_ok()
                {
                    return Ok(());
                }
            }
        }
    }
    anyhow::bail!("err.browser")
}
#[cfg(not(windows))]
fn launch(url: &str) -> Result<()> {
    println!("{url}");
    Ok(())
}
#[cfg(windows)]
pub fn error(s: &str) {
    use windows_sys::Win32::UI::WindowsAndMessaging::*;
    let w: Vec<u16> = s.encode_utf16().chain([0]).collect();
    let title: Vec<u16> = "LocalSquad".encode_utf16().chain([0]).collect();
    unsafe {
        MessageBoxW(
            std::ptr::null_mut(),
            w.as_ptr(),
            title.as_ptr(),
            MB_ICONERROR,
        );
    }
}
#[cfg(not(windows))]
pub fn error(s: &str) {
    eprintln!("{s}")
}
