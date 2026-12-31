//! The built program, asked to try files as the window asks it before reading them.

use std::io::Write;
use std::process::{Command, Stdio};

use flate2::{Compression, write::ZlibEncoder};

/// A one-page file whose page is drawn by `content`.
fn file(filter: &str, content: &[u8]) -> Vec<u8> {
    let mut stream = format!("<<{filter}/Length {}>>\nstream\n", content.len()).into_bytes();
    stream.extend_from_slice(content);
    stream.extend_from_slice(b"\nendstream");
    let objects: [&[u8]; 4] = [
        b"<</Type/Catalog/Pages 2 0 R>>",
        b"<</Type/Pages/Kids[3 0 R]/Count 1>>",
        b"<</Type/Page/Parent 2 0 R/MediaBox[0 0 612 792]/Contents 4 0 R>>",
        &stream,
    ];
    let mut out = b"%PDF-1.7\n".to_vec();
    let mut table = "xref\n0 5\n0000000000 65535 f \n".to_string();
    for (i, object) in objects.iter().enumerate() {
        table += &format!("{:010} 00000 n \n", out.len());
        out.extend(format!("{} 0 obj\n", i + 1).bytes());
        out.extend_from_slice(object);
        out.extend_from_slice(b"\nendobj\n");
    }
    let start = out.len();
    let end = format!("trailer\n<</Size 5/Root 1 0 R>>\nstartxref\n{start}\n%%EOF");
    out.extend((table + &end).bytes());
    out
}

/// A few megabytes that unpack to `megabytes`.
fn packed(megabytes: usize) -> Vec<u8> {
    let mut packer = ZlibEncoder::new(Vec::new(), Compression::fast());
    for _ in 0..megabytes {
        packer.write_all(&[b' '; 1 << 20]).unwrap();
    }
    file("/Filter/FlateDecode", &packer.finish().unwrap())
}

fn allowed(bytes: &[u8]) -> bool {
    let mut child = Command::new(env!("CARGO_BIN_EXE_bear-pdf"))
        .arg("--check-file")
        .stdin(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let mut input = child.stdin.take().unwrap();
    // No password.
    input.write_all(&u32::MAX.to_le_bytes()).unwrap();
    input.write_all(bytes).unwrap();
    drop(input);
    child.wait().unwrap().success()
}

#[test]
fn an_ordinary_file_is_allowed_and_a_memory_bomb_is_not() {
    assert!(allowed(&file("", b"0 0 100 100 re f")));
    assert!(allowed(&packed(8)));
    assert!(!allowed(&packed(3 * 1024)));
}
