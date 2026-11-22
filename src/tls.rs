//! Generate a self-signed server certificate and keep its key in memory.

use std::{
    io::Write,
    net::IpAddr,
    sync::Arc,
};

use axum_server::tls_openssl::OpenSSLConfig;
use openssl::{
    asn1::Asn1Time,
    bn::{
        BigNum,
        MsbOption,
    },
    ec::{
        EcGroup,
        EcKey,
    },
    error::ErrorStack,
    hash::MessageDigest,
    nid::Nid,
    pkey::{
        PKey,
        Private,
    },
    ssl::{
        SslAcceptor,
        SslMethod,
    },
    x509::{
        X509,
        X509NameBuilder,
        extension::{
            BasicConstraints,
            ExtendedKeyUsage,
            KeyUsage,
            SubjectAlternativeName,
        },
    },
};
use tempfile::NamedTempFile;

/// Build the TLS configuration and the temporary public certificate file.
pub fn configure(host: &str) -> Result<(OpenSSLConfig, NamedTempFile), Box<dyn std::error::Error>> {
    // Chromium does not negotiate P-521 server signatures.
    let group = EcGroup::from_curve_name(Nid::SECP384R1)?;
    let key = PKey::from_ec_key(EcKey::generate(&group)?)?;
    let certificate = self_signed(host, &key)?;
    let mut builder = SslAcceptor::mozilla_intermediate_v5(SslMethod::tls_server())?;
    builder.set_private_key(&key)?;
    builder.set_certificate(&certificate)?;
    builder.check_private_key()?;

    let mut public_pem = tempfile::Builder::new()
        .prefix("recv-server-")
        .suffix(".pem")
        .tempfile()?;
    public_pem.write_all(&certificate.to_pem()?)?;
    Ok((
        OpenSSLConfig::from_acceptor(Arc::new(builder.build())),
        public_pem,
    ))
}

fn self_signed(host: &str, key: &PKey<Private>) -> Result<X509, ErrorStack> {
    let mut name = X509NameBuilder::new()?;
    name.append_entry_by_nid(Nid::COMMONNAME, host)?;
    let name = name.build();
    let mut serial = BigNum::new()?;
    serial.rand(128, MsbOption::ONE, false)?;
    let serial = serial.to_asn1_integer()?;
    let not_before = Asn1Time::days_from_now(0)?;
    let not_after = Asn1Time::days_from_now(1)?;

    let mut certificate = X509::builder()?;
    certificate.set_version(2)?;
    certificate.set_serial_number(&serial)?;
    certificate.set_subject_name(&name)?;
    certificate.set_issuer_name(&name)?;
    certificate.set_not_before(&not_before)?;
    certificate.set_not_after(&not_after)?;
    certificate.set_pubkey(key)?;
    certificate.append_extension(BasicConstraints::new().critical().build()?)?;
    certificate.append_extension(KeyUsage::new().critical().digital_signature().build()?)?;
    certificate.append_extension(ExtendedKeyUsage::new().server_auth().build()?)?;

    let mut names = SubjectAlternativeName::new();
    if let Ok(ip) = host.parse::<IpAddr>() {
        names.ip(host);
        if ip.is_unspecified() {
            // A wildcard bind still needs a name for local clients to verify.
            let loopback = match ip {
                IpAddr::V4(_) => "127.0.0.1",
                IpAddr::V6(_) => "::1",
            };
            names.dns("localhost").ip(loopback);
        }
    } else {
        names.dns(host);
    }
    let names = names.build(&certificate.x509v3_context(None, None))?;
    certificate.append_extension(names)?;
    certificate.sign(key, MessageDigest::sha384())?;
    Ok(certificate.build())
}
