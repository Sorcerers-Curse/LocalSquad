use crate::*;
use if_addrs::{IfAddr, Ifv4Addr};
use std::net::{Ipv4Addr, SocketAddr};
use tokio::{
    io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt},
    net::{TcpListener, TcpStream, UdpSocket},
    sync::Semaphore,
    time::{interval, timeout},
};

fn interfaces() -> Vec<Ifv4Addr> {
    if_addrs::get_if_addrs()
        .unwrap_or_default()
        .into_iter()
        .filter_map(|i| match i.addr {
            IfAddr::V4(a)
                if !a.ip.is_loopback()
                    && (a.ip.is_private() || a.ip.is_link_local())
                    && (1..=32).contains(&a.prefixlen) =>
            {
                Some(a)
            }
            _ => None,
        })
        .collect()
}
fn local(ip: Ipv4Addr) -> bool {
    if cfg!(any(test, debug_assertions)) && ip.is_loopback() {
        return true;
    }
    (ip.is_private() || ip.is_link_local())
        && interfaces().iter().any(|a| {
            let m = u32::MAX << (32 - a.prefixlen);
            u32::from(ip) & m == u32::from(a.ip) & m
                && (a.prefixlen >= 31 || u32::from(ip) != (u32::from(a.ip) | !m))
                && a.ip != ip
        })
}

async fn read_frame(r: &mut (impl AsyncRead + Unpin), buf: &mut [u8]) -> Result<usize> {
    let n = r.read_u16().await? as usize;
    ensure!(n > 0 && n <= buf.len());
    r.read_exact(&mut buf[..n]).await?;
    Ok(n)
}
async fn write_frame(w: &mut (impl AsyncWrite + Unpin), data: &[u8]) -> Result<()> {
    w.write_u16(data.len().try_into()?).await?;
    w.write_all(data).await?;
    Ok(())
}

async fn handshake(
    s: &mut TcpStream,
    me: &Identity,
    out: bool,
) -> Result<(String, snow::TransportState)> {
    let builder = snow::Builder::new(PATTERN.parse()?)
        .local_private_key(&me.secret)?
        .prologue(b"svyaz-lan/1")?;
    let mut noise = if out {
        builder.build_initiator()?
    } else {
        builder.build_responder()?
    };
    let mut buf = [0; 512];
    while !noise.is_handshake_finished() {
        if noise.is_my_turn() {
            let len = noise.write_message(&[], &mut buf)?;
            write_frame(s, &buf[..len]).await?;
        } else {
            let len = read_frame(s, &mut buf).await?;
            noise.read_message(&buf[..len], &mut [0; 512])?;
        }
    }
    let id = hex::encode(noise.get_remote_static().context("Missing peer key")?);
    ensure!(id != me.id);
    Ok((id, noise.into_transport_mode()?))
}

async fn session(mut s: TcpStream, app: Shared, out: bool, expected: Option<String>) -> Result<()> {
    let ip = s.peer_addr()?.ip().to_string();
    s.set_nodelay(true)?;
    let (id, transport) =
        timeout(Duration::from_secs(5), handshake(&mut s, &app.me, out)).await??;
    if let Some(expected) = expected {
        ensure!(expected == id)
    }
    let (tx, mut rx) = mpsc::channel::<Wire>(48);
    {
        let mut c = app.lock();
        ensure!(!c.links.contains_key(&id) && !c.name.is_empty());
        let trusted = c.db.trusted(&id)?;
        tx.try_send(Wire::Hello {
            name: c.name.clone(),
            trusted,
            files: true,
        })?;
        c.links.insert(
            id.clone(),
            Link {
                tx,
                ip,
                name: String::new(),
                trusted,
                remote: false,
                files: false,
                cursor: 0,
            },
        );
    }
    let transport = Mutex::new(transport);
    let (mut r, mut w) = s.split();
    let reader = async {
        let mut ciphertext = vec![0; 65535];
        let mut plain = vec![0; 65535];
        let mut start = Instant::now();
        let mut count = 0;
        loop {
            let n = timeout(Duration::from_secs(18), read_frame(&mut r, &mut ciphertext)).await??;
            if start.elapsed() >= Duration::from_secs(1) {
                start = Instant::now();
                count = 0
            }
            count += 1;
            ensure!(count <= 300);
            let len = transport
                .lock()
                .unwrap()
                .read_message(&ciphertext[..n], &mut plain)?;
            let wire: Wire = serde_json::from_slice(&plain[..len])?;
            app.lock().incoming(&app.me.id, &id, wire)?;
        }
        #[allow(unreachable_code)]
        Ok::<(), anyhow::Error>(())
    };
    let writer = async {
        let mut buf = vec![0; 65535];
        let mut beats = interval(Duration::from_secs(5));
        loop {
            let packet = tokio::select! {msg=rx.recv()=>msg.context("Channel closed")?,_=beats.tick()=>Wire::Ping};
            let data = serde_json::to_vec(&packet)?;
            ensure!(data.len() < 65519);
            let n = transport.lock().unwrap().write_message(&data, &mut buf)?;
            timeout(Duration::from_secs(10), write_frame(&mut w, &buf[..n])).await??;
        }
        #[allow(unreachable_code)]
        Ok::<(), anyhow::Error>(())
    };
    let outcome = tokio::select! {v=reader=>v,v=writer=>v};
    let mut core = app.lock();
    core.links.remove(&id);
    core.contacts(&app.me.id)?;
    outcome
}

async fn dial(app: Shared, addr: SocketAddr, expected: Option<String>) -> Result<()> {
    let permit = app.slots.clone().try_acquire_owned()?;
    let s = timeout(Duration::from_secs(4), TcpStream::connect(addr)).await??;
    // Keep the connection budget bounded even for idle or unauthenticated peers.
    let _permit = permit;
    session(s, app, true, expected).await
}
pub fn connect(app: Shared, ip: &str) -> Result<()> {
    let ip: Ipv4Addr = ip.trim().parse().context("err.ip")?;
    ensure!(local(ip), "err.subnet");
    let mut port = app.port;
    if cfg!(debug_assertions) {
        if let Ok(p) = std::env::var("SVYAZ_TEST_DEST") {
            port = p.parse()?
        }
    }
    tokio::spawn(async move {
        if dial(app.clone(), (ip, port).into(), None).await.is_err()
            && !app.lock().links.values().any(|l| l.ip == ip.to_string())
        {
            app.lock().emit(json!({"type":"error","key":"err.connect"}))
        }
    });
    Ok(())
}

pub async fn start(app: Shared) -> Result<()> {
    start_on(app, None).await
}
// A fixed loopback destination lets tests use two independent ephemeral ports.
async fn start_on(app: Shared, test_dest: Option<u16>) -> Result<()> {
    let bind_ip = if test_dest.is_some() {
        Ipv4Addr::LOCALHOST
    } else {
        Ipv4Addr::UNSPECIFIED
    };
    let tcp = TcpListener::bind((bind_ip, app.port)).await?;
    let udp = UdpSocket::bind((bind_ip, app.port)).await?;
    let port = test_dest.unwrap_or(app.port);
    udp.set_broadcast(true)?;
    let a = app.clone();
    tokio::spawn(async move {
        while let Ok((s, addr)) = tcp.accept().await {
            if let SocketAddr::V4(v) = addr {
                if !local(*v.ip()) {
                    continue;
                }
                if let Ok(permit) = a.slots.clone().try_acquire_owned() {
                    let a = a.clone();
                    tokio::spawn(async move {
                        let _permit = permit;
                        let _ = session(s, a, false, None).await;
                    });
                }
            }
        }
    });
    tokio::spawn(async move {
        let mut buf = [0; 100];
        let mut timer = interval(Duration::from_secs(4));
        let beacon = format!("SVYAZ1 {}", app.me.id);
        let mut seen = std::collections::HashSet::new();
        loop {
            tokio::select! {
             _=timer.tick()=>{
                seen.clear();
                if app.lock().name.is_empty(){continue}
                if test_dest.is_some(){
                  let _=udp.send_to(beacon.as_bytes(),(Ipv4Addr::LOCALHOST,port)).await;
                  continue
                }
                let mut targets=std::collections::HashSet::new();
                for a in interfaces(){
                   let b=Ipv4Addr::from(u32::from(a.ip)| !(u32::MAX << (32-a.prefixlen)));
                   if a.prefixlen<31 {targets.insert(b);}
                }
                for b in targets {let _=udp.send_to(beacon.as_bytes(),(b,port)).await;}
             }
             packet=udp.recv_from(&mut buf)=>{
                let Ok((71,SocketAddr::V4(addr)))=packet else {continue};
                if addr.port()!=port || !buf.starts_with(b"SVYAZ1 "){continue}
                let Ok(id)=std::str::from_utf8(&buf[7..71]) else{continue};
                if !valid(id,64) || id<=app.me.id.as_str() || seen.len()>=64 || seen.contains(addr.ip()){continue}
                {let c=app.lock(); if c.name.is_empty() || c.links.contains_key(id){continue}}
                if !local(*addr.ip()){continue}
                seen.insert(*addr.ip());
                tokio::spawn(dial(app.clone(),addr.into(),Some(id.into())));
             }
            }
        }
    });
    Ok(())
}
pub fn budget() -> Arc<Semaphore> {
    Arc::new(Semaphore::new(48))
}

#[cfg(test)]
mod tests {
    use super::*;
    fn node(name: &str) -> Result<Shared> {
        let port = std::net::TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?
            .local_addr()?
            .port();
        let (db, me, _) = db::Db::open(std::path::Path::new(":memory:"))?;
        Ok(Arc::new(App {
            me,
            port,
            host: String::new(),
            slots: budget(),
            token: String::new(),
            core: Mutex::new(Core {
                name: name.into(),
                db,
                ui: None,
                links: HashMap::new(),
                exit_at: Instant::now(),
            }),
        }))
    }
    async fn until(mut condition: impl FnMut() -> bool) {
        timeout(Duration::from_secs(12), async {
            while !condition() {
                tokio::time::sleep(Duration::from_millis(25)).await
            }
        })
        .await
        .expect("test timed out")
    }
    #[tokio::test]
    async fn discovery_pair_queue_and_ack() -> Result<()> {
        let a = node("Олег")?;
        let b = node("Алексей")?;
        start_on(a.clone(), Some(b.port)).await?;
        start_on(b.clone(), Some(a.port)).await?;
        until(|| {
            a.lock()
                .links
                .get(&b.me.id)
                .is_some_and(|l| l.name == "Алексей")
                && b.lock()
                    .links
                    .get(&a.me.id)
                    .is_some_and(|l| l.name == "Олег")
        })
        .await;
        assert!(a
            .lock()
            .command(&a, json!({"type":"send","peer":b.me.id,"text":"blocked"}))
            .is_err());
        a.lock()
            .command(&a, json!({"type":"trust","peer":b.me.id,"yes":true}))?;
        assert!(a
            .lock()
            .command(&a, json!({"type":"signal","peer":b.me.id,"data":null}))
            .is_err());
        b.lock()
            .command(&b, json!({"type":"trust","peer":a.me.id,"yes":true}))?;
        until(|| a.lock().links[&b.me.id].ready() && b.lock().links[&a.me.id].ready()).await;
        for n in 0..12 {
            a.lock().command(
                &a,
                json!({"type":"send","peer":b.me.id,"text":format!("Тест {n}")}),
            )?;
        }
        until(|| a.lock().db.page(&b.me.id, 0, true).unwrap().is_empty()).await;
        let history = b.lock().db.page(&a.me.id, i64::MAX, false)?;
        assert_eq!(history.len(), 12);
        assert_eq!(history[11].text, "Тест 11");
        b.lock()
            .command(&b, json!({"type":"trust","peer":a.me.id,"yes":false}))?;
        until(|| !a.lock().links[&b.me.id].ready()).await;
        Ok(())
    }
}
