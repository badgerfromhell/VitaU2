//! The Vita's network platform layer (ours, 2026-12-19: LAN play's stage 0,
//! item 203; `tools/research-net/REPORT.md` Q2 and
//! `tools/research-lan/REPORT.md` section 4). The original is a PC game on
//! Winsock; this is the Vita's side under the shared transport
//! (`net_wire`, `net_link`, `net_node`), which speaks `std::net` only.
//!
//! - **The stack** ([`init`]): `SCE_SYSMODULE_NET` loaded, `sceNetInit` on
//!   the port's own pool ([`POOL_BYTES`]) and `sceNetCtlInit`, once, and
//!   only when a network session starts, never at boot: the pool is memory
//!   the game has run short of before (item 193). Once SceNet holds it, it
//!   is never given back; there is no `sceNetTerm`.
//! - **newlib's own init**: the C library's `socket()` and resolver run
//!   `_vita_net_init` on their first call. It mallocs 143,636 bytes and
//!   calls `sceNetInit`; after ours that answers `SCE_NET_ERROR_EBUSY`, and
//!   newlib frees its pool, calls `sceNetCtlInit` (already up, which it
//!   accepts) and goes on. So [`init`] comes before any `std::net` socket,
//!   or newlib's smaller pool is the one the session runs on.
//! - **The address** ([`inet`], [`broadcast`]): IPv4 only, the only family
//!   SceNet has.
//! - **A sleep** ends the link but not the stack: a session notes
//!   [`resumes`] when it opens its sockets and rebuilds them when the count
//!   moves.
//! - **Auto-suspend** held off while a session is open ([`keep_awake`]).
//!
//! Vita-only, used from `main.rs`; the host tools never build it.
#![allow(dead_code)]

use std::io;
use std::net::{Ipv4Addr, SocketAddr, SocketAddrV4, ToSocketAddrs, UdpSocket};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// The pool handed to `sceNetInit`. newlib's lazy init takes 143,636
/// bytes and the vitasdk sample 1 MiB; a session's one or two sockets fit
/// in this without the sample's appetite.
pub const POOL_BYTES: usize = 256 * 1024;

/// `SCE_NET_ERROR_EBUSY`: the stack already up.
const NET_EBUSY: i32 = 0x8041_0110_u32 as i32;
/// `SCE_NETCTL_ERROR_NOT_TERMINATED`: SceNetCtl already up.
const NETCTL_NOT_TERMINATED: i32 = 0x8041_2102_u32 as i32;

/// The console's address on its network, as SceNetCtl reports it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Inet {
    pub ip: [u8; 4],
    pub netmask: [u8; 4],
}

/// Who owns the pool SceNet runs on, once [`init`] has run.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Pool {
    /// Not up yet.
    None,
    /// Ours, [`POOL_BYTES`], at this address.
    Ours(usize),
    /// Someone was first (`SCE_NET_ERROR_EBUSY`): newlib's or a plugin's.
    Theirs,
}

static STACK: Mutex<Pool> = Mutex::new(Pool::None);
static READY: AtomicBool = AtomicBool::new(false);
/// [`crate::sleep_wake::clock_ms`] at the last auto-suspend tick.
static TICKED_AT: AtomicU64 = AtomicU64::new(0);

fn hex(code: i32) -> String {
    format!("0x{:08X}", code as u32)
}

/// Brings the stack up: idempotent, safe from any thread. A failure may be
/// tried again; the pool is kept only once `sceNetInit` has taken it.
pub fn init() -> Result<(), String> {
    if READY.load(Ordering::Acquire) {
        return Ok(());
    }
    let mut stack = STACK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    if READY.load(Ordering::Acquire) {
        return Ok(());
    }
    let loaded = unsafe { vitasdk_sys::sceSysmoduleIsLoaded(vitasdk_sys::SCE_SYSMODULE_NET) };
    if loaded != vitasdk_sys::SCE_SYSMODULE_LOADED as i32 {
        let load = unsafe { vitasdk_sys::sceSysmoduleLoadModule(vitasdk_sys::SCE_SYSMODULE_NET) };
        if load < 0 {
            return Err(format!("SCE_SYSMODULE_NET refused {}", hex(load)));
        }
    }
    if *stack == Pool::None {
        // u64s for SceNet's alignment; a short heap is an error, not an abort.
        let mut pool: Vec<u64> = Vec::new();
        pool.try_reserve_exact(POOL_BYTES / 8)
            .map_err(|_| format!("no {} KiB for the net pool", POOL_BYTES / 1024))?;
        pool.resize(POOL_BYTES / 8, 0);
        let mut param = vitasdk_sys::SceNetInitParam {
            memory: pool.as_mut_ptr().cast(),
            size: POOL_BYTES as i32,
            flags: 0,
        };
        let net = unsafe { vitasdk_sys::sceNetInit(&mut param) };
        if net >= 0 {
            // SceNet keeps it until a `sceNetTerm`, which never comes.
            let held: &'static mut [u64] = Box::leak(pool.into_boxed_slice());
            *stack = Pool::Ours(held.as_ptr() as usize);
        } else if net == NET_EBUSY {
            *stack = Pool::Theirs;
        } else {
            return Err(format!("sceNetInit refused {}", hex(net)));
        }
    }
    let ctl = unsafe { vitasdk_sys::sceNetCtlInit() };
    if ctl < 0 && ctl != NETCTL_NOT_TERMINATED {
        return Err(format!("sceNetCtlInit refused {}", hex(ctl)));
    }
    READY.store(true, Ordering::Release);
    Ok(())
}

/// Whether [`init`] has brought the stack up.
pub fn ready() -> bool {
    READY.load(Ordering::Acquire)
}

/// A dotted address from SceNetCtl's 16-byte C string.
fn dotted(text: [u8; 16]) -> Option<[u8; 4]> {
    let end = text.iter().position(|&b| b == 0).unwrap_or(text.len());
    let addr: Ipv4Addr = std::str::from_utf8(&text[..end]).ok()?.parse().ok()?;
    Some(addr.octets())
}

fn inet_info(code: vitasdk_sys::SceNetCtlInfoType) -> Option<[u8; 4]> {
    let mut info: vitasdk_sys::SceNetCtlInfo = unsafe { std::mem::zeroed() };
    if unsafe { vitasdk_sys::sceNetCtlInetGetInfo(code as i32, &mut info) } < 0 {
        return None;
    }
    // Every member of the union starts at its first byte; read the one asked.
    let text = unsafe {
        if code == vitasdk_sys::SCE_NETCTL_INFO_GET_NETMASK {
            info.netmask
        } else {
            info.ip_address
        }
    };
    // vitasdk-sys's `c_char` is `i8`.
    dotted(text.map(|c| c as u8))
}

/// The console's address and netmask: `None` before [`init`] or unless
/// SceNetCtl says connected.
pub fn inet() -> Option<Inet> {
    if !ready() {
        return None;
    }
    let mut state = 0;
    if unsafe { vitasdk_sys::sceNetCtlInetGetState(&mut state) } < 0
        || state != vitasdk_sys::SCE_NETCTL_STATE_CONNECTED as i32
    {
        return None;
    }
    Some(Inet {
        ip: inet_info(vitasdk_sys::SCE_NETCTL_INFO_GET_IP_ADDRESS)?,
        netmask: inet_info(vitasdk_sys::SCE_NETCTL_INFO_GET_NETMASK)?,
    })
}

/// The subnet's broadcast address: the host bits of `ip` all set.
pub fn broadcast(inet: &Inet) -> [u8; 4] {
    std::array::from_fn(|i| inet.ip[i] | !inet.netmask[i])
}

/// Holds off the console's auto-suspend while a session is open; call once
/// a frame, it ticks once a second. Not the power thread's Keep Screen
/// Awake tick: that one (`SCE_KERNEL_POWER_TICK_DEFAULT`) also keeps the
/// screen from dimming and only while the game plays, where a session idle
/// in a menu must stay connected and the screen is left to the player's
/// own settings.
pub fn keep_awake() {
    let now = crate::sleep_wake::clock_ms().max(1);
    let last = TICKED_AT.load(Ordering::Relaxed);
    if last != 0 && now.saturating_sub(last) < crate::sleep_wake::TICK_MS {
        return;
    }
    TICKED_AT.store(now, Ordering::Relaxed);
    unsafe {
        vitasdk_sys::sceKernelPowerTick(vitasdk_sys::SCE_KERNEL_POWER_TICK_DISABLE_AUTO_SUSPEND)
    };
}

/// The wakes so far (`sleep_wake`'s count): a session's sockets opened at
/// an older count are dead and rebuilt.
pub fn resumes() -> u32 {
    crate::sleep_wake::resumes()
}

/// Waits up to `wait` for `probe` to come back on `socket`, anything else
/// read and dropped; the sender and the milliseconds it took.
fn echo(
    socket: &UdpSocket,
    probe: &[u8],
    wait: Duration,
) -> io::Result<Option<(SocketAddr, u128)>> {
    let started = Instant::now();
    let mut buf = [0u8; 64];
    loop {
        match socket.recv_from(&mut buf) {
            Ok((n, from)) if &buf[..n] == probe => {
                return Ok(Some((from, started.elapsed().as_millis())));
            }
            Ok(_) => {}
            Err(error) if error.kind() == io::ErrorKind::WouldBlock => {
                if started.elapsed() >= wait {
                    return Ok(None);
                }
                std::thread::sleep(Duration::from_millis(1));
            }
            Err(error) => return Err(error),
        }
    }
}

/// The Developer pages' device check: the stack up, the address, a UDP
/// socket as the session opens one (0.0.0.0:0, broadcast, non-blocking), a
/// datagram to itself on 127.0.0.1, one to each broadcast address when
/// connected (told, never a failure: delivery is the network's) and
/// `localhost:9900` through the resolver. One line for the run log, or
/// the first failure with what passed before it. Blocks for up to about
/// 200 ms, longer if the resolver goes to the network.
pub fn self_test() -> Result<String, String> {
    let started = Instant::now();
    let mut line = String::from("net self-test:");
    let fail = |line: &str, what: &str, error: &dyn std::fmt::Display| {
        format!("{line} FAILED at {what}: {error}")
    };
    init().map_err(|error| fail(&line, "init", &error))?;
    match *STACK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
    {
        Pool::Ours(at) => {
            line += &format!(
                " stack up, pool ours {} KiB at 0x{at:08X}",
                POOL_BYTES / 1024
            )
        }
        Pool::Theirs => line += " stack up, pool not ours (EBUSY: another init came first)",
        Pool::None => line += " stack up, pool unknown",
    }
    let inet = inet();
    match inet {
        Some(inet) => {
            line += &format!(
                ", ip {} mask {} bcast {}",
                Ipv4Addr::from(inet.ip),
                Ipv4Addr::from(inet.netmask),
                Ipv4Addr::from(broadcast(&inet))
            )
        }
        None => line += ", not connected",
    }

    let socket = UdpSocket::bind(SocketAddrV4::new(Ipv4Addr::UNSPECIFIED, 0))
        .map_err(|error| fail(&line, "bind 0.0.0.0:0", &error))?;
    socket
        .set_broadcast(true)
        .map_err(|error| fail(&line, "set_broadcast", &error))?;
    socket
        .set_nonblocking(true)
        .map_err(|error| fail(&line, "set_nonblocking", &error))?;
    let port = socket
        .local_addr()
        .map_err(|error| fail(&line, "local_addr", &error))?
        .port();
    if port == 0 {
        return Err(fail(&line, "local_addr", &"bound to port 0"));
    }
    line += &format!(", bound :{port}");

    let probe: &[u8] = b"nfsu2-vita self-test loopback";
    socket
        .send_to(probe, (Ipv4Addr::LOCALHOST, port))
        .map_err(|error| fail(&line, "send to 127.0.0.1", &error))?;
    match echo(&socket, probe, Duration::from_millis(100))
        .map_err(|error| fail(&line, "receive on loopback", &error))?
    {
        Some((from, ms)) => line += &format!(", loopback back from {from} in {ms} ms"),
        None => {
            return Err(fail(
                &line,
                "receive on loopback",
                &"nothing back in 100 ms",
            ))
        }
    }

    if let Some(inet) = inet {
        let probes: [(&[u8], [u8; 4]); 2] = [
            (b"nfsu2-vita self-test subnet", broadcast(&inet)),
            (b"nfsu2-vita self-test limited", [255; 4]),
        ];
        for (probe, to) in probes {
            let to = Ipv4Addr::from(to);
            match socket.send_to(probe, (to, port)) {
                Ok(_) => match echo(&socket, probe, Duration::from_millis(40)) {
                    Ok(Some((from, ms))) => {
                        line += &format!(", {to} sent, back from {from} in {ms} ms")
                    }
                    Ok(None) => line += &format!(", {to} sent, not back"),
                    Err(error) => line += &format!(", {to} sent, receive failed: {error}"),
                },
                Err(error) => line += &format!(", {to} send failed: {error}"),
            }
        }
    }

    let resolved: Vec<SocketAddr> = ("localhost", 9900)
        .to_socket_addrs()
        .map_err(|error| fail(&line, "resolve localhost:9900", &error))?
        .collect();
    if resolved.is_empty() {
        return Err(fail(&line, "resolve localhost:9900", &"no address"));
    }
    let names: Vec<String> = resolved.iter().map(SocketAddr::to_string).collect();
    line += &format!(", localhost:9900 is {}", names.join(" "));
    line += &format!(", {} ms", started.elapsed().as_millis());
    Ok(line)
}
