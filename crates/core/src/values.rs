//! Recognizes values that change or identify: numbers, addresses and identifiers.

/// Four short numbers joined by dots. A version such as `3.14.1` stays.
pub fn mask_ipv4(text: &str) -> String {
    let is_part = |c: char| c.is_ascii_digit() || c == '.';
    let mut result = String::new();
    let mut rest = text;
    while let Some(start) = rest.find(is_part) {
        let end = rest[start..]
            .find(|c| !is_part(c))
            .map_or(rest.len(), |size| start + size);
        let run = &rest[start..end];
        let numbers: Vec<_> = run.trim_matches('.').split('.').collect();
        result.push_str(&rest[..start]);
        if numbers.len() == 4 && numbers.iter().all(|n| (1..=3).contains(&n.len())) {
            result.push_str(&run.replace(run.trim_matches('.'), "#"));
        } else {
            result.push_str(run);
        }
        rest = &rest[end..];
    }
    result + rest
}

/// Numbers, addresses and hexadecimal identifiers become `#`.
pub fn mask_values(text: &str) -> String {
    let text = mask_uuids(text);
    // `aa:bb:cc` is an address, while the `add` in `add: failed` is a word.
    let has_address = text.matches(':').count() >= 2;
    let mut result = String::new();
    let mut token = String::new();
    for c in text.chars().map(Some).chain([None]) {
        if let Some(c) = c.filter(|c| c.is_alphanumeric()) {
            token.push(c);
            continue;
        }
        if is_hex_value(&token, has_address) {
            push_mark(&mut result);
        } else {
            for c in token.chars() {
                if c.is_numeric() {
                    push_mark(&mut result)
                } else {
                    result.push(c)
                }
            }
        }
        token.clear();
        result.extend(c);
    }
    join_addresses(&result)
}

/// Addresses of the same kind vary in length: `#:#::#` and `#:#` both become `#`.
fn join_addresses(text: &str) -> String {
    let mut result = String::new();
    let mut rest = text;
    while let Some(start) = rest.find(['#', ':']) {
        let end = rest[start..]
            .find(|c| c != '#' && c != ':')
            .map_or(rest.len(), |size| start + size);
        let run = &rest[start..end];
        result.push_str(&rest[..start]);
        if run.contains('#') {
            // A single colon at the edge is punctuation, as in `code 5:` or `:8080`.
            let edge = |inner: &str| {
                if run.len() - inner.len() == 1 {
                    ":"
                } else {
                    ""
                }
            };
            result.push_str(edge(run.trim_start_matches(':')));
            result.push('#');
            result.push_str(edge(run.trim_end_matches(':')));
        } else {
            result.push_str(run);
        }
        rest = &rest[end..];
    }
    result + rest
}

fn is_hex_value(token: &str, has_address: bool) -> bool {
    let digits = token.strip_prefix("0x").unwrap_or(token);
    !digits.is_empty()
        && digits.chars().all(|c| c.is_ascii_hexdigit())
        && (digits.contains(|c: char| c.is_ascii_digit())
            || digits.len() >= 8
            || (has_address && digits.len() <= 4))
}

fn mask_uuids(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let is_uuid = |part: &[char]| {
        part.iter().enumerate().all(|(i, c)| match i {
            8 | 13 | 18 | 23 => *c == '-',
            _ => c.is_ascii_hexdigit(),
        })
    };
    let mut result = String::new();
    let mut i = 0;
    while i < chars.len() {
        if chars.get(i..i + 36).is_some_and(is_uuid) {
            result.push('#');
            i += 36;
        } else {
            result.push(chars[i]);
            i += 1;
        }
    }
    result
}

fn push_mark(text: &mut String) {
    if !text.ends_with('#') {
        text.push('#');
    }
}

/// Groups of hexadecimal digits joined by at least two colons. A path such as `std::fmt` stays.
pub fn mask_ipv6(text: &str) -> String {
    let is_part = |c: char| c.is_ascii_hexdigit() || c == ':';
    let mut result = String::new();
    let mut rest = text;
    while let Some(start) = rest.find(is_part) {
        let end = rest[start..]
            .find(|c| !is_part(c))
            .map_or(rest.len(), |size| start + size);
        let run = &rest[start..end];
        result.push_str(&rest[..start]);
        let alone = !result.ends_with(char::is_alphanumeric)
            && !rest[end..].starts_with(char::is_alphanumeric);
        let is_address = run.matches(':').count() >= 2
            && run.contains(|c: char| c.is_ascii_digit())
            && run.split(':').all(|part| part.len() <= 4);
        result.push_str(if alone && is_address { "#" } else { run });
        rest = &rest[end..];
    }
    result + rest
}
