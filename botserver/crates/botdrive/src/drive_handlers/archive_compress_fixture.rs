//! Deterministic compressed archive fixtures generated offline with the
//! standard gzip/bzip2/xz/zstd CLI tools from fixed payload bytes. Keeping
//! the bytes static avoids needing encoder features in production builds.

pub(super) const STREAM_PAYLOAD: &[u8] = b"hello compressed stream\n";

fn decode_hex(text: &str) -> Vec<u8> {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len() / 2);
    let mut index = 0usize;
    while index + 1 < bytes.len() {
        let high = (bytes[index] as char).to_digit(16).unwrap_or(0) as u8;
        let low = (bytes[index + 1] as char).to_digit(16).unwrap_or(0) as u8;
        out.push((high << 4) | low);
        index += 2;
    }
    out
}

pub(super) const STREAM_GZIP_HEX: &str = concat!(
    "1f8b0800000000000203cb48cdc9c95748cecf2d284a2d2e4e4d51282e294a4dcce502006837016518000000",
);
pub(super) const STREAM_BZIP2_HEX: &str = concat!(
    "425a6839314159265359e17a1c1f0000055180001040002e46dc0020003100000a3d269b468867d0fc5740f55484b311",
    "b1f177245385090e17a1c1f0",
);
pub(super) const STREAM_XZ_HEX: &str = concat!(
    "fd377a585a000004e6d6b44604c01c1821011c000000000000000000d37d3d6101001768656c6c6f20636f6d70726573",
    "7365642073747265616d0a007a286958862f8f0500013818869175241fb6f37d010000000004595a",
);
pub(super) const STREAM_ZSTD_HEX: &str = concat!(
    "28b52ffd0468c1000068656c6c6f20636f6d707265737365642073747265616d0a48cea65b",
);
pub(super) const TAR_GZIP_HEX: &str = concat!(
    "1f8b0800000000000203edd4310a80300c05d01ca527d006137b9e8a8a83a0d40adec7c18378318b9b223ad5a5794bb2",
    "65f8fcb4435f370ea2d281613e67709f0fbb4142500c3f98276f5d3809696acffc739bf9c5c7ccbf247ac99faff9a346",
    "43a0b4e41f9dedc7ce8280b4fbbf6ffb3ac4fa01dffda75bff910b94feffa16abcd45f0821127400fc9b1690000e0000",
);
pub(super) const TAR_BZIP2_HEX: &str = concat!(
    "425a6839314159265359c185c62a0000745b94c9804001ef8044107744de400880080008482000940daa27a49a699066",
    "51a3d41a6d4f5064507a9a00000006c3570990fd7042212484424513862a19c0c8af2971604040071e6fb962a084a039",
    "019c64c0630cf07a933f8d8cb2849616b35bbd5d63c271ebf9e3bd1327b9abf3434a6a5fab0e5b144fa1b2a1d1555639",
    "02fe2ee48a70a121830b8c54",
);
pub(super) const TAR_XZ_HEX: &str = concat!(
    "fd377a585a000004e6d6b44604c07e801c21011c0000000000000000f7655ed6e00dff00765d00331bc9cd8aa95f514b",
    "f6fcbe5d0e749bb233d5bb78c21c5dc6ef6a8e1e5456b1388005fe714edd7f777c4812beeb92945a96bc05629170ee4c",
    "7111e3823b716c965d9a3d3a76550520fe4acefc178cb9b439b01d23dae3341d28bcbe7c2c283c7b44b4b65ba61ed6fb",
    "0da950d1c659ad5e48723db00000000088ddb686133a6d0a00019a01801c00006724adbab1c467fb020000000004595a",
);
pub(super) const TAR_ZSTD_HEX: &str = concat!(
    "28b52ffd0468a5030072c40f14c03d3fd67fc4623ae3bcb9558b28b91246ff9b14bf928fe2e4e98757afbd8c1a74a801",
    "93e3ed8510f3f40312dccd11bd9c5c003bf1d35cca698e4bb9c7021320402d2cb703fead02f902a863ac4abb3b956e80",
    "b8e09e5ac0a85c6642973261c061cda324a869fcca7aec4101a6d3dd0229939771",
);

pub(super) fn make_stream_gzip() -> Vec<u8> { decode_hex(STREAM_GZIP_HEX) }
pub(super) fn make_stream_bzip2() -> Vec<u8> { decode_hex(STREAM_BZIP2_HEX) }
pub(super) fn make_stream_xz() -> Vec<u8> { decode_hex(STREAM_XZ_HEX) }
pub(super) fn make_stream_zstd() -> Vec<u8> { decode_hex(STREAM_ZSTD_HEX) }
pub(super) fn make_stream_lz4() -> Vec<u8> { decode_hex(STREAM_LZ4_HEX) }
pub(super) fn make_tar_gzip() -> Vec<u8> { decode_hex(TAR_GZIP_HEX) }
pub(super) fn make_tar_bzip2() -> Vec<u8> { decode_hex(TAR_BZIP2_HEX) }
pub(super) fn make_tar_xz() -> Vec<u8> { decode_hex(TAR_XZ_HEX) }
pub(super) fn make_tar_zstd() -> Vec<u8> { decode_hex(TAR_ZSTD_HEX) }
pub(super) fn make_tar_lz4() -> Vec<u8> { decode_hex(TAR_LZ4_HEX) }
pub(super) const STREAM_LZ4_HEX: &str = concat!(
    "04224d18684018000000000000004f1800008068656c6c6f20636f6d707265737365642073747265616d0a00000000",
);
pub(super) const TAR_LZ4_HEX: &str = concat!(
    "04224d186840000e00000000000079c10000007f666f6c6465720001004a713030303037353508003c30303008000001000b",
    "0c0070373134310020353d000f01004d8075737461720030300c000f0100e0020002602f612e74787410000f01004100d501",
    "31363434080002e001010100040800353030301c020001009f0030313031373400209401520f0002ec50616c70686109000f",
    "0100ffe50300045fc3a7c3a36f04044500d5030f00040b051c000001007f003031313533310004ff543f626574ff03ffea0f",
    "0100ffffffec50000000000000000000",
);
pub(super) const BOMB_GZIP_HEX: &str = concat!(
    "1f8b0800000000000203edc13101000000c2a0f54f6d0d0fa00000000000000000000000000000000000000078300253",
    "2f97204e0000",
);
pub(super) const TAR_TRAVERSAL_GZIP_HEX: &str = concat!(
    "1f8b0800000000000203d3d3d34f2dcbccd12ba92861a015300002331313300d04e834101822b141e2e66626e60c0a06",
    "0c7400a5c5258945402b194626a8601805a360148c82513012010042b05c1800080000",
);
pub(super) const TAR_SYMLINK_GZIP_HEX: &str = concat!(
    "1f8b0800000000000203cbc9cccb66a031300002737373300d04e8b48181a111820d163733333267503062a003282d2e",
    "492c025ac93032819e9e7e7e694971664a2ac3281805a360148c821104000503e56900080000",
);

pub(super) fn make_bomb_gzip() -> Vec<u8> { decode_hex(BOMB_GZIP_HEX) }
pub(super) fn make_tar_traversal_gzip() -> Vec<u8> { decode_hex(TAR_TRAVERSAL_GZIP_HEX) }
pub(super) fn make_tar_symlink_gzip() -> Vec<u8> { decode_hex(TAR_SYMLINK_GZIP_HEX) }
