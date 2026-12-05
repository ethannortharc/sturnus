//! A connection wrapped in TLS, for a page of here that speaks https (the proxy: its certificate not asked about) and
//! for the probe (asked about, as a browser asks). (`sturnus`: the `ssl.SSLContext`s of `through_connect` and
//! `web_ask`.)
//!
//! TLS comes from `ureq`, the one HTTP client the project may use, by its connectors (`ureq::unversioned`: an API it
//! does not hold to semver, but changes only in minor versions): a connection already made is handed to its rustls
//! connector, which shakes hands over it, and the wrapped connection is taken back before ureq sends anything.

use std::io::{self, Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::os::fd::{AsRawFd, RawFd};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use ureq::Agent;
use ureq::config::Config;
use ureq::tls::{RootCerts, TlsConfig};
use ureq::unversioned::resolver::{ArrayVec, ResolvedSocketAddrs, Resolver};
use ureq::unversioned::transport::{
    Buffers, ConnectionDetails, Connector, LazyBuffers, NextTimeout, RustlsConnector, Transport,
};

use super::http::{Wire, timed_out};

/// (what is read at most at once: as much as one read of the proxy takes, so that nothing waits in between)
const ROOM: usize = 65536;

/// The connection made already, as ureq's first connector hands it on.
#[derive(Debug)]
struct Plain {
    stream: TcpStream,
    buffers: LazyBuffers,
}

impl Transport for Plain {
    fn buffers(&mut self) -> &mut dyn Buffers {
        &mut self.buffers
    }

    fn transmit_output(&mut self, amount: usize, _: NextTimeout) -> Result<(), ureq::Error> {
        let output = &self.buffers.output()[..amount];
        self.stream.write_all(output)?;
        Ok(())
    }

    fn await_input(&mut self, _: NextTimeout) -> Result<bool, ureq::Error> {
        let input = self.buffers.input_append_buf();
        let n = self.stream.read(input)?;
        self.buffers.input_appended(n);
        Ok(n > 0)
    }

    fn is_open(&mut self) -> bool {
        true
    }
}

#[derive(Debug)]
struct Given(Mutex<Option<TcpStream>>);

impl Connector<()> for Given {
    type Out = Plain;

    fn connect(
        &self,
        details: &ConnectionDetails,
        _: Option<()>,
    ) -> Result<Option<Plain>, ureq::Error> {
        let stream = self.0.lock().unwrap_or_else(|e| e.into_inner()).take();
        Ok(stream.map(|stream| Plain {
            stream,
            buffers: LazyBuffers::new(
                details.config.input_buffer_size(),
                details.config.output_buffer_size(),
            ),
        }))
    }
}

/// (takes the wrapped connection back, and ends ureq's request there)
#[derive(Debug, Default)]
struct Taken(Arc<Mutex<Option<Box<dyn Transport>>>>);

impl<In: Transport> Connector<In> for Taken {
    type Out = Box<dyn Transport>;

    fn connect(
        &self,
        _: &ConnectionDetails,
        chained: Option<In>,
    ) -> Result<Option<Self::Out>, ureq::Error> {
        if let Some(t) = chained {
            *self.0.lock().unwrap_or_else(|e| e.into_inner()) = Some(Box::new(t));
        }
        Ok(None)
    }
}

/// (no name is looked up: the connection is made already)
#[derive(Debug)]
struct Here(SocketAddr);

impl Resolver for Here {
    fn resolve(
        &self,
        _: &ureq::http::Uri,
        _: &Config,
        _: NextTimeout,
    ) -> Result<ResolvedSocketAddrs, ureq::Error> {
        let mut v: ResolvedSocketAddrs = ArrayVec::from_fn(|_| self.0);
        v.push(self.0);
        Ok(v)
    }
}

/// A connection in TLS, as the proxy and the probe read and write it.
pub struct Tls {
    transport: Box<dyn Transport>,
    tcp: TcpStream,
    /// (the last read filled all the room: more may wait inside TLS)
    full: bool,
}

/// The words of an error as Python's `ssl` would say what kind it is: a certificate not taken, or another failure.
pub fn is_cert(e: &io::Error) -> bool {
    e.to_string().contains("invalid peer certificate")
}

/// STREAM, a connection made, wrapped in TLS: the handshake made now. NAME: the name to ask by (an address is sent no
/// name; BY_NUMBER: nor is a name written as a number, as the proxy's Python sends none); VERIFY: the certificate is
/// asked about as a browser asks. TIMEOUT: each wait's limit, from here on (none: no limit).
pub fn connect(
    stream: TcpStream,
    name: &str,
    by_number: bool,
    verify: bool,
    timeout: Option<f64>,
) -> io::Result<Tls> {
    let tcp = stream.try_clone()?;
    stream.set_nonblocking(false)?;
    let limit = timeout.map(|s| Duration::from_secs_f64(s.max(0.001)));
    stream.set_read_timeout(limit)?;
    stream.set_write_timeout(limit)?;
    let peer = stream.peer_addr()?;
    // (an address: no name is sent, and the address is what is checked; one written as a number that is no address is
    // sent no name either, and nothing is checked of it)
    let host = match name.parse::<std::net::IpAddr>() {
        Ok(std::net::IpAddr::V6(_)) => format!("[{name}]"),
        Ok(_) => name.to_string(),
        Err(_) if by_number => "127.0.0.1".to_string(),
        Err(_) => name.to_string(),
    };
    let taken = Taken::default();
    let slot = taken.0.clone();
    let connector =
        ().chain(Given(Mutex::new(Some(stream))))
            .chain(RustlsConnector::default())
            .chain(taken);
    let config = Agent::config_builder()
        .tls_config(
            // (asked about as a browser asks: by the authorities this machine trusts, `sturnus_agents::trust`)
            TlsConfig::builder()
                .root_certs(RootCerts::PlatformVerifier)
                .disable_verification(!verify)
                .build(),
        )
        .proxy(None)
        .input_buffer_size(ROOM)
        .output_buffer_size(ROOM)
        .build();
    let agent = Agent::with_parts(config, connector, Here(peer));
    let went = agent.get(format!("https://{host}:{}/", peer.port())).call();
    let transport = slot.lock().unwrap_or_else(|e| e.into_inner()).take();
    match (transport, went) {
        (Some(transport), _) => Ok(Tls {
            transport,
            tcp,
            full: false,
        }),
        (None, Err(ureq::Error::Io(e))) => Err(io_of(e)),
        (None, Err(e)) => Err(io::Error::other(e.to_string())),
        (None, Ok(_)) => Err(io::Error::other("no TLS")),
    }
}

/// The proxy's connection to a page that speaks https: its certificate is not asked about (a page of here has one of
/// its own making).
pub fn wrap(
    stream: TcpStream,
    name: &str,
    by_number: bool,
    timeout: Option<f64>,
) -> io::Result<Tls> {
    connect(stream, name, by_number, false, timeout)
}

/// (a read that ran out of time, as Python says it)
fn io_of(e: io::Error) -> io::Error {
    if matches!(
        e.kind(),
        io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut
    ) {
        timed_out()
    } else {
        e
    }
}

impl Wire for Tls {
    fn recv_into(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if self.transport.buffers().input().is_empty() {
            match self.transport.await_input(NextTimeout::default()) {
                Ok(_) => {}
                Err(ureq::Error::Io(e)) if e.kind() == io::ErrorKind::UnexpectedEof => {
                    return Ok(0);
                }
                Err(ureq::Error::Io(e)) => return Err(io_of(e)),
                Err(e) => return Err(io::Error::other(e.to_string())),
            }
        }
        let input = self.transport.buffers().input();
        let n = input.len().min(buf.len());
        buf[..n].copy_from_slice(&input[..n]);
        let filled = input.len() >= ROOM;
        self.transport.buffers().input_consume(n);
        self.full = filled || !self.transport.buffers().input().is_empty();
        Ok(n)
    }

    fn sendall(&mut self, mut data: &[u8]) -> io::Result<()> {
        while !data.is_empty() {
            let out = self.transport.buffers().output();
            let n = out.len().min(data.len());
            out[..n].copy_from_slice(&data[..n]);
            match self.transport.transmit_output(n, NextTimeout::default()) {
                Ok(()) => {}
                Err(ureq::Error::Io(e)) => return Err(io_of(e)),
                Err(e) => return Err(io::Error::other(e.to_string())),
            }
            data = &data[n..];
        }
        Ok(())
    }

    fn settimeout(&mut self, secs: Option<f64>) {
        let limit = secs.map(|s| Duration::from_secs_f64(s.max(0.001)));
        let _ = self.tcp.set_read_timeout(limit);
        let _ = self.tcp.set_write_timeout(limit);
    }

    fn fd(&self) -> RawFd {
        self.tcp.as_raw_fd()
    }

    fn pending(&self) -> bool {
        self.full
    }

    fn tcp(&self) -> io::Result<TcpStream> {
        self.tcp.try_clone()
    }
}
