mod common;

use std::fs;

use common::Repo;

fn sample_files() -> Vec<(String, Vec<u8>)> {
    let mut files: Vec<(String, Vec<u8>)> = vec![
        ("empty".into(), vec![]),
        ("one_byte".into(), b"x".to_vec()),
        ("newline".into(), b"\n".to_vec()),
        ("no_newline_at_end".into(), b"hello".to_vec()),
        ("hello".into(), b"hello\n".to_vec()),
        ("crlf".into(), b"a\r\nb\r\n".to_vec()),
        ("utf8".into(), "héllo wörld ✓\n".as_bytes().to_vec()),
        ("binary".into(), (0..=255u8).cycle().take(5000).collect()),
        ("zeros".into(), vec![0; 1000]),
        (
            "big_text".into(),
            (0..20_000)
                .map(|i| format!("line {i}\n"))
                .collect::<String>()
                .into_bytes(),
        ),
    ];
    // The SHA-1 padding edge cases, plus the header making them land elsewhere.
    for n in [55, 56, 63, 64, 65, 119, 120, 127, 128, 1000] {
        files.push((format!("len_{n}"), vec![b'a'; n]));
    }
    files
}

#[test]
fn hash_object_matches_git_on_twenty_files() {
    let r = Repo::new();
    let files = sample_files();
    assert!(files.len() >= 20);
    for (name, content) in &files {
        r.write_bytes(name, content);
        let mine = r.ok(&["hash-object", name]);
        let git = common::git_in(r.root(), &["hash-object", name]);
        assert_eq!(mine.trim(), git, "{name}");
    }
}

#[test]
fn git_can_read_my_blobs() {
    let r = Repo::new();
    for (name, content) in sample_files() {
        r.write_bytes(&name, &content);
        let id = r.ok(&["hash-object", "-w", &name]);
        let out = r.git(&["cat-file", "-p", id.trim()]);
        assert!(out.status.success(), "{name}");
        assert_eq!(out.stdout, content, "{name}");
    }
}

#[test]
fn cat_file_round_trips_and_takes_short_hashes() {
    let r = Repo::new();
    r.write("f.txt", "some text\n");
    let id = r.ok(&["hash-object", "-w", "f.txt"]).trim().to_string();
    assert_eq!(r.ok(&["cat-file", &id]), "some text\n");
    assert_eq!(r.ok(&["cat-file", &id[..4]]), "some text\n");
    assert!(r.fail(&["cat-file", &id[..3]]).contains("at least 4"));
    assert!(r.fail(&["cat-file", "0000"]).contains("not found"));
}

#[test]
fn ambiguous_short_hash_is_an_error() {
    let r = Repo::new();
    // Find two blobs whose hashes share the first 4 characters.
    let mut seen = std::collections::HashMap::new();
    let mut i = 0;
    let prefix = loop {
        let name = format!("f{i}");
        r.write(&name, &format!("{i}\n"));
        let id = r.ok(&["hash-object", "-w", &name]).trim().to_string();
        if seen.insert(id[..4].to_string(), id.clone()).is_some() {
            break id[..4].to_string();
        }
        i += 1;
    };
    assert!(
        r.fail(&["cat-file", &prefix])
            .contains("more than one object")
    );
}

#[test]
fn flipped_byte_in_an_object_is_corrupted() {
    let r = Repo::new();
    r.write("f.txt", "content that will get damaged\n");
    let id = r.ok(&["hash-object", "-w", "f.txt"]).trim().to_string();
    let path = r.path(&format!(".minigit/objects/{}/{}", &id[..2], &id[2..]));
    let mut bytes = fs::read(&path).unwrap();
    let mid = bytes.len() / 2;
    bytes[mid] ^= 0x01;
    fs::write(&path, bytes).unwrap();
    assert!(r.fail(&["cat-file", &id]).contains("corrupted"));
}
