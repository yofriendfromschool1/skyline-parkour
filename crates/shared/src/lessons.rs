//! What the school teaches, in three stages. Each lesson is a place to stand, words that
//! name the keys somebody really has, and what has to happen for it to count.

use crate::loadout::Loadout;
use crate::movement::{MoveEvent, RollGrade};
use crate::tricks::Trick;
use crate::trials::passed;
use glam::Vec3;

#[derive(Clone, Debug)]
pub struct Lesson {
    pub title: &'static str,
    /// Names of actions in braces stand for the keys they are on.
    pub say: &'static str,
    /// Where it begins, and where one is put back to.
    pub start: Vec3,
    pub yaw: f32,
    /// Worn for this one.
    pub kit: Loadout,
    /// This before anything else counts.
    pub first: Option<Trick>,
    /// Any one of these has to be done; none if it is empty.
    pub tricks: &'static [Trick],
    /// A roll that takes the whole fall.
    pub roll: bool,
    /// And then this ring reached.
    pub ring: Vec3,
}

#[derive(Clone, Debug)]
pub struct Stage {
    pub name: &'static str,
    pub blurb: &'static str,
    pub lessons: Vec<Lesson>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Learned {
    /// The technique is there; now for the ring.
    Technique,
    Lesson,
}

/// Where a pupil is within a lesson.
#[derive(Clone, Copy, Debug, Default)]
pub struct Pupil {
    pub did: bool,
    begun: bool,
}

impl Pupil {
    pub fn update(&mut self, l: &Lesson, was: Vec3, now: Vec3, events: &[MoveEvent]) -> Option<Learned> {
        let asks = !l.tricks.is_empty() || l.roll;
        if asks && !self.did {
            self.did = events.iter().any(|e| match e {
                MoveEvent::Trick(t) if Some(*t) == l.first => {
                    self.begun = true;
                    false
                }
                MoveEvent::Trick(t) => l.tricks.contains(t) && (self.begun || l.first.is_none()),
                MoveEvent::Rolled(r) => l.roll && r.damage <= 0.0 && r.grade != RollGrade::Late,
                _ => false,
            });
            if self.did && !passed(was, now, l.ring) {
                return Some(Learned::Technique);
            }
        }
        if (self.did || !asks) && passed(was, now, l.ring) {
            *self = Self::default();
            return Some(Learned::Lesson);
        }
        None
    }
}

/// The words of a lesson with real keys in them.
pub fn with_keys(say: &str, key: impl Fn(&str) -> String) -> String {
    let mut out = String::new();
    let mut rest = say;
    while let Some(a) = rest.find('{') {
        let Some(b) = rest[a..].find('}') else { break };
        out += &rest[..a];
        out += &key(&rest[a + 1..a + b]);
        rest = &rest[a + b + 1..];
    }
    out + rest
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_are_put_into_the_words() {
        assert_eq!(with_keys("Hold {A}, then {B}.", |a| format!("[{a}]")), "Hold [A], then [B].");
        assert_eq!(with_keys("Nothing {here", |a| a.into()), "Nothing {here");
    }
}
