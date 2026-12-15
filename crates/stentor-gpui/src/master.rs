//! The device's own volume in a bay of the frame, after `MasterBay.svelte`.

use crate::ui::KeepHand;
use gpui_kit::{
    div, px, Context, InteractiveElement, IntoElement, ParentElement, StatefulInteractiveElement, Styled,
};

use crate::art::{art, Art};
use crate::channel::{lcd, level_meter, skin_button, slot};
use crate::hand::Target;
use crate::skin::Skin;
use crate::ui::text;
use crate::view::Stentor;

/// Height of the effects under the divider with their margins, and of the divider with its margin.
const BELOW: f32 = 270. + 10. + 56. + 8.;

/// The frame branches down from its top edge, walls off this bay and runs into the divider, which lies over
/// the bay's last hoses: so the bay reaches 56 px below the mixer.
pub fn bay(this: &Stentor, skin: &Skin, low: bool, cx: &mut Context<Stentor>) -> impl IntoElement {
    let master = this.model.master;
    let volume = this.shown_volume(&Target::Master);
    let muted = master.is_some_and(|m| m.muted);
    let peak = if muted { 0. } else { master.map_or(0., |m| m.peak) };
    let tile = |name, h, repeat| Art::Tile { name, tile: (152, h), at: (0, 0), repeat: (true, repeat) };
    // Unlike a program's meter, this one does not turn gray: muted, it is simply empty.
    let led = (skin.color("led"), skin.color("led-off"));
    let percent = (volume * 100.).round() as i32;
    div()
        .absolute()
        .left(px(56.))
        .top_0()
        .w(px(152.))
        .bottom(px(if low { 0. } else { BELOW }))
        .keep_hand()
        .flex()
        .flex_col()
        .child(art(tile("master-bay-top", 100, false)).flex_none().h(px(100.)))
        .child(art(tile("master-bay-mid", 64, true)).flex_1())
        .child(art(tile("master-bay-bottom", 80, false)).flex_none().h(px(80.)))
        .child(
            div()
                .absolute()
                .left(px(32.))
                .w(px(88.))
                .top(px(52.))
                .bottom(px(120.))
                .flex()
                .flex_col()
                .items_center()
                .gap(px(6.))
                .child(text("MASTER", 16., 20., skin.color("text")).h(px(20.)))
                .child(
                    div()
                        .flex_1()
                        .min_h_0()
                        .mt(px(6.))
                        .flex()
                        .flex_row_reverse()
                        .gap(px(12.))
                        .child(level_meter(peak, None, led))
                        .child(slot(this, Target::Master, volume, cx)),
                )
                .child(lcd(
                    format!("{percent}%"),
                    if muted { skin.color("off-text") } else { skin.color("lcd-text") },
                    muted,
                ))
                .child(
                    skin_button("MUTE", if muted { "button-lit" } else { "button" }, muted, skin)
                        .id("master-mute")
                        .active(|s| s.top(px(2.)))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if let Some(m) = this.model.master {
                                this.backend.set_master(&mut this.model, m.volume, !m.muted);
                                cx.notify();
                            }
                        })),
                ),
        )
}
