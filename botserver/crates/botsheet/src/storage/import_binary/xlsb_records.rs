//! Test-only BIFF12 record encoder shared with the layout tests.

#[cfg(test)]
use botooxml::xlsb_records::records;
#[cfg(test)]
pub(super) fn record(kind: u16, payload: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    if kind > 0x7F {
        out.push(0x80 | (kind & 0x7F) as u8);
        out.push((kind >> 7) as u8);
    } else {
        out.push(kind as u8);
    }
    let mut length = payload.len();
    loop {
        let mut byte = (length & 0x7F) as u8;
        length >>= 7;
        if length > 0 {
            byte |= 0x80;
        }
        out.push(byte);
        if length == 0 {
            break;
        }
    }
    out.extend_from_slice(payload);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn records_round_trip_through_the_varint_header() {
        let mut body = record(0x0000, &[1, 0, 0, 0]);
        body.extend(record(0x00B0, &[0u8; 16]));
        let mut parsed = records(&body);
        let first = parsed.next().unwrap_or((0, &[]));
        assert_eq!(first.0, 0x0000, "BrtRowHdr");
        assert_eq!(first.1.len(), 4);
        assert_eq!(
            parsed.next().map(|next| next.0),
            Some(0x00B0),
            "BrtMergeCell"
        );
        assert!(parsed.next().is_none());
    }

    #[test]
    fn a_truncated_record_stops_the_walk_instead_of_panicking() {
        let mut body = record(0x0000, &[1, 0, 0, 0]);
        body.extend([0x00, 0x20]); // length 32, but no body follows
        assert_eq!(
            records(&body).count(),
            1,
            "the incomplete record is skipped"
        );
    }
}
