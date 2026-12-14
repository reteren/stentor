//! Lists the programs that have an audio session on the default output.
//!
//! Run: `cargo run -p stentor-audio --example sessions`

use stentor_audio::{capture_roots, list_sessions, parent_map};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    wasapi::initialize_mta().ok()?;
    let sessions = list_sessions(None)?;
    let pids: Vec<u32> = sessions.iter().map(|s| s.pid).collect();
    let roots = capture_roots(&pids, &parent_map()?);
    for s in &sessions {
        println!(
            "{:>6}  {:>3.0} %{}{}{}  {}",
            s.pid,
            s.volume * 100.0,
            if s.muted { "  muted" } else { "" },
            if s.active { "  playing" } else { "" },
            if roots.contains(&s.pid) { "" } else { "  (inside another listed program)" },
            s.exe.display()
        );
        println!("        {}", s.instance_id);
    }
    Ok(())
}
