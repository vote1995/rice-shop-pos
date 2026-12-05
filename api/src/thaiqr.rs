//! Static Thai QR (EMVCo merchant-presented QR) payload validation — the
//! Krungthai ถุงเงิน QR that replaces the Beam gateway. The owner pastes one
//! payload per shop, [`validate`] checks it here, and the POS renders it.
//!
//! Pure std on purpose (like `pricing`): no D1, no worker types, so plain
//! `cargo test` runs it on the host.

/// What [`validate`] reports about a payload.
#[derive(Debug)]
pub struct ThaiQrInfo {
    /// Merchant/account name — sub-tag 03 inside tag 30 when that tag is
    /// present, else tag 59. Trimmed; `None` if the payload has no name.
    pub account_name: Option<String>,
}

/// Validate a static Thai QR payload (the "my QR" string from a bank app).
///
/// EMVCo layout: `id(2) len(2) value(len)` repeated, consuming the string
/// exactly, ending in tag 63 = CRC-16/CCITT-FALSE over everything up to and
/// including the `6304`. On top of the structure this enforces the static
/// Thai rules: format 01, initiation 11 (12 = dynamic, rejected), a
/// merchant account field (29 or 30), currency 764 (THB), no amount (54),
/// country TH when tag 58 is present.
pub fn validate(payload: &str) -> Result<ThaiQrInfo, String> {
    let bytes = payload.as_bytes();
    if bytes.is_empty() {
        return Err("empty payload".to_string());
    }
    if bytes.len() > 512 {
        return Err("payload longer than 512 bytes".to_string());
    }
    if !bytes.iter().all(|&b| (0x20..=0x7e).contains(&b)) {
        return Err("payload must be ASCII 0x20-0x7E".to_string());
    }

    let fields = parse_tlv(payload)?;
    for (i, &(id, _)) in fields.iter().enumerate() {
        if fields[..i].iter().any(|&(prev, _)| prev == id) {
            return Err(format!("duplicate tag {id}"));
        }
    }

    // Tag 63 must come last and hold exactly 4 hex digits; the checksum
    // covers everything before those digits, the "6304" itself included.
    let &(last_id, last_crc) = fields.last().ok_or("empty payload")?;
    if last_id != "63" {
        return Err("last tag must be 63 (CRC)".to_string());
    }
    if last_crc.len() != 4 {
        return Err("tag 63 must hold 4 hex digits".to_string());
    }
    let body = &payload[..payload.len() - 4];
    let expected = format!("{:04X}", crc16_ccitt_false(body.as_bytes()));
    if !last_crc.eq_ignore_ascii_case(&expected) {
        return Err("bad CRC".to_string());
    }

    match find_tag(&fields, "00") {
        Some("01") => {}
        _ => return Err("tag 00 must be 01".to_string()),
    }
    match find_tag(&fields, "01") {
        Some("11") => {}
        Some("12") => return Err("dynamic QR (tag 01 = 12) rejected".to_string()),
        _ => return Err("tag 01 must be 11 (static)".to_string()),
    }
    if find_tag(&fields, "29").is_none() && find_tag(&fields, "30").is_none() {
        return Err("missing merchant account (tag 29 or 30)".to_string());
    }
    match find_tag(&fields, "53") {
        Some("764") => {}
        _ => return Err("tag 53 must be 764 (THB)".to_string()),
    }
    if find_tag(&fields, "54").is_some() {
        return Err("tag 54 (amount) not allowed".to_string());
    }
    if let Some(country) = find_tag(&fields, "58") {
        if country != "TH" {
            return Err("tag 58 must be TH".to_string());
        }
    }

    // Account name: tag 30 nests another TLV layer with the name in sub-tag
    // 03; payloads without tag 30 keep the name in plain tag 59.
    let sub_fields = match find_tag(&fields, "30") {
        Some(value) => Some(parse_tlv(value).map_err(|_| "tag 30 is not valid TLV".to_string())?),
        None => None,
    };
    // Tag 59 (merchant name) wins when present; otherwise fall back to tag
    // 30's Ref2 (sub-tag 03), which Krungthai ถุงเงิน fills with the account
    // name but other banks may use for a reference number.
    let name = match (find_tag(&fields, "59"), &sub_fields) {
        (Some(n), _) => n,
        (None, Some(subs)) => find_tag(subs, "03").unwrap_or(""),
        (None, None) => "",
    };
    let name = name.trim();
    Ok(ThaiQrInfo {
        account_name: if name.is_empty() {
            None
        } else {
            Some(name.to_string())
        },
    })
}

/// First value stored under `tag` in a parsed field list.
fn find_tag<'a>(fields: &[(&'a str, &'a str)], tag: &str) -> Option<&'a str> {
    fields.iter().find_map(|&(id, value)| (id == tag).then_some(value))
}

/// Split an EMVCo TLV string into `(id, value)` pairs: 2-digit id, 2-digit
/// decimal length, that many bytes of value, repeated to the exact end.
fn parse_tlv(s: &str) -> Result<Vec<(&str, &str)>, String> {
    let bytes = s.as_bytes();
    let mut fields = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        if bytes.len() - i < 4 {
            return Err("truncated TLV header".to_string());
        }
        if !bytes[i].is_ascii_digit() || !bytes[i + 1].is_ascii_digit() {
            return Err("TLV id must be 2 digits".to_string());
        }
        if !bytes[i + 2].is_ascii_digit() || !bytes[i + 3].is_ascii_digit() {
            return Err("TLV length must be 2 digits".to_string());
        }
        let id = &s[i..i + 2];
        let len: usize = s[i + 2..i + 4]
            .parse()
            .map_err(|_| "TLV length must be 2 digits".to_string())?;
        let end = i + 4 + len;
        if end > bytes.len() {
            return Err("TLV value overruns string".to_string());
        }
        fields.push((id, &s[i + 4..end]));
        i = end;
    }
    Ok(fields)
}

/// CRC-16/CCITT-FALSE (poly 0x1021, init 0xFFFF, no reflection, no xor-out)
/// — the checksum EMVCo QR puts in tag 63.
fn crc16_ccitt_false(data: &[u8]) -> u16 {
    let mut crc: u16 = 0xffff;
    for &byte in data {
        crc ^= u16::from(byte) << 8;
        for _ in 0..8 {
            crc = if crc & 0x8000 != 0 { (crc << 1) ^ 0x1021 } else { crc << 1 };
        }
    }
    crc
}

#[cfg(test)]
mod tests {
    use super::*;

    const A: &str = "00020101021130820016A00000067701011201150107537000882050219UK164060HT0227271MI0316WACHIRAWITHYADEE53037645802TH62080704000063048CE1";
    const B: &str = "00020101021130860016A00000067701011201150107537000882050219J3142070AC00726533H0320MISSKAMONRATSUTONGSA53037645802TH6208070400006304A25C";

    /// Append the correct CRC to a body that already ends in "6304", so the
    /// negative cases below fail on their actual rule, not a stale checksum.
    fn with_crc(body_without_crc_value: &str) -> String {
        let crc = crc16_ccitt_false(body_without_crc_value.as_bytes());
        format!("{}{:04X}", body_without_crc_value, crc)
    }

    #[test]
    fn accepts_static_qr_a() {
        let info = validate(A).unwrap();
        assert_eq!(info.account_name.as_deref(), Some("WACHIRAWITHYADEE"));
    }

    #[test]
    fn accepts_static_qr_b() {
        let info = validate(B).unwrap();
        assert_eq!(info.account_name.as_deref(), Some("MISSKAMONRATSUTONGSA"));
    }

    #[test]
    fn rejects_flipped_crc_digit() {
        let mut p = A.to_string();
        let last = p.pop().unwrap();
        p.push(if last == '9' { '8' } else { '9' });
        let err = validate(&p).unwrap_err();
        assert!(err.contains("CRC"), "{}", err);
    }

    #[test]
    fn rejects_dynamic_qr_with_valid_crc() {
        let body = A[..A.len() - 4].replace("010211", "010212");
        let err = validate(&with_crc(&body)).unwrap_err();
        assert!(err.contains("dynamic"), "{}", err);
    }

    #[test]
    fn rejects_amount_with_valid_crc() {
        let body = A[..A.len() - 4].replace("5802TH", "5406100.005802TH");
        let err = validate(&with_crc(&body)).unwrap_err();
        assert!(err.contains("amount"), "{}", err);
    }

    #[test]
    fn rejects_usd_with_valid_crc() {
        let body = A[..A.len() - 4].replace("5303764", "5303840");
        let err = validate(&with_crc(&body)).unwrap_err();
        assert!(err.contains("764"), "{}", err);
    }

    #[test]
    fn rejects_truncated() {
        assert!(validate(&A[..A.len() - 7]).is_err());
    }

    #[test]
    fn rejects_empty() {
        assert!(validate("").is_err());
    }

    #[test]
    fn rejects_duplicate_tags_with_valid_crc() {
        let body = A[..A.len() - 4].replace("5802TH", "5802TH5802US");
        let err = validate(&with_crc(&body)).unwrap_err();
        assert!(err.contains("duplicate"), "{}", err);
    }
}
