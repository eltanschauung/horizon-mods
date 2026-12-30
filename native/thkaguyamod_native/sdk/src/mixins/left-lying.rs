// Sakuya's knives are never picked up. The host's own pickup lifts the item out of the level, where
// `item_picked_up` can't read what it is.
fn left_lying(item: &ItemEntity) -> ::core::ops::ControlFlow<bool> {
    if matches!(&*item.stack.item, "lunatic:throwing_knives" | "thkaguyamod:throwing_knives") {
        ::core::ops::ControlFlow::Break(false)
    } else {
        ::core::ops::ControlFlow::Continue(())
    }
}
