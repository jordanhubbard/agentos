//! One-workload notification lab. No tenant certificate is a store client.
//! The broker is the only writer. No payloads are retained for replay.
use super::*;
use openssl::ssl::{SslAcceptor, SslConnector, SslFiletype, SslMethod, SslStream, SslVerifyMode};
use openssl::x509::{store::X509StoreBuilder, X509};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::io::{Read, Seek};
use std::net::{Shutdown, SocketAddr, TcpStream};
mod scenario;
pub(super) use scenario::Feed;
pub(in super::super) use scenario::{failover_test, test};

const SUBJECTS: [&str; 5] = ["admin", "reader1", "reader2", "writer1", "writer2"];
const LIMIT: usize = 512;

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Config {
    endpoint: String,
    keys: PathBuf,
    ready: PathBuf,
    interrupt: Option<Head>,
    epoch: Option<u64>,
}

#[derive(Debug, Copy, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
struct Head {
    generation: u64,
    sequence: u64,
}

impl Head {
    fn encode(self) -> String {
        format!("{}-{}", self.generation, self.sequence)
    }
    fn parse(text: &str) -> Result<Self> {
        let (g, s) = text.split_once('-').context("missing sequence")?;
        let head = Self {
            generation: g.parse()?,
            sequence: s.parse()?,
        };
        ensure!(
            matches!(head.generation, 1 | 2) && head.encode() == text,
            "invalid durable head"
        );
        Ok(head)
    }
    fn gap(self, after: u64) -> Result<Value> {
        ensure!(after <= self.sequence, "future cursor");
        Ok(if after == self.sequence {
            Value::Null
        } else {
            json!([after + 1, self.sequence])
        })
    }
}

#[derive(Serialize, Deserialize)]
#[serde(tag = "operation", rename_all = "lowercase", deny_unknown_fields)]
enum Request {
    Subscribe { generation: u64, after: u64 },
    Publish { head: Head, data: String },
    Ack { head: Head, session: String },
    Rotate { generation: u64 },
}

// Recompute the remaining time on every TLS transport operation. A slow
// peer cannot extend its budget by sending one byte per socket timeout.
#[derive(Debug)]
pub(in super::super) struct Timed {
    socket: TcpStream,
    deadline: Instant,
}
impl Timed {
    pub(in super::super) fn new(socket: TcpStream, secs: u64) -> Self {
        Self {
            socket,
            deadline: Instant::now() + Duration::from_secs(secs),
        }
    }
    fn remaining(&self) -> std::io::Result<Duration> {
        let left = self.deadline.saturating_duration_since(Instant::now());
        if left.is_zero() {
            Err(std::io::ErrorKind::TimedOut.into())
        } else {
            Ok(left)
        }
    }
}
impl Read for Timed {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        self.socket.set_read_timeout(Some(self.remaining()?))?;
        self.socket.read(buf)
    }
}
impl Write for Timed {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.socket.set_write_timeout(Some(self.remaining()?))?;
        self.socket.write(buf)
    }
    fn flush(&mut self) -> std::io::Result<()> {
        self.socket.flush()
    }
}
type Stream = SslStream<Timed>;

fn send(out: &mut impl Write, message: &impl Serialize) -> Result<()> {
    let bytes = serde_json::to_vec(message)?;
    ensure!(bytes.len() <= LIMIT, "oversize response");
    out.write_all(&(bytes.len() as u16).to_be_bytes())?;
    out.write_all(&bytes)?;
    out.flush()?;
    Ok(())
}

fn receive<T: serde::de::DeserializeOwned>(input: &mut impl Read) -> Result<T> {
    let mut len = [0; 2];
    input.read_exact(&mut len)?;
    let n = u16::from_be_bytes(len) as usize;
    ensure!((1..=LIMIT).contains(&n), "bad frame length");
    let mut bytes = [0; LIMIT];
    input.read_exact(&mut bytes[..n])?;
    Ok(serde_json::from_slice(&bytes[..n])?)
}

pub(in super::super) fn cert(dir: &Path, name: &str) -> Result<X509> {
    Ok(X509::from_pem(&fs::read(dir.join(format!("{name}.crt")))?)?)
}
pub(in super::super) fn identity(
    ctx: &mut openssl::ssl::SslContextBuilder,
    dir: &Path,
    name: &str,
) -> Result<()> {
    ctx.set_certificate_file(dir.join(format!("{name}.crt")), SslFiletype::PEM)?;
    ctx.set_private_key_file(dir.join(format!("{name}.key")), SslFiletype::PEM)?;
    ctx.check_private_key()?;
    Ok(())
}

struct Subscriber {
    stream: Stream,
    id: String,
    pending: bool,
}
impl Drop for Subscriber {
    fn drop(&mut self) {
        let _ = self.stream.get_ref().socket.shutdown(Shutdown::Both);
    }
}

struct Broker {
    config: Config,
    head: Head,
    subscriber: Option<Subscriber>,
}

impl Config {
    fn ctl(&self) -> Command {
        client(&self.endpoint, &self.keys, "controller")
    }
    fn head(&self) -> Result<Head> {
        Head::parse(&output(self.ctl().args([
            "get",
            "notify/head",
            "--consistency=l",
            "--print-value-only",
        ]))?)
    }
}
impl Broker {
    fn commit(&mut self, next: Head, record: &str) -> Result<()> {
        let key = format!("notify/audit/{}", next.encode());
        let mut file = tempfile::tempfile()?;
        if let Some(epoch) = self.config.epoch {
            writeln!(file, r#"value("leadership/owner") = "{epoch}""#)?;
        }
        writeln!(file,"value(\"notify/head\") = \"{}\"\nversion(\"{key}\") = \"0\"\n\nput notify/head {}\nput {key} {record}\n\nget notify/head\n",self.head.encode(),next.encode())?;
        file.rewind()?;
        let reply = output(self.config.ctl().arg("txn").stdin(file))?;
        ensure!(
            reply.lines().next() == Some("SUCCESS"),
            "broker lost ownership"
        );
        self.head = next;
        println!("{}", json!({"committed":next,"audit":record}));
        if self.config.interrupt == Some(next) {
            // Deliberate process loss with a committed gap and no reply.
            unsafe {
                libc::raise(if self.config.epoch.is_some() {
                    libc::SIGSTOP
                } else {
                    libc::SIGKILL
                });
            }
            bail!("missed broker crash");
        }
        Ok(())
    }

    fn serve(&mut self, mut stream: Stream, who: &str, request: Request) -> Result<()> {
        let reader = if self.head.generation == 1 {
            "reader1"
        } else {
            "reader2"
        };
        let writer = if self.head.generation == 1 {
            "writer1"
        } else {
            "writer2"
        };
        let response = match request {
            Request::Subscribe { generation, after }
                if who == reader
                    && generation == self.head.generation
                    && after <= self.head.sequence =>
            {
                ensure!(self.config.head()? == self.head, "stale subscription");
                let mut token = [0u8; 16];
                openssl::rand::rand_bytes(&mut token)?;
                let id = format!("{:032x}", u128::from_be_bytes(token));
                let welcome = json!({"ready":self.head,"gap":self.head.gap(after)?,"session":id});
                if send(&mut stream, &welcome).is_ok() {
                    self.subscriber = Some(Subscriber {
                        stream,
                        id,
                        pending: false,
                    });
                    println!(
                        "{}",
                        json!({"subscribed":who,"after":after,"head":self.head})
                    );
                }
                return Ok(());
            }
            Request::Ack { head, session }
                if who == reader
                    && head == self.head
                    && self
                        .subscriber
                        .as_ref()
                        .is_some_and(|s| s.id == session && s.pending) =>
            {
                self.subscriber.as_mut().context("missing stream")?.pending = false;
                json!({"accepted":head})
            }
            Request::Publish { head, data }
                if who == writer
                    && head.generation == self.head.generation
                    && self.head.sequence.checked_add(1) == Some(head.sequence)
                    && (1..=192).contains(&data.len())
                    && data.bytes().all(|b| b.is_ascii_graphic()) =>
            {
                self.commit(
                    head,
                    &format!("{who}-{:x}", Sha256::digest(data.as_bytes())),
                )?;
                let delivery = if let Some(mut subscriber) = self.subscriber.take() {
                    if subscriber.pending {
                        "overflow"
                    } else {
                        subscriber.stream.get_mut().deadline =
                            Instant::now() + Duration::from_millis(250);
                        if send(&mut subscriber.stream, &json!({"event":head,"data":data})).is_ok()
                        {
                            subscriber.pending = true;
                            self.subscriber = Some(subscriber);
                            "queued"
                        } else {
                            "disconnected"
                        }
                    }
                } else {
                    "offline"
                };
                println!("{}", json!({"delivery":delivery,"head":head}));
                json!({"published":head,"delivery":delivery})
            }
            Request::Rotate { generation: 1 } if who == "admin" && self.head.generation == 1 => {
                let previous = self.head;
                self.commit(
                    Head {
                        generation: 2,
                        sequence: 0,
                    },
                    &format!("admin-after-{}", previous.encode()),
                )?;
                self.subscriber.take();
                json!({"cut":previous,"active":self.head})
            }
            _ => {
                println!("{}", json!({"denied":who}));
                json!({"denied":true})
            }
        };
        // A lost response never reverses a commit. A client must reconnect
        // and observe the high-water mark instead of assuming delivery.
        let _ = send(&mut stream, &response);
        Ok(())
    }
}

pub fn broker() -> Result<()> {
    let config: Config = serde_json::from_reader(std::io::stdin().lock().take(4096))?;
    let endpoint: SocketAddr = config
        .endpoint
        .strip_prefix("https://")
        .context("TLS required")?
        .parse()?;
    ensure!(
        transport::is_api(endpoint.ip()) && endpoint.port() != 0,
        "private cluster required"
    );
    let mut acceptor = SslAcceptor::mozilla_intermediate_v5(SslMethod::tls_server())?;
    identity(&mut acceptor, &config.keys, "server")?;
    let mut trust = X509StoreBuilder::new()?;
    let mut pins = Vec::new();
    for name in SUBJECTS {
        let leaf = cert(&config.keys, name)?;
        pins.push((name, leaf.to_der()?));
        trust.add_cert(leaf)?;
    }
    acceptor.set_cert_store(trust.build());
    acceptor.set_verify(SslVerifyMode::PEER | SslVerifyMode::FAIL_IF_NO_PEER_CERT);
    let acceptor = acceptor.build();
    if let Some(epoch) = config.epoch {
        scenario::await_owner(&config, epoch)?;
    }
    let head = config.head()?;
    let mut broker = Broker {
        config,
        head,
        subscriber: None,
    };
    let listener = TcpListener::bind(("127.0.0.1", 0))?;
    let mut ready = File::create_new(&broker.config.ready)?;
    writeln!(ready, "{}", listener.local_addr()?)?;
    for incoming in listener.incoming() {
        let Ok(socket) = incoming else { continue };
        let Ok(mut stream) = acceptor.accept(Timed::new(socket, 2)) else {
            println!("{}", json!({"tls_rejected":true}));
            continue;
        };
        let Some(leaf) = stream.ssl().peer_certificate() else {
            continue;
        };
        let der = leaf.to_der()?;
        let Some((name, _)) = pins.iter().find(|(_, pin)| *pin == der) else {
            continue;
        };
        let Ok(request) = receive(&mut stream) else {
            println!("{}", json!({"malformed":name}));
            continue;
        };
        broker.serve(stream, name, request)?;
    }
    bail!("listener terminated")
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn bounded_frames_and_cursor_arithmetic() -> Result<()> {
        let head = Head {
            generation: 1,
            sequence: u64::MAX,
        };
        assert_eq!(head.gap(u64::MAX)?, Value::Null);
        assert_eq!(head.gap(u64::MAX - 1)?, json!([u64::MAX, u64::MAX]));
        assert!(Head::parse("01-2").is_err());
        assert!(Head::parse("1-2")?.gap(3).is_err());
        for mut frame in [&[0, 0][..], &[2, 1][..], &[0, 2, 1][..]] {
            assert!(receive::<Request>(&mut frame).is_err());
        }
        let mut wire = Vec::new();
        send(
            &mut wire,
            &json!({"operation":"rotate","generation":1,"extra":true}),
        )?;
        assert!(receive::<Request>(&mut wire.as_slice()).is_err());
        Ok(())
    }
}
