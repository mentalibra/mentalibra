//! The app understands what the release pipeline writes. The files come from
//! `scripts/release-file.mjs` and `tauri signer sign`, with a key that signs
//! nothing else.

use mentalibra_update::{
    release::{Platform, ReleaseChannel, SignedRelease},
    release_verifier::ReleaseVerifier,
};

#[test]
fn opens_a_release_of_the_pipeline() {
    let signed: SignedRelease =
        serde_json::from_str(include_str!("signed-release/update.json")).unwrap();
    let verifier = ReleaseVerifier::new(include_str!("signed-release/key.pub"));
    let release = verifier.open_release(&signed).unwrap();
    assert_eq!(release.version, "0.1.0-nightly.20261227.43");
    assert_eq!(release.channel, ReleaseChannel::Nightly);
    let platforms: Vec<_> = release.packages.iter().map(|p| p.platform).collect();
    assert_eq!(platforms, [Platform::Windows, Platform::Android]);
}
