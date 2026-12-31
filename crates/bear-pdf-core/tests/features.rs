//! Passwords, compression, new fields, comparison, signatures, text recognition and batches.

mod common;

use std::sync::Arc;

use bear_pdf_core::batch::{self, Action};
use bear_pdf_core::compare::{self, Kind};
use bear_pdf_core::compress::Level;
use bear_pdf_core::edit::{self, Edit, Signing};
use bear_pdf_core::fields::{NewField, NewKind};
use bear_pdf_core::forms;
use bear_pdf_core::geometry::{Point, Rect};
use bear_pdf_core::protect::{self, Protection, Right};
use bear_pdf_core::revisions::Row;
use bear_pdf_core::stamping::{self, Numbering, Watermark};
use bear_pdf_core::trust::Trust;
use bear_pdf_core::verify::{self, State};
use bear_pdf_core::{Error, load};
use bear_pdf_core::{details, export, outline, pictures, publish};
use bear_pdf_core::{revisions, scale};
use common::{Bytes, file, holds, source, words};
use der::Decode;

fn done(bytes: &Bytes, edit: Edit) -> Bytes {
    Arc::new(edit::apply(bytes, &edit).unwrap())
}

const AREA: Rect = Rect {
    x0: 100.0,
    y0: 300.0,
    x1: 320.0,
    y1: 340.0,
};

#[test]
fn password_protects_and_unlocks() {
    let plain = file(&["Secret plans"]);
    let locked = Arc::new(protect::protect(&plain, &Protection::new("hunter2")).unwrap());
    assert!(protect::needs_password(&locked));
    assert!(!protect::needs_password(&plain));
    assert!(!holds(&locked, "Secret plans"));
    assert!(protect::unlock(&locked, "wrong").is_err());
    let open = Arc::new(protect::unlock(&locked, "hunter2").unwrap());
    assert_eq!(words(&open, 0), "Secret plans");
    assert!(load(&open).is_ok());
}

/// A file with a large, smooth, uncompressed picture on its page.
fn with_picture() -> Bytes {
    let picture = image::RgbImage::from_fn(2000, 2000, |x, y| {
        image::Rgb([(x / 8) as u8, (y / 8) as u8, 128])
    });
    let mut png = std::io::Cursor::new(Vec::new());
    picture.write_to(&mut png, image::ImageFormat::Png).unwrap();
    let edit = Edit::AddImage {
        page: 0,
        area: AREA,
        data: Arc::new(png.into_inner()),
    };
    done(&file(&["Picture"]), edit)
}

#[test]
fn compression_shrinks_and_keeps_the_words() {
    let big = with_picture();
    let small = done(&big, Edit::Compress(Level::Strong));
    assert!(small.len() < big.len() / 2, "{} {}", small.len(), big.len());
    assert_eq!(words(&small, 0), "Picture");
    assert_eq!(source(&small).render(0, 1.0).unwrap().width, 595);
}

#[test]
fn fields_are_made_filled_and_removed() {
    let mut bytes = file(&["Form"]);
    let kinds = [
        ("city", NewKind::Text),
        ("ok", NewKind::CheckBox),
        ("size", NewKind::Choice(vec!["S".into(), "M".into()])),
        ("colour", NewKind::Radio("red".into())),
        ("colour", NewKind::Radio("blue".into())),
    ];
    for (i, (name, kind)) in kinds.into_iter().enumerate() {
        let y0 = 200.0 + 40.0 * i as f32;
        let area = Rect {
            x0: 100.0,
            y0,
            x1: 200.0,
            y1: y0 + 20.0,
        };
        let field = NewField {
            name: name.to_string(),
            kind,
        };
        bytes = done(
            &bytes,
            Edit::AddField {
                page: 0,
                area,
                field,
            },
        );
    }
    let list = |bytes: &Bytes| {
        let g = source(bytes).geometry(0).unwrap();
        forms::list(&load(bytes).unwrap(), g, 0)
    };
    let fields = list(&bytes);
    assert_eq!(fields.len(), 7);
    let city = fields.iter().find(|f| f.name == "city").unwrap();
    assert!((city.rect.x0 - 100.0).abs() < 0.5 && (city.rect.y0 - 200.0).abs() < 0.5);
    let id = city.id;
    bytes = done(
        &bytes,
        Edit::FillField {
            id,
            value: "Oslo".into(),
        },
    );
    assert!(list(&bytes).iter().any(|f| f.value == "Oslo"));
    let again = Edit::AddField {
        page: 0,
        area: AREA,
        field: NewField {
            name: "city".into(),
            kind: NewKind::Text,
        },
    };
    assert!(matches!(
        edit::apply(&bytes, &again),
        Err(Error::Refused(_))
    ));
    bytes = done(&bytes, Edit::RemoveField { id });
    assert_eq!(list(&bytes).len(), 6);
}

#[test]
fn comparison_names_the_words_that_changed() {
    let old = file(&["The price is ten pounds", "Same page"]);
    let new = file(&["The price is twelve pounds", "Same page"]);
    let changes = compare::compare(&old, &new, &|_, _| true).unwrap();
    let found: Vec<_> = changes.iter().map(|c| (c.kind, c.words.as_str())).collect();
    assert_eq!(found, [(Kind::Removed, "ten"), (Kind::Added, "twelve")]);
    assert!(
        compare::compare(&old, &old, &|_, _| true)
            .unwrap()
            .is_empty()
    );
}

fn signed(bytes: &Bytes, certificate: &[u8]) -> Bytes {
    let edit = Edit::Sign {
        page: 0,
        area: AREA,
        stamper: None,
        signer: Signing::File {
            certificate: Arc::new(certificate.to_vec()),
            password: "test-only".into(),
        },
        reason: "Approved".into(),
        role: String::new(),
        time: String::new(),
        picture: None,
        size: None,
    };
    done(bytes, edit)
}

fn states(bytes: &Bytes) -> Vec<(String, State)> {
    let doc = load(bytes).unwrap();
    let list = verify::signatures(&doc, bytes);
    list.into_iter().map(|s| (s.signer, s.state)).collect()
}

#[test]
fn signatures_hold_until_the_file_is_changed() {
    let plain = file(&["Contract"]);
    for (certificate, name) in [
        (&include_bytes!("data/rsa.p12")[..], "Test Signer rsa"),
        (&include_bytes!("data/ec.p12")[..], "Test Signer ec"),
    ] {
        let bytes = signed(&plain, certificate);
        assert!(
            bytes.starts_with(&plain),
            "signing keeps the bytes before it"
        );
        assert_eq!(states(&bytes), [(name.to_string(), State::Intact)]);
        let mut tampered = bytes.to_vec();
        let at = tampered.windows(8).position(|w| w == b"Contract").unwrap();
        tampered[at] = b'K';
        assert_eq!(states(&Arc::new(tampered))[0].1, State::Broken);
    }
    let wrong = Edit::Sign {
        page: 0,
        area: AREA,
        stamper: None,
        signer: Signing::File {
            certificate: Arc::new(include_bytes!("data/rsa.p12").to_vec()),
            password: "no".into(),
        },
        reason: String::new(),
        role: String::new(),
        time: String::new(),
        picture: None,
        size: None,
    };
    assert!(edit::apply(&plain, &wrong).is_err());
}

#[test]
fn a_second_signature_leaves_the_first_in_place() {
    let once = signed(&file(&["Contract"]), include_bytes!("data/rsa.p12"));
    let twice = signed(&once, include_bytes!("data/ec.p12"));
    let mut found = states(&twice);
    found.sort_by(|a, b| a.0.cmp(&b.0));
    assert_eq!(found[0], ("Test Signer ec".to_string(), State::Intact));
    assert_eq!(found[1], ("Test Signer rsa".to_string(), State::AddedTo));
}

/// A file whose one page is only a picture of words.
fn scanned() -> Bytes {
    let typed = file(&["Invoice number forty two"]);
    let drawn = source(&typed).render(0, 2.0).unwrap();
    let picture = image::RgbaImage::from_raw(drawn.width as u32, drawn.height as u32, drawn.rgba);
    let mut png = std::io::Cursor::new(Vec::new());
    picture
        .unwrap()
        .write_to(&mut png, image::ImageFormat::Png)
        .unwrap();
    let area = Rect {
        x0: 0.0,
        y0: 0.0,
        x1: 595.0,
        y1: 842.0,
    };
    let edit = Edit::AddImage {
        page: 0,
        area,
        data: Arc::new(png.into_inner()),
    };
    done(&file(&[""]), edit)
}

#[test]
fn recognition_finds_the_words_of_a_picture() {
    let scan = scanned();
    assert_eq!(words(&scan, 0).trim(), "");
    let read = done(&scan, Edit::Recognise);
    let text = words(&read, 0);
    assert!(
        text.contains("Invoice") && text.contains("forty"),
        "{text:?}"
    );
    assert!(edit::apply(&read, &Edit::Recognise).is_err());

    // A person's Cancel stops the reading.
    let stopped = edit::apply_watched(&scan, &Edit::Recognise, &|_, _| false);
    assert!(matches!(stopped, Err(bear_pdf_core::Error::Cancelled)));
}

#[test]
fn batches_act_and_join() {
    let one = file(&["One"]);
    let locked = batch::run(one.to_vec(), &Action::Protect("pw".into()), &|_, _| true).unwrap();
    let open = batch::run(locked, &Action::Unprotect("pw".into()), &|_, _| true).unwrap();
    assert_eq!(words(&Arc::new(open), 0), "One");
    let joined = batch::join(vec![one.to_vec(), file(&["Two"]).to_vec()]).unwrap();
    assert_eq!(words(&Arc::new(joined), 1), "Two");
}

#[test]
fn details_are_read_and_removed_from_the_file() {
    let mut doc = bear_pdf_core::load(&file(&["one"])).unwrap();
    let title = lopdf::Object::string_literal("Secret plan");
    let info = doc.add_object(lopdf::dictionary! { "Title" => title });
    doc.trailer.set("Info", info);
    let xmp = lopdf::Stream::new(
        lopdf::dictionary! {},
        b"<x:author>Someone</x:author>".to_vec(),
    );
    let xmp = doc.add_object(xmp);
    doc.catalog_mut().unwrap().set("Metadata", xmp);
    let mut with = Vec::new();
    doc.save_to(&mut with).unwrap();
    let details = |bytes: &[u8]| details::read(&bear_pdf_core::load(bytes).unwrap());
    assert_eq!(details(&with)[0], ("Title", "Secret plan".to_string()));
    let without = edit::apply(&Arc::new(with), &Edit::RemoveDetails).unwrap();
    assert!(details(&without).is_empty());
    for gone in ["Secret plan", "Someone"] {
        assert!(!holds(&without, gone), "{gone}");
    }
}

#[test]
fn pages_and_words_can_be_taken_out() {
    let two = file(&["first page", "second page"]);
    let words = export::words(&source(&two), &|_, _| true).unwrap();
    assert_eq!(words, "first page\n\nsecond page\n");
    for jpeg in [false, true] {
        let out = export::picture(&source(&two), 1, 72.0, jpeg).unwrap();
        let read = image::load_from_memory(&out).unwrap();
        assert_eq!((read.width(), read.height()), (595, 842));
    }
}

#[test]
fn numbers_and_a_watermark_are_drawn_on_the_pages() {
    let two = file(&["one", "two"]);
    let numbered = done(
        &two,
        Edit::PageNumbers(Numbering {
            pages: vec![0, 1],
            first: 5,
            total: 6,
            form: stamping::Form::Words,
            place: stamping::Place {
                top: false,
                side: 0,
            },
            size: 10.0,
        }),
    );
    assert!(words(&numbered, 1).contains("Page 6 of 6"));
    let marked = done(
        &two,
        Edit::Watermark(Watermark {
            pages: vec![1],
            text: "DRAFT".to_string(),
            size: 72.0,
            color: [200, 0, 0],
            opacity: 0.3,
            angle: 45.0,
        }),
    );
    assert!(!words(&marked, 0).contains("DRAFT"));
    assert!(words(&marked, 1).replace('\n', "").contains('D'));
}

#[test]
fn pages_are_cropped_and_put_on_other_paper() {
    let one = file(&["one"]);
    let cropped = done(
        &one,
        Edit::Crop {
            pages: vec![0],
            margins: [20.0, 30.0, 40.0, 50.0],
        },
    );
    let g = source(&cropped).geometry(0).unwrap();
    assert_eq!((g.width, g.height), (535.0, 762.0));
    let a5 = done(
        &cropped,
        Edit::PageSize {
            pages: vec![0],
            width: 420.0,
            height: 595.0,
        },
    );
    let g = source(&a5).geometry(0).unwrap();
    assert_eq!((g.width, g.height), (420.0, 595.0));
    assert_eq!(words(&a5, 0), "one");
}

#[test]
fn pictures_make_a_file_and_come_out_of_it_again() {
    let mut png = Vec::new();
    let red = image::RgbImage::from_pixel(300, 150, image::Rgb([200, 0, 0]));
    red.write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
        .unwrap();
    let made = Arc::new(pictures::to_pdf(&[png.clone(), png]).unwrap());
    let g = source(&made).geometry(1).unwrap();
    assert_eq!((g.width, g.height), (144.0, 72.0));
    let taken = pictures::take_out(&made).unwrap();
    assert_eq!((taken.pictures.len(), taken.left), (2, 0));
    let back = image::load_from_memory(&taken.pictures[0].0).unwrap();
    assert_eq!(back.to_rgb8().get_pixel(5, 5).0, [200, 0, 0]);
}

#[test]
fn a_flattened_copy_keeps_what_the_fields_say() {
    let one = file(&["one"]);
    let (name, _) = {
        let doc = load(&one).unwrap();
        let g = source(&one).geometry(0).unwrap();
        let fields = forms::list(&doc, g, 0);
        (fields[0].id, fields.len())
    };
    let filled = done(
        &one,
        Edit::FillField {
            id: name,
            value: "Ada".to_string(),
        },
    );
    let flat = Arc::new(publish::flatten(&filled).unwrap());
    let g = source(&flat).geometry(0).unwrap();
    assert!(forms::list(&load(&flat).unwrap(), g, 0).is_empty());
    assert!(holds(&flat, "<416461>"));
}

#[test]
fn bookmarks_are_added_renamed_and_removed() {
    let two = file(&["one", "two"]);
    let add = |bytes: &Arc<Vec<u8>>, page, title: &str| {
        done(
            bytes,
            Edit::AddBookmark {
                page,
                title: title.to_string(),
            },
        )
    };
    let both = add(&add(&two, 0, "First"), 1, "Second");
    let found = outline::read(&both);
    let seen: Vec<_> = found.iter().map(|h| (h.title.as_str(), h.page)).collect();
    assert_eq!(seen, [("First", 0), ("Second", 1)]);
    let renamed = done(
        &both,
        Edit::RenameBookmark {
            id: found[0].id,
            title: "Start".to_string(),
        },
    );
    let found = outline::read(&renamed);
    assert_eq!(found[0].title, "Start");
    let one = done(&renamed, Edit::RemoveBookmark { id: found[0].id });
    let left = outline::read(&one);
    assert_eq!(left.len(), 1);
    assert_eq!(left[0].title, "Second");
}

#[test]
fn a_password_keeps_its_limits() {
    let mut wanted = Protection::new("open");
    wanted.set(Right::Copy, false);
    wanted.owner = Some("lift".to_string());
    let locked = protect::protect(&file(&["one"]), &wanted).unwrap();
    let found = protect::opened(&locked, "open");
    assert!(found.allows(Right::Print) && !found.allows(Right::Copy));
    assert_eq!(found.owner, None, "the other password is not known");
    let lifted = protect::opened(&locked, "lift");
    assert_eq!(lifted.owner.as_deref(), Some("lift"));
    let again = protect::protect(&protect::unlock(&locked, "open").unwrap(), &found).unwrap();
    assert!(!protect::opened(&again, "open").allows(Right::Copy));
}

#[test]
fn the_scale_and_revision_rows_can_be_changed() {
    let row = |revision: &str| Row {
        revision: revision.to_string(),
        date: "2026-01-02".to_string(),
        by: "AB".to_string(),
        description: "Moved the hole".to_string(),
    };
    let scaled = done(
        &file(&["one"]),
        Edit::SetScale {
            per_unit: 2.5,
            unit: "mm".to_string(),
        },
    );
    let kept = scale::read(&load(&scaled).unwrap());
    assert_eq!(kept, Some((2.5, "mm".to_string())));
    let started = done(
        &scaled,
        Edit::AddRevision {
            page: 0,
            at: Point::new(20.0, 20.0),
            row: row("A"),
        },
    );
    let both = vec![row("A"), row("B")];
    let changed = done(&started, Edit::SetRevisions { rows: both.clone() });
    assert_eq!(revisions::rows(&load(&changed).unwrap()), both);
    let gone = done(&changed, Edit::SetRevisions { rows: Vec::new() });
    assert!(revisions::rows(&load(&gone).unwrap()).is_empty());
}

#[test]
fn other_scripts_are_written_and_read_back() {
    let text = "Ωμέγα Проверка";
    let added = done(
        &file(&["one"]),
        Edit::AddText {
            page: 0,
            at: Point::new(20.0, 60.0),
            text: text.to_string(),
            size: 12.0,
            color: [0, 0, 0],
        },
    );
    let read = words(&added, 0);
    assert!(
        read.contains("Проверка") && read.contains("Ωμέγα"),
        "{read}"
    );
    let noted = done(
        &added,
        Edit::Watermark(Watermark {
            pages: vec![0],
            text: "Черновик".to_string(),
            size: 40.0,
            color: [200, 0, 0],
            opacity: 0.3,
            angle: 45.0,
        }),
    );
    // The font is kept once, however often it is used.
    let fonts = load(&noted).unwrap().objects.into_values();
    let kept = fonts.filter(|o| o.as_dict().is_ok_and(|d| d.has(b"BearFont")));
    assert_eq!(kept.count(), 1);
    assert!(!bear_pdf_core::writable("中文"));
}

#[test]
fn a_signer_is_trusted_only_through_a_trusted_authority() {
    let signed = signed(&file(&["Contract"]), include_bytes!("data/issued.p12"));
    let ca = x509_cert::Certificate::from_der(include_bytes!("data/ca.der")).unwrap();
    let doc = load(&signed).unwrap();
    let trusted = verify::signatures_trusting(&doc, &signed, &[ca]);
    assert_eq!(trusted[0].trust, Some(Trust::Trusted));
    let unknown = verify::signatures_trusting(&doc, &signed, &[]);
    assert!(matches!(unknown[0].trust, Some(Trust::Untrusted(_))));
    assert_eq!(unknown[0].state, State::Intact);
}
