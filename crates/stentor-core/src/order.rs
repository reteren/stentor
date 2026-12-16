//! The order of the channels: what plays goes left, the rest keeps its place.

/// Moves the playing items to the front. Among the playing and among the quiet ones the order stays.
pub fn playing_first<T>(items: &mut [T], playing: impl Fn(&T) -> bool) {
    items.sort_by_key(|item| !playing(item));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_plays_goes_left_and_the_rest_keeps_its_order() {
        let mut programs =
            [("discord", false), ("spotify", true), ("steam", false), ("game", true), ("edge", false)];
        playing_first(&mut programs, |p| p.1);
        let names: Vec<&str> = programs.iter().map(|p| p.0).collect();
        assert_eq!(names, ["spotify", "game", "discord", "steam", "edge"]);
    }

    #[test]
    fn nothing_moves_when_all_play_or_none_does() {
        let mut programs = [("a", false), ("b", false), ("c", false)];
        playing_first(&mut programs, |p| p.1);
        assert_eq!(programs.map(|p| p.0), ["a", "b", "c"]);
    }
}
