//! SigmaOS-stream — M3U/M3U8 playlist parsing for IPTV/media streams.
//!
//! Handles `#EXTM3U`, `#EXTINF:duration attrs,name`, `#EXTGRP:`,
//! `#KODIPROP:`, `#EXTVLCOPT:`, and URI lines. Inspired by
//! xdg-mime playlist conventions and Kodi M3U handling.

#[derive(Debug, Clone, PartialEq)]
pub struct Channel {
    pub name: String,
    pub url: String,
    pub category: String,
    pub duration: Option<f64>, // -1 = unknown/live
    pub tvg_id: Option<String>,
    pub tvg_name: Option<String>,
    pub tvg_logo: Option<String>,
    pub group: Option<String>,
    pub ext_vlc: Vec<String>,         // raw #EXTVLCOPT lines
    pub props: Vec<(String, String)>, // #KODIPROP key=value
    pub raw_attrs: String,            // unparsed attr blob
}

#[derive(Debug, Clone)]
pub struct Playlist {
    pub extm3u: bool,
    pub version: Option<String>,
    pub channels: Vec<Channel>,
    pub directives: Vec<String>, // unrecognized # lines
    pub parse_errors: Vec<String>,
}

/// Parse `key="value" key2="v2"` attribute blobs — space-separated
/// pairs, quotes may contain spaces/commas.
fn parse_attrs(s: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let b = s.as_bytes();
    let mut i = 0;
    while i < b.len() {
        while i < b.len() && b[i].is_ascii_whitespace() {
            i += 1;
        }
        if i >= b.len() {
            break;
        }
        let ks = i;
        while i < b.len() && b[i] != b'=' && !b[i].is_ascii_whitespace() {
            i += 1;
        }
        let key = s[ks..i].to_string();
        while i < b.len() && b[i].is_ascii_whitespace() {
            i += 1;
        }
        if i < b.len() && b[i] == b'=' {
            i += 1;
            while i < b.len() && b[i].is_ascii_whitespace() {
                i += 1;
            }
            let val = if i < b.len() && b[i] == b'"' {
                i += 1;
                let vs = i;
                while i < b.len() && b[i] != b'"' {
                    if b[i] == b'\\' {
                        i += 1;
                    }
                    i += 1;
                }
                let v = s[vs..i].to_string();
                i += 1; // closing quote
                v
            } else {
                let vs = i;
                while i < b.len() && !b[i].is_ascii_whitespace() {
                    i += 1;
                }
                s[vs..i].to_string()
            };
            out.push((key, val));
        }
    }
    out
}

/// Parse an M3U/M3U8 playlist.
pub fn parse(text: &str) -> Playlist {
    let mut pl = Playlist {
        extm3u: false,
        version: None,
        channels: vec![],
        directives: vec![],
        parse_errors: vec![],
    };
    let mut pending: Option<Channel> = None;
    let mut last_group: Option<String> = None;

    for raw in text.lines() {
        let line = raw.trim_end_matches('\r').trim();
        if line.is_empty() {
            continue;
        }
        if let Some(body) = line.strip_prefix('#') {
            let upper = body.to_uppercase();
            if upper.starts_with("EXTM3U") {
                pl.extm3u = true;
                if let Some(v) = body.strip_prefix("EXTM3U") {
                    let v = v.trim();
                    if !v.is_empty() {
                        pl.version = Some(v.to_string());
                    }
                }
            } else if upper.starts_with("EXTINF:") {
                // duration is first comma-separated token; attrs follow
                let rest = &body[7..]; // after "EXTINF:" (case preserved)
                                       // name is after the LAST comma (attrs may contain commas)
                let (attr_part, name_part) = match rest.rfind(',') {
                    Some(i) => (&rest[..i], rest[i + 1..].trim().to_string()),
                    None => (rest, String::new()),
                };
                // attr_part = "-1 tvg-id=... tvg-logo=..." — duration first
                let (dur_tok, attrs_blob) = match attr_part.find(char::is_whitespace) {
                    Some(i) => (attr_part[..i].trim(), attr_part[i..].trim()),
                    None => (attr_part.trim(), ""),
                };
                let duration = dur_tok.parse::<f64>().ok();
                let attrs_blob = attrs_blob.to_string();
                let attrs = parse_attrs(&attrs_blob);
                let mut ch = Channel {
                    name: name_part,
                    url: String::new(),
                    category: String::new(),
                    duration,
                    tvg_id: None,
                    tvg_name: None,
                    tvg_logo: None,
                    group: last_group.clone(),
                    ext_vlc: vec![],
                    props: vec![],
                    raw_attrs: attrs_blob,
                };
                for (k, v) in attrs {
                    match k.to_uppercase().as_str() {
                        "TVG-ID" => ch.tvg_id = Some(v),
                        "TVG-NAME" => ch.tvg_name = Some(v),
                        "TVG-LOGO" => ch.tvg_logo = Some(v),
                        "GROUP-ID" | "GROUP-TITLE" => ch.group = Some(v),
                        _ => {}
                    }
                }
                if ch.category.is_empty() {
                    ch.category = ch.group.clone().unwrap_or_default();
                }
                pending = Some(ch);
            } else if let Some(g) = body.strip_prefix("EXTGRP:") {
                last_group = Some(g.trim().to_string());
                pl.directives.push(format!("EXTGRP:{}", g.trim()));
            } else if let Some(kv) = body.strip_prefix("KODIPROP:") {
                if let Some((k, v)) = kv.split_once('=') {
                    let target = pending.as_mut().or_else(|| pl.channels.last_mut());
                    if let Some(ch) = target {
                        ch.props.push((k.trim().to_string(), v.trim().to_string()));
                    }
                }
            } else if let Some(opt) = body.strip_prefix("EXTVLCOPT:") {
                let target = pending.as_mut().or_else(|| pl.channels.last_mut());
                if let Some(ch) = target {
                    ch.ext_vlc.push(opt.trim().to_string());
                }
            } else if upper.starts_with("EXTINF") {
                // EXTINF without colon — malformed
                pl.parse_errors.push(format!("malformed EXTINF: {line}"));
            } else {
                pl.directives.push(line.to_string());
            }
        } else {
            // URI line
            let url = line.trim().to_string();
            match pending.take() {
                Some(mut ch) => {
                    ch.url = url;
                    if ch.category.is_empty() {
                        ch.category = ch.group.clone().unwrap_or_default();
                    }
                    pl.channels.push(ch);
                }
                None => {
                    pl.parse_errors.push(format!("URI without EXTINF: {url}"));
                }
            }
        }
    }
    if pending.is_some() {
        pl.parse_errors
            .push("trailing EXTINF without URI".to_string());
    }
    pl
}

impl Playlist {
    pub fn len(&self) -> usize {
        self.channels.len()
    }
    pub fn is_empty(&self) -> bool {
        self.channels.is_empty()
    }
    pub fn by_category(&self) -> std::collections::BTreeMap<String, usize> {
        let mut m = std::collections::BTreeMap::new();
        for c in &self.channels {
            *m.entry(c.category.clone()).or_insert(0) += 1;
        }
        m
    }
    /// Channels with logos.
    pub fn with_logos(&self) -> usize {
        self.channels
            .iter()
            .filter(|c| c.tvg_logo.is_some())
            .count()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const M3U: &str = "#EXTM3U\n\
#EXTGRP:News\n\
#EXTINF:-1 tvg-id=\"n1\" tvg-logo=\"http://x/l.png\",CNN\n\
http://stream/cnn.m3u8\n\
#EXTINF:3600,Radio One\n\
http://radio/one.mp3\n\
#KODIPROP:inputstream.adaptive.manifest_type=hls\n\
#EXTVLCOPT:http-user-agent=Mozilla\n\
#EXTINF:-1,Plain\n\
file:///tmp/x.ts\n";

    #[test]
    fn parses_channels() {
        let p = parse(M3U);
        assert!(p.extm3u);
        assert_eq!(p.channels.len(), 3);
        assert_eq!(p.channels[0].name, "CNN");
        assert_eq!(p.channels[0].tvg_id.as_deref(), Some("n1"));
        assert_eq!(p.channels[0].category, "News");
        assert_eq!(p.channels[1].duration, Some(3600.0));
        assert_eq!(p.channels[2].url, "file:///tmp/x.ts");
    }

    #[test]
    fn vlc_and_kodi_props() {
        let p = parse(M3U);
        // KODIPROP/EXTVLCOPT after a URI attach to that channel
        // (Radio One, index 1)
        let last = &p.channels[1];
        assert_eq!(last.props.len(), 1);
        assert_eq!(last.ext_vlc.len(), 1);
    }

    #[test]
    fn errors_on_orphan_uri() {
        let p = parse("http://x/y\n#EXTM3U\n#EXTINF:-1,A\nhttp://x/a\n");
        assert!(p.parse_errors.iter().any(|e| e.contains("without EXTINF")));
    }
}
