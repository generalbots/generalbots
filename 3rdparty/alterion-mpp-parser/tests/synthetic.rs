//! Reading whole files, built here rather than shipped.
//!
//! The unit tests beside the code cover each parser against bytes chosen for
//! it. What they cannot cover is the part that only appears once a real file
//! is opened end to end: which stream is looked for under which name, which
//! decision is taken from which header, and whether the pieces still fit each
//! other after any of them is changed.
//!
//! A checked in `.mpp` would cover it, and cannot be used here. The files to
//! hand are real plans belonging to real people, and this crate is published,
//! so vendoring one would publish its task names with it. The sample files
//! that exist publicly come with their own licensing attached.
//!
//! So the fixtures are built. Every stream below is written by these tests, in
//! the layout the reader expects, which means they are also a statement of
//! what that layout is: if the reader's idea of it changes, these fail, and
//! the diff says exactly which stream moved.
//!
//! **The gap they were written to close.** The real file available while this
//! crate was being written has 287 links and every one of them has a lag of
//! zero. A lag read from the wrong offset is zero as well, so that file passes
//! whichever offset the reader picks and cannot tell the two apart. The
//! dependency table built here has a lag that is not zero, which is the whole
//! point of it.

use std::io::{Cursor, Write};

// ---------------------------------------------------------------- building

/// The storage every MPP14 file keeps its project under.
const ROOT: &str = "/   114";

/// A `\x01CompObj` stream carrying an application name and a format string.
///
/// Twenty eight bytes of header, then length prefixed strings. The lengths
/// count the terminator, the way real files write them.
fn comp_obj(application: &str, format: &str) -> Vec<u8> {
    let mut out = vec![0u8; 28];
    for text in [application, format, "MSProject.Project.9"] {
        let bytes = text.as_bytes();
        out.extend_from_slice(&((bytes.len() + 1) as u32).to_le_bytes());
        out.extend_from_slice(bytes);
        out.push(0);
    }
    out
}

/// A `FixedMeta` stream: a header declaring how many records there are, then
/// one item per record holding its flag word and where its bytes start.
fn fixed_meta(records: &[(u16, u32)]) -> Vec<u8> {
    let mut out = vec![0u8; 16];
    out[8..12].copy_from_slice(&(records.len() as u32).to_le_bytes());
    for (flag, offset) in records {
        out.extend_from_slice(&flag.to_le_bytes());
        out.extend_from_slice(&[0, 0]);
        out.extend_from_slice(&offset.to_le_bytes());
    }
    out
}

/// A properties stream holding the given entries.
///
/// Each entry is its size, its key, a word nothing reads, and then its bytes
/// padded to an even length.
fn props(entries: &[(u32, Vec<u8>)]) -> Vec<u8> {
    let mut out = vec![0u8; 16];
    out[12..14].copy_from_slice(&(entries.len() as u16).to_le_bytes());
    for (key, value) in entries {
        out.extend_from_slice(&(value.len() as i32).to_le_bytes());
        out.extend_from_slice(&key.to_le_bytes());
        out.extend_from_slice(&[0; 4]);
        out.extend_from_slice(value);
        if !value.len().is_multiple_of(2) {
            out.push(0);
        }
    }
    out
}

/// Two task rows, numbered one and two, with nothing on them but identity.
fn task_rows() -> Vec<u8> {
    let mut out = Vec::new();
    for id in 1u32..=2 {
        out.extend_from_slice(&id.to_le_bytes()); // position in the plan
        out.extend_from_slice(&id.to_le_bytes()); // identifier
        out.extend_from_slice(&[0; 8]);
    }
    out
}

/// One dependency, task one to task two, carrying a lag at both of the two
/// offsets the reader chooses between.
///
/// The two windows overlap, so they cannot both be arbitrary. They only have
/// to differ:
///
/// ```text
///   byte    14   15   16   17   18   19
///           10   27   00   00   00   00
///           |---- read at 14 ----|              10000 tenths, 1000 minutes
///                     |---- read at 16 ----|        0 tenths,    0 minutes
/// ```
fn dependency_rows() -> Vec<u8> {
    let mut out = vec![0u8; 24];
    out[0..4].copy_from_slice(&1u32.to_le_bytes()); // position
    out[4..8].copy_from_slice(&1u32.to_le_bytes()); // predecessor
    out[8..12].copy_from_slice(&2u32.to_le_bytes()); // successor
    out[12..14].copy_from_slice(&1u16.to_le_bytes()); // finish to start
    out[14] = 0x10;
    out[15] = 0x27;
    out
}

/// Whether the file says it is password protected, and how convincingly.
enum Protection {
    None,
    /// The flag is set and there is a hash under it.
    Password,
    /// The flag is set and the hash is nothing but zeroes, which is a file
    /// where protection was turned on and then off again.
    FlagWithNoHash,
}

/// Build a whole compound file in memory.
fn build(application: &str, protection: Protection) -> Vec<u8> {
    const PASSWORD_FLAG: u32 = 893_386_752;
    const PASSWORD_HASH: u32 = 893_386_756;

    let mut file = cfb::CompoundFile::create(Cursor::new(Vec::new()))
        .expect("a compound file can be created in memory");

    let write = |file: &mut cfb::CompoundFile<Cursor<Vec<u8>>>, path: &str, bytes: &[u8]| {
        file.create_stream(path)
            .expect("stream")
            .write_all(bytes)
            .expect("write");
    };

    write(
        &mut file,
        "/\u{1}CompObj",
        &comp_obj(application, "MSProject.MPP14"),
    );

    let root_props = match protection {
        Protection::None => props(&[]),
        Protection::Password => props(&[
            (PASSWORD_FLAG, vec![0x01]),
            (PASSWORD_HASH, vec![0xAB, 0xCD, 0xEF, 0x01]),
        ]),
        Protection::FlagWithNoHash => props(&[
            (PASSWORD_FLAG, vec![0x01]),
            (PASSWORD_HASH, vec![0x00, 0x00, 0x00, 0x00]),
        ]),
    };
    write(&mut file, "/Props114", &root_props);

    file.create_storage(ROOT).expect("project storage");
    write(&mut file, &format!("{ROOT}/Props"), &props(&[]));

    for (storage, meta, data) in [
        (
            "TBkndTask",
            fixed_meta(&[(0, 0), (0, 16)]),
            task_rows(),
        ),
        ("TBkndCons", fixed_meta(&[(0, 0)]), dependency_rows()),
    ] {
        let at = format!("{ROOT}/{storage}");
        file.create_storage(&at).expect("table storage");
        write(&mut file, &format!("{at}/FixedMeta"), &meta);
        write(&mut file, &format!("{at}/FixedData"), &data);
        // Thirty two bytes is the header and nothing after it, which is how a
        // table with no variable data is written.
        write(&mut file, &format!("{at}/VarMeta"), &[0u8; 32]);
        write(&mut file, &format!("{at}/Var2Data"), &[]);
    }

    file.flush().expect("flush");
    file.into_inner().into_inner()
}

// ------------------------------------------------------------------ tests

#[test]
fn a_built_file_reads_end_to_end() {
    let plan = alterion_mpp_parser::read_bytes(&build(
        "Microsoft.Project 16.0",
        Protection::None,
    ))
    .expect("the file this test builds must open");

    assert_eq!(plan.tasks.len(), 2, "both task rows are read");
    assert_eq!(plan.tasks[0].uid, 1);
    assert_eq!(plan.tasks[1].uid, 2);
    assert_eq!(
        plan.tasks[1].predecessors.len(),
        1,
        "the dependency table is attached to the successor"
    );
    assert_eq!(plan.tasks[1].predecessors[0].uid, 1);
}

#[test]
fn lag_is_read_from_the_offset_the_writing_release_used() {
    // Project 2013 and later. Lag sits at fourteen.
    let later = alterion_mpp_parser::read_bytes(&build(
        "Microsoft.Project 16.0",
        Protection::None,
    ))
    .expect("opens");
    assert_eq!(
        later.tasks[1].predecessors[0].lag_minutes, 1000,
        "a file written by 16.0 has its lag at offset fourteen"
    );

    // Project 2010, the oldest release of this generation. Lag sits at sixteen.
    let oldest = alterion_mpp_parser::read_bytes(&build(
        "Microsoft.Project 14.0",
        Protection::None,
    ))
    .expect("opens");
    assert_eq!(
        oldest.tasks[1].predecessors[0].lag_minutes, 0,
        "a file written by 14.0 has its lag at offset sixteen"
    );
}

#[test]
fn a_name_with_no_version_is_read_as_the_oldest_release() {
    // The floor, and the reason it matters: an unnumbered name must not be
    // read as a recent release, because that would take the newer offset and
    // silently return a lag from the wrong four bytes.
    let plan =
        alterion_mpp_parser::read_bytes(&build("Microsoft Project", Protection::None))
            .expect("opens");
    assert_eq!(plan.tasks[1].predecessors[0].lag_minutes, 0);
}

#[test]
fn a_year_in_the_name_is_not_read_as_a_version() {
    // This is the regression. Taking the first run of digits turned a branded
    // year into a version of 2007, which is greater than fourteen and so took
    // the newer offset on a file that was not written by a newer release.
    let plan = alterion_mpp_parser::read_bytes(&build(
        "Microsoft Office Project 2007",
        Protection::None,
    ))
    .expect("opens");
    assert_eq!(
        plan.tasks[1].predecessors[0].lag_minutes, 0,
        "a year must fall back to the floor, not sail past the comparison"
    );
}

#[test]
fn a_password_protected_file_is_refused() {
    match alterion_mpp_parser::read_bytes(&build(
        "Microsoft.Project 16.0",
        Protection::Password,
    )) {
        Err(alterion_mpp_parser::MppError::PasswordProtected) => {}
        Err(other) => panic!("expected a password error, got {other}"),
        Ok(_) => panic!("a protected file must not open"),
    }
}

#[test]
fn a_leftover_flag_with_no_hash_under_it_opens() {
    // Pinned rather than proven. See the note in `read_protection`: what
    // Project does with this file has not been established, and this test
    // exists so that the day somebody establishes it, the assumption is
    // visible and one assertion says where it lives.
    let plan = alterion_mpp_parser::read_bytes(&build(
        "Microsoft.Project 16.0",
        Protection::FlagWithNoHash,
    ))
    .expect("a flag with no hash under it is read as unprotected");
    assert_eq!(plan.tasks.len(), 2);
}
