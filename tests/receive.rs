//! Exercise the command-line server over real HTTP and HTTPS connections.

use std::{
    fs,
    io::{
        self,
        BufRead,
        BufReader,
        Read,
        Write,
    },
    net::{
        IpAddr,
        Ipv4Addr,
        Ipv6Addr,
        Shutdown,
        SocketAddr,
        TcpStream,
    },
    path::PathBuf,
    process::{
        Child,
        Command,
        Stdio,
    },
    time::{
        Duration,
        Instant,
    },
};

use openssl::{
    ssl::{
        SslConnector,
        SslMethod,
    },
    x509::X509,
};
use tempfile::TempDir;

type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;

struct Server {
    child: Child,
    directory: TempDir,
    bound_address: SocketAddr,
    certificate: Option<PathBuf>,
}

impl Server {
    fn start(flags: &[&str]) -> TestResult<Self> {
        let directory = tempfile::tempdir()?;
        fs::create_dir(directory.path().join("certs"))?;
        fs::create_dir(directory.path().join("inbox"))?;
        let child = Command::new(env!("CARGO_BIN_EXE_receiver-server"))
            .current_dir(directory.path().join("inbox"))
            .env("TMPDIR", directory.path().join("certs"))
            .arg("0")
            .args(flags)
            .stdout(Stdio::piped())
            .spawn()?;
        let mut server = Self {
            child,
            directory,
            bound_address: (Ipv4Addr::UNSPECIFIED, 0).into(),
            certificate: None,
        };
        let stdout = server
            .child
            .stdout
            .take()
            .ok_or_else(|| io::Error::other("No server stdout"))?;
        for line in BufReader::new(stdout).lines() {
            let line = line?;
            if let Some(path) = line.strip_prefix("Certificate: ") {
                server.certificate = Some(PathBuf::from(path));
            }
            if let Some(url) = line.strip_prefix("Listening on ") {
                let (_, authority) = url
                    .split_once("://")
                    .ok_or_else(|| io::Error::other(line.clone()))?;
                server.bound_address = authority.parse()?;
                return Ok(server);
            }
        }
        Err(io::Error::other("Server stopped before listening").into())
    }

    fn inbox(&self) -> PathBuf {
        self.directory.path().join("inbox")
    }

    fn connect(&self) -> io::Result<TcpStream> {
        let mut address = self.bound_address;
        match address.ip() {
            IpAddr::V4(ip) if ip.is_unspecified() => address.set_ip(Ipv4Addr::LOCALHOST.into()),
            IpAddr::V6(ip) if ip.is_unspecified() => address.set_ip(Ipv6Addr::LOCALHOST.into()),
            _ => {}
        }
        let stream = TcpStream::connect(address)?;
        stream.set_read_timeout(Some(Duration::from_secs(5)))?;
        stream.set_write_timeout(Some(Duration::from_secs(5)))?;
        Ok(stream)
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

#[test]
fn receives_without_reading_or_overwriting_files() -> TestResult {
    let server = Server::start(&[])?;
    check(
        server.bound_address.ip() == Ipv4Addr::UNSPECIFIED,
        "The startup log must report the default wildcard bind, not a client address",
    )?;
    let inbox = server.inbox();
    let name = "report %2F.bin";
    let encoded = "report%20%252F.bin";
    let payload = b"\x00report\xff\r\n";
    check_status(
        &exchange(server.connect()?, &post(encoded, payload))?,
        "201",
    )?;
    check(
        fs::read(inbox.join(name))? == payload,
        "The upload must preserve bytes",
    )?;
    check_status(
        &exchange(server.connect()?, &post(encoded, b"other"))?,
        "409",
    )?;
    check(
        fs::read(inbox.join(name))? == payload,
        "A duplicate must not replace the original",
    )?;
    check_status(
        &exchange(server.connect()?, &post("..%2foutside", payload))?,
        "400",
    )?;
    check_status(
        &exchange(server.connect()?, &post("folder%5cinside", payload))?,
        "400",
    )?;
    check_status(
        &exchange(server.connect()?, &post("CON.txt", payload))?,
        "400",
    )?;
    check_status(
        &exchange(server.connect()?, &post(".profile", payload))?,
        "400",
    )?;
    check_status(&exchange(server.connect()?, b"POST /upload HTTP/1.1\r\nHost: localhost\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")?, "400")?;

    check_status(&exchange(server.connect()?, b"OPTIONS /upload HTTP/1.1\r\nHost: localhost\r\nOrigin: https://example.com\r\nAccess-Control-Request-Method: POST\r\nAccess-Control-Request-Headers: x-filename\r\nConnection: close\r\n\r\n")?, "405")?;
    let response = exchange(
        server.connect()?,
        b"GET / HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n",
    )?;
    check_status(&response, "200")?;
    check(
        !String::from_utf8_lossy(&response).contains(name),
        "The page must not list files",
    )?;
    check(
        !String::from_utf8_lossy(&response).contains("Maximum file size"),
        "The page must not show a size limit by default",
    )?;
    let response = exchange(
        server.connect()?,
        b"GET /report%20%252F.bin HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n",
    )?;
    check_status(&response, "404")?;
    check(
        inbox.read_dir()?.count() == 1,
        "Rejected uploads must leave no files",
    )
}

#[test]
fn removes_incomplete_uploads() -> TestResult {
    let server = Server::start(&["--bind", "127.0.0.1"])?;
    check(
        server.bound_address.ip() == Ipv4Addr::LOCALHOST,
        "The startup log must report the explicit loopback bind",
    )?;
    let mut connection = server.connect()?;
    connection.write_all(b"POST /upload HTTP/1.1\r\nHost: localhost\r\nX-Filename: partial.bin\r\nContent-Length: 1073741825\r\nExpect: 100-continue\r\n\r\n")?;
    let mut response = String::new();
    BufReader::new(&mut connection).read_line(&mut response)?;
    check_status(response.as_bytes(), "100")?;
    connection.write_all(b"partial")?;
    wait_for_entries(&server, 1)?;
    check(
        !server.inbox().join("partial.bin").exists(),
        "Do not publish a partial file",
    )?;
    connection.shutdown(Shutdown::Both)?;
    wait_for_entries(&server, 0)
}

#[test]
fn enforces_the_opt_in_limit_for_known_and_streamed_sizes() -> TestResult {
    let server = Server::start(&["--bind", "127.0.0.1", "--max-bytes", "4"])?;
    let page = exchange(
        server.connect()?,
        b"GET / HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n",
    )?;
    check(
        String::from_utf8_lossy(&page).contains("Maximum file size: 4 bytes."),
        "The page must show the configured limit",
    )?;
    check_status(
        &exchange(server.connect()?, &post("exact.bin", b"abcd"))?,
        "201",
    )?;
    check_status(
        &exchange(server.connect()?, &post("large.bin", b"abcde"))?,
        "413",
    )?;
    check_status(&exchange(server.connect()?, b"POST /upload HTTP/1.1\r\nHost: localhost\r\nX-Filename: streamed.bin\r\nTransfer-Encoding: chunked\r\nConnection: close\r\n\r\n2\r\nab\r\n3\r\ncde\r\n0\r\n\r\n")?, "413")?;
    let inbox = server.inbox();
    check(
        inbox.read_dir()?.count() == 1 && fs::read(inbox.join("exact.bin"))? == b"abcd",
        "Only the file at the limit may be saved",
    )
}

#[test]
fn enables_tls_with_a_certificate_for_the_bind_host() -> TestResult {
    for (flags, host, common_name) in [
        (&["--https"][..], "127.0.0.1", "0.0.0.0"),
        (
            &["--https", "--bind", "localhost"][..],
            "localhost",
            "localhost",
        ),
    ] {
        let server = Server::start(flags)?;
        let pem = server
            .certificate
            .as_deref()
            .ok_or_else(|| io::Error::other("Missing public certificate"))?;
        let certificate = X509::from_pem(&fs::read(pem)?)?;
        let subject = certificate
            .subject_name()
            .entries_by_nid(openssl::nid::Nid::COMMONNAME)
            .next()
            .ok_or_else(|| io::Error::other("Missing certificate common name"))?;
        check(
            subject.data().to_string()? == common_name,
            "Certificate must name the bind host",
        )?;
        let names = certificate
            .subject_alt_names()
            .ok_or_else(|| io::Error::other("Missing SANs"))?;
        if common_name == "0.0.0.0" {
            check(
                names.iter().any(|name| name.ipaddress() == Some(&[0; 4])),
                "Wildcard IP SAN missing",
            )?;
        } else {
            check(
                names.iter().any(|name| name.dnsname() == Some(host)),
                "DNS SAN missing",
            )?;
        }
        let mut connector = SslConnector::builder(SslMethod::tls_client())?;
        connector.set_ca_file(pem)?;
        let stream = connector.build().connect(host, server.connect()?)?;
        check_status(&exchange(stream, &post("secure.bin", b"over TLS"))?, "201")?;
        check(
            fs::read(server.inbox().join("secure.bin"))? == b"over TLS",
            "TLS upload bytes differ",
        )?;
    }
    Ok(())
}

fn post(name: &str, body: &[u8]) -> Vec<u8> {
    let mut request = format!("POST /upload HTTP/1.1\r\nHost: localhost\r\nX-Filename: {name}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len()).into_bytes();
    request.extend_from_slice(body);
    request
}

fn exchange(mut stream: impl Read + Write, request: &[u8]) -> io::Result<Vec<u8>> {
    stream.write_all(request)?;
    let mut response = Vec::new();
    stream.read_to_end(&mut response)?;
    Ok(response)
}

fn check_status(response: &[u8], expected: &str) -> TestResult {
    let response = String::from_utf8_lossy(response);
    let actual = response.lines().next().unwrap_or_default();
    check(
        actual.starts_with(&format!("HTTP/1.1 {expected} ")),
        &format!("Expected {expected}, got {actual:?}"),
    )
}

fn check(condition: bool, message: &str) -> TestResult {
    if condition {
        Ok(())
    } else {
        Err(io::Error::other(message).into())
    }
}

fn wait_for_entries(server: &Server, count: usize) -> TestResult {
    let deadline = Instant::now() + Duration::from_secs(5);
    while Instant::now() < deadline {
        if server.inbox().read_dir()?.count() == count {
            return Ok(());
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    Err(io::Error::other(format!("Expected {count} destination entries")).into())
}
