pub fn escape_xml(input: &str) -> String {
    input
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}


pub fn unescape_xml(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut rest = input;
    while let Some(amp) = rest.find('&') {
        out.push_str(&rest[..amp]);
        let after = &rest[amp..];
        if let Some(semi) = after.find(';') {
            let entity = &after[..=semi];
            let decoded = match entity {
                "&amp;" => Some('&'),
                "&lt;" => Some('<'),
                "&gt;" => Some('>'),
                "&quot;" => Some('"'),
                "&apos;" => Some('\''),
                _ if entity.starts_with("&#x") || entity.starts_with("&#X") => {
                    u32::from_str_radix(&entity[3..entity.len() - 1], 16)
                        .ok()
                        .and_then(char::from_u32)
                }
                _ if entity.starts_with("&#") => entity[2..entity.len() - 1]
                    .parse::<u32>()
                    .ok()
                    .and_then(char::from_u32),
                _ => None,
            };
            if let Some(ch) = decoded {
                out.push(ch);
                rest = &after[semi + 1..];
                continue;
            }
        }
        out.push('&');
        rest = &after[1..];
    }
    out.push_str(rest);
    out
}


pub fn find_closing_tag_start(xml: &str, local_name: &str) -> Option<usize> {
    let mut search_from = 0;
    while let Some(rel) = xml[search_from..].find("</") {
        let start = search_from + rel;
        let after = &xml[start + 2..];
        let Some(gt_rel) = after.find('>') else {
            break;
        };
        let close_name = after[..gt_rel].trim();
        let close_local = close_name.rsplit(':').next().unwrap_or(close_name);
        if close_local == local_name {
            return Some(start);
        }
        search_from = start + 2 + gt_rel + 1;
    }
    None
}


pub fn extract_opening_tags<'a>(xml: &'a str, local_name: &str) -> Vec<&'a str> {
    let mut tags = Vec::new();
    let mut search_from = 0;
    while let Some(lt_rel) = xml[search_from..].find('<') {
        let lt = search_from + lt_rel;
        let after_lt = &xml[lt + 1..];
        if after_lt.starts_with('/') || after_lt.starts_with('?') || after_lt.starts_with('!') {
            search_from = lt + 1;
            continue;
        }
        let Some(gt_rel) = after_lt.find('>') else {
            break;
        };
        let tag_header = &after_lt[..gt_rel];
        let tag_name_full = tag_header.split_whitespace().next().unwrap_or("");
        let tag_local = tag_name_full
            .rsplit(':')
            .next()
            .unwrap_or(tag_name_full)
            .trim_end_matches('/');
        if tag_local == local_name {
            tags.push(tag_header);
        }
        search_from = lt + 1 + gt_rel + 1;
    }
    tags
}


pub fn extract_blocks<'a>(xml: &'a str, local_name: &str) -> Vec<&'a str> {
    let mut blocks = Vec::new();
    let mut search_from = 0;
    while let Some(lt_rel) = xml[search_from..].find('<') {
        let lt = search_from + lt_rel;
        let after_lt = &xml[lt + 1..];
        if after_lt.starts_with('/') || after_lt.starts_with('?') || after_lt.starts_with('!') {
            search_from = lt + 1;
            continue;
        }
        let Some(gt_rel) = after_lt.find('>') else {
            break;
        };
        let tag_header = &after_lt[..gt_rel];
        let tag_name_full = tag_header.split_whitespace().next().unwrap_or("");
        let tag_local = tag_name_full
            .rsplit(':')
            .next()
            .unwrap_or(tag_name_full)
            .trim_end_matches('/');
        let content_start = lt + 1 + gt_rel + 1;
        if tag_local == local_name && !tag_header.trim_end().ends_with('/') {
            let rest = &xml[content_start..];
            if let Some(end_idx) = find_closing_tag_start(rest, local_name) {
                blocks.push(&rest[..end_idx]);
                search_from = content_start + end_idx;
                continue;
            }
            break;
        }
        search_from = content_start;
    }
    blocks
}


pub fn extract_xml_value(xml: &str, local_name: &str) -> Option<String> {
    let mut search_from = 0;
    while let Some(lt_rel) = xml[search_from..].find('<') {
        let lt = search_from + lt_rel;
        let after_lt = &xml[lt + 1..];
        if after_lt.starts_with('/') || after_lt.starts_with('?') || after_lt.starts_with('!') {
            search_from = lt + 1;
            continue;
        }
        let gt_rel = after_lt.find('>')?;
        let tag_header = &after_lt[..gt_rel];
        let tag_name_full = tag_header.split_whitespace().next().unwrap_or("");
        let tag_local = tag_name_full
            .rsplit(':')
            .next()
            .unwrap_or(tag_name_full)
            .trim_end_matches('/');
        if tag_local == local_name && !tag_header.trim_end().ends_with('/') {
            let content_start = lt + 1 + gt_rel + 1;
            let rest = &xml[content_start..];
            let end_idx = find_closing_tag_start(rest, local_name)?;
            return Some(unescape_xml(rest[..end_idx].trim()));
        }
        search_from = lt + 1 + gt_rel + 1;
    }
    None
}


pub fn extract_attr(tag: &str, attr_name: &str) -> Option<String> {
    for quote in ['"', '\''] {
        let needle = format!("{}={}", attr_name, quote);
        let mut offset = 0;
        while let Some(rel) = tag[offset..].find(&needle) {
            let idx = offset + rel;
            let valid_boundary = idx == 0
                || tag[..idx]
                    .chars()
                    .last()
                    .is_some_and(|c| c.is_whitespace());
            if valid_boundary {
                let after = &tag[idx + needle.len()..];
                if let Some(end) = after.find(quote) {
                    return Some(unescape_xml(&after[..end]));
                }
                return None;
            }
            offset = idx + needle.len();
        }
    }
    None
}


pub fn valid_http_url(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.starts_with("http://") || trimmed.starts_with("https://") {
        Some(trimmed.to_string())
    } else {
        None
    }
}

