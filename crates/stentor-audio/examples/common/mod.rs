//! Shared by the examples that start themselves as a child player.

use std::io::Read;
use std::process::{Child, Command, Stdio};

/// Starts this program again as a player. It cannot outlive the caller.
pub fn spawn_player() -> std::io::Result<Child> {
    Command::new(std::env::current_exe()?).arg("play").stdin(Stdio::piped()).spawn()
}

/// Whether this process is the player. If so, it exits as soon as the parent
/// does, even after a crash: the pipe from the parent closes then.
pub fn is_player() -> bool {
    let player = std::env::args().nth(1).as_deref() == Some("play");
    if player {
        std::thread::spawn(|| {
            let _ = std::io::stdin().read_to_end(&mut Vec::new());
            std::process::exit(0);
        });
    }
    player
}
