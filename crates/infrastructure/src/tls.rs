use std::sync::{Arc, OnceLock};

use open_hue_domain::Fingerprint;
use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::client::{ClientConfig, Resumption};
use rustls::crypto::{CryptoProvider, ring, verify_tls12_signature, verify_tls13_signature};
use rustls::pki_types::{CertificateDer, ServerName, UnixTime};
use rustls::{CertificateError, DigitallySignedStruct, Error, SignatureScheme};

/// Trusts one certificate and no authority.
///
/// The authority behind bridges is not public and older bridges sign for themselves. So the
/// certificate is taken down when a person presses the button, and from then on only that one is
/// trusted. Without one to expect, it takes any and remembers it.
#[derive(Debug)]
pub struct Pin {
    expected: Option<Fingerprint>,
    seen: OnceLock<Fingerprint>,
    provider: CryptoProvider,
}

impl Pin {
    pub fn new(expected: Option<Fingerprint>) -> Arc<Self> {
        Arc::new(Self {
            expected,
            seen: OnceLock::new(),
            provider: provider(),
        })
    }

    /// The certificate that was shown last, whether it was the right one or not.
    pub fn seen(&self) -> Option<&Fingerprint> {
        self.seen.get()
    }

    /// Whether somebody else answered.
    pub fn met_a_stranger(&self) -> bool {
        self.expected.is_some() && self.seen().is_some() && self.seen() != self.expected.as_ref()
    }

    pub fn config(self: &Arc<Self>) -> Result<ClientConfig, Error> {
        let mut config = ClientConfig::builder_with_provider(Arc::new(provider()))
            .with_safe_default_protocol_versions()?
            .dangerous()
            .with_custom_certificate_verifier(self.clone())
            .with_no_client_auth();
        config.resumption = Resumption::disabled();
        Ok(config)
    }
}

/// A bridge in a home does not know the newest key exchange, so nothing is lost with this one.
#[expect(
    deprecated,
    reason = "the other provider needs a C compiler for every target"
)]
fn provider() -> CryptoProvider {
    ring::default_provider()
}

impl ServerCertVerifier for Pin {
    fn verify_server_cert(
        &self,
        certificate: &CertificateDer<'_>,
        _: &[CertificateDer<'_>],
        _: &ServerName<'_>,
        _: &[u8],
        _: UnixTime,
    ) -> Result<ServerCertVerified, Error> {
        let hash = self
            .provider
            .cipher_suites
            .iter()
            .filter_map(|suite| suite.tls13())
            .map(|suite| suite.common.hash_provider)
            .find(|hash| hash.output_len() == 32)
            .ok_or(Error::General("no SHA-256".to_owned()))?;
        let digest = hash.hash(certificate);
        let shown = Fingerprint::of_digest(digest.as_ref())
            .map_err(|error| Error::General(error.to_string()))?;
        let is_right = self.expected.as_ref().is_none_or(|one| *one == shown);
        let _ = self.seen.set(shown);
        if is_right {
            Ok(ServerCertVerified::assertion())
        } else {
            Err(CertificateError::ApplicationVerificationFailure.into())
        }
    }

    fn verify_tls12_signature(
        &self,
        message: &[u8],
        certificate: &CertificateDer<'_>,
        signed: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, Error> {
        let known = &self.provider.signature_verification_algorithms;
        verify_tls12_signature(message, certificate, signed, known)
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        certificate: &CertificateDer<'_>,
        signed: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, Error> {
        let known = &self.provider.signature_verification_algorithms;
        verify_tls13_signature(message, certificate, signed, known)
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        let known = &self.provider.signature_verification_algorithms;
        known.supported_schemes()
    }
}
