//! Signing with a made identity and with SSH keys, checked as the window would check it.

use std::sync::Arc;

use bear_pdf_core::certificate::Identity;
use bear_pdf_core::edit::{self, Edit, Signing};
use bear_pdf_core::geometry::Rect;
use bear_pdf_core::verify::{self, Signature, State};
use bear_pdf_keys::{create, ssh};
use lopdf::{Document, Object, dictionary};

fn page() -> Arc<Vec<u8>> {
    let mut doc = Document::with_version("1.7");
    let pages = doc.new_object_id();
    let page = doc.add_object(dictionary! {
        "Type" => "Page", "Parent" => pages,
        "MediaBox" => vec![0.into(), 0.into(), 612.into(), 792.into()],
    });
    let tree = dictionary! { "Type" => "Pages", "Kids" => vec![page.into()], "Count" => 1 };
    doc.objects.insert(pages, Object::Dictionary(tree));
    let catalog = doc.add_object(dictionary! { "Type" => "Catalog", "Pages" => pages });
    doc.trailer.set("Root", catalog);
    let mut out = Vec::new();
    doc.save_to(&mut out).unwrap();
    Arc::new(out)
}

/// Signs a page with the identity and reads the signature back.
fn signed(identity: Identity) -> Signature {
    let out = edit::apply(
        &page(),
        &Edit::Sign {
            page: 0,
            area: Rect {
                x0: 20.0,
                y0: 20.0,
                x1: 220.0,
                y1: 90.0,
            },
            signer: Signing::with(identity),
            reason: String::new(),
            role: String::new(),
            time: String::new(),
            picture: None,
            size: None,
            stamper: None,
        },
    )
    .unwrap();
    let doc = bear_pdf_core::load(&out).unwrap();
    verify::signatures_trusting(&doc, &out, &[]).remove(0)
}

#[test]
fn a_made_identity_signs_and_is_never_written_over() {
    let path = std::env::temp_dir().join(format!("bear-pdf-new-{}.p12", std::process::id()));
    let _ = std::fs::remove_file(&path);
    assert!(create::identity(&path, "Ann Bell", "", "short").is_err());
    create::identity(&path, "Ann Bell", "ann@example.com", "long enough").unwrap();
    let again = create::identity(&path, "Ann Bell", "", "long enough");
    assert!(again.unwrap_err().contains("already") || path.is_file());
    let data = std::fs::read(&path).unwrap();
    std::fs::remove_file(&path).unwrap();
    assert!(Identity::open(&data, "wrong password").is_err());
    let found = signed(Identity::open(&data, "long enough").unwrap());
    assert_eq!(found.signer, "Ann Bell");
    assert_eq!(found.state, State::Intact);
}

#[test]
fn each_kind_of_ssh_key_signs_a_page() {
    let keys = [
        (
            include_str!("data/ed25519"),
            include_str!("data/ed25519.pub"),
            "test-only",
        ),
        (include_str!("data/rsa"), include_str!("data/rsa.pub"), ""),
        (
            include_str!("data/ecdsa"),
            include_str!("data/ecdsa.pub"),
            "",
        ),
    ];
    for (private, public, passphrase) in keys {
        let blob = ssh::from_text(public).unwrap();
        let sign = ssh::key_file_signer(private, passphrase).unwrap();
        let identity = ssh::identity(&blob, "Ann Bell", "ann@example.com", sign).unwrap();
        let found = signed(identity);
        assert_eq!(found.state, State::Intact, "{public}");
        assert_eq!(found.signer, "Ann Bell");
        // The key in the signature is the SSH key, so a list of believed keys can name it.
        assert_eq!(found.key, ssh::public(&blob).unwrap().1);
    }
    assert!(ssh::key_file_signer(include_str!("data/ed25519"), "nope").is_err());
}
