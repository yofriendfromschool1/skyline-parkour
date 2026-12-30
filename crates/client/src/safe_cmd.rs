//! Entity commands that cannot take the game down.
//!
//! A command for something that is gone by the time it applies is a panic in Bevy, and
//! things go all the time: a city makes way for the other, a garment comes off. Changing
//! a single entity has `try_insert`, `try_remove` and `try_despawn`; giving it a child
//! has no such form, and this is it. `clippy.toml` beside this crate bars the others.

use bevy::prelude::*;

/// Attach `child` under `parent`, if both are still there when commands apply. A child
/// whose parent is gone goes with it: on its own it would stand in the world for good.
pub fn try_add_child(commands: &mut Commands, parent: Entity, child: Entity) {
    commands.queue(move |w: &mut World| {
        if w.get_entity(child).is_err() {
            return;
        }
        match w.get_entity_mut(parent) {
            Ok(mut p) => {
                #[allow(clippy::disallowed_methods, reason = "both have just been seen to be there")]
                p.add_child(child);
            }
            Err(_) => {
                w.despawn(child);
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::ecs::system::RunSystemOnce;

    #[test]
    fn a_child_for_a_parent_that_is_gone_goes_too() {
        let mut w = World::new();
        let (parent, child, kept, adopted) = (w.spawn_empty().id(), w.spawn_empty().id(), w.spawn_empty().id(), w.spawn_empty().id());
        w.run_system_once(move |mut commands: Commands| {
            commands.entity(parent).try_despawn();
            try_add_child(&mut commands, parent, child);
            try_add_child(&mut commands, kept, adopted);
            // And a child that is gone is nothing to attach.
            try_add_child(&mut commands, kept, parent);
        })
        .unwrap();
        assert!(w.get_entity(child).is_err(), "left standing on its own");
        assert_eq!(w.get::<ChildOf>(adopted).map(ChildOf::parent), Some(kept));
        assert_eq!(w.get::<Children>(kept).map(|c| c.len()), Some(1));
    }
}
