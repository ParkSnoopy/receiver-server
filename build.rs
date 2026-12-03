//! Reject builds that would use a different `OpenSSL` ABI.

fn main() -> Result<(), String> {
    // openssl-sys reports the version of the headers it selected for linking.
    let version = std::env::var("DEP_OPENSSL_VERSION_NUMBER").ok();
    let major = version
        .as_deref()
        .and_then(|hex| u64::from_str_radix(hex, 16).ok())
        .map(|version| version >> 28);
    if major == Some(4) {
        return Ok(());
    }

    Err(format!(
        "recv-server requires OpenSSL 4 development files (detected {}). \
         Install OpenSSL 4 or set OPENSSL_DIR to its installation prefix.",
        version.map_or_else(|| "no OpenSSL version".to_owned(), |hex| format!("0x{hex}")),
    ))
}
