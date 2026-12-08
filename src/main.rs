use sigmaos_stream::*;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let path = args.get(1).map(String::as_str).unwrap_or("playlist.m3u");
    let text = match std::fs::read_to_string(path) {
        Ok(t) => t,
        Err(e) => {
            eprintln!("read {path}: {e}");
            return;
        }
    };
    let p = parse(&text);
    println!("{path}: {} channels (extm3u={})", p.len(), p.extm3u);
    for (cat, n) in p.by_category() {
        println!("  [{cat}] {n}");
    }
    println!("with logos: {}", p.with_logos());
    for c in p.channels.iter().take(15) {
        let dur = c
            .duration
            .map(|d| format!("{d:.0}s"))
            .unwrap_or_else(|| "live".into());
        println!("  {dur:>6} {:<20} {}", c.name, c.url);
    }
    for e in &p.parse_errors {
        println!("  warn: {e}");
    }
}
