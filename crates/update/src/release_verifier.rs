//! Checks that a release and its packages come from the project.

use base64::{Engine, engine::general_purpose::STANDARD};
use minisign_verify::{PublicKey, Signature};

use crate::{
    release::{DownloadedPackage, Release, ReleasePackage, SignedRelease},
    update::UpdateProblem,
};

/// Knows the public key of the project. The secret one only signs releases.
#[derive(Debug)]
pub struct ReleaseVerifier {
    /// Missing if this app was built without one, or with a broken one. Then
    /// nothing is genuine.
    public_key: Option<PublicKey>,
}

impl ReleaseVerifier {
    /// `public_key` as `tauri signer generate` writes it.
    pub fn new(public_key: &str) -> Self {
        Self {
            public_key: decode(public_key).and_then(|text| PublicKey::decode(&text).ok()),
        }
    }

    /// Reads nothing before the signature is checked.
    pub fn open_release(&self, signed: &SignedRelease) -> Result<Release, UpdateProblem> {
        let public_key = self.public_key.as_ref().ok_or(UpdateProblem::NotGenuine)?;
        let signature = decode(&signed.signature)
            .and_then(|text| Signature::decode(&text).ok())
            .ok_or(UpdateProblem::NotGenuine)?;
        // Only the newer kind of signature counts, the one with a digest.
        let allows_older_kind = false;
        public_key
            .verify(signed.content.as_bytes(), &signature, allows_older_kind)
            .map_err(|_| UpdateProblem::NotGenuine)?;
        serde_json::from_str(&signed.content).map_err(|_| UpdateProblem::NotGenuine)
    }

    /// Whether the file is the one that the release names.
    pub fn check_package(
        package: &ReleasePackage,
        downloaded: &DownloadedPackage,
    ) -> Result<(), UpdateProblem> {
        let is_same = package.size == downloaded.size && package.sha256 == downloaded.sha256;
        is_same.then_some(()).ok_or(UpdateProblem::NotGenuine)
    }
}

/// Both keys and signatures are text that was encoded once more.
fn decode(encoded: &str) -> Option<String> {
    String::from_utf8(STANDARD.decode(encoded.trim()).ok()?).ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_data::{NEW, TestSigner, release};

    fn verifier() -> ReleaseVerifier {
        ReleaseVerifier::new(&TestSigner::new(1).public_key())
    }

    #[test]
    fn opens_what_the_project_has_signed() {
        let signed = TestSigner::new(1).sign_release(&release(NEW));
        assert_eq!(verifier().open_release(&signed), Ok(release(NEW)));
    }

    #[test]
    fn refuses_the_signature_of_somebody_else() {
        let signed = TestSigner::new(2).sign_release(&release(NEW));
        assert_eq!(
            verifier().open_release(&signed),
            Err(UpdateProblem::NotGenuine)
        );
    }

    #[test]
    fn refuses_a_release_that_was_changed() {
        let mut signed = TestSigner::new(1).sign_release(&release(NEW));
        let last = signed.content.len() - 1;
        signed.content.insert(last, ' ');
        assert_eq!(
            verifier().open_release(&signed),
            Err(UpdateProblem::NotGenuine)
        );
    }

    #[test]
    fn refuses_the_older_kind_of_signature() {
        let content = serde_json::to_string(&release(NEW)).unwrap();
        let signature = TestSigner::new(1).sign_like_before(content.as_bytes());
        let signed = SignedRelease { content, signature };
        assert_eq!(
            verifier().open_release(&signed),
            Err(UpdateProblem::NotGenuine)
        );
    }

    #[test]
    fn refuses_garbage() {
        let signer = TestSigner::new(1);
        for signature in ["", "%", "bm90aGluZw=="] {
            let signed = SignedRelease {
                signature: signature.into(),
                ..signer.sign_release(&release(NEW))
            };
            assert_eq!(
                verifier().open_release(&signed),
                Err(UpdateProblem::NotGenuine)
            );
        }
        let signed = SignedRelease {
            signature: signer.sign(b"no release"),
            content: "no release".into(),
        };
        assert_eq!(
            verifier().open_release(&signed),
            Err(UpdateProblem::NotGenuine)
        );
    }

    #[test]
    fn without_a_key_nothing_is_genuine() {
        let signed = TestSigner::new(1).sign_release(&release(NEW));
        for key in ["", "bm90aGluZw=="] {
            assert_eq!(
                ReleaseVerifier::new(key).open_release(&signed),
                Err(UpdateProblem::NotGenuine)
            );
        }
    }

    #[test]
    fn compares_size_and_digest_of_a_package() {
        let package = &release(NEW).packages[0];
        let same = DownloadedPackage {
            path: "app.exe".into(),
            size: package.size,
            sha256: package.sha256.clone(),
        };
        let other_size = DownloadedPackage {
            size: package.size + 1,
            ..same.clone()
        };
        let other_digest = DownloadedPackage {
            sha256: release("0.0.1").packages[0].sha256.clone(),
            ..same.clone()
        };
        let check = |downloaded| ReleaseVerifier::check_package(package, &downloaded);
        assert_eq!(check(same), Ok(()));
        assert_eq!(check(other_size), Err(UpdateProblem::NotGenuine));
        assert_eq!(check(other_digest), Err(UpdateProblem::NotGenuine));
    }
}
