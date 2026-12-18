//! A test's draws, written down: a `RandomSource` that answers from a list. The law draws from
//! `math::JavaRandom` and nothing else; a test that wants a gate to fire on a chosen tick hands the
//! law this instead, and a list that runs out is the test's mistake, named.
#![allow(dead_code)]

use std::cell::Cell;
use std::rc::Rc;

use law::math::RandomSource;

/// One written draw: what the test says the generator returned.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Draw { Int(i32), Float(f32), Double(f64) }

impl Draw {
    pub fn into_replay(self) -> law::math::ReplayDraw {
        match self {
            Self::Int(v) => law::math::ReplayDraw::Int(v),
            Self::Float(v) => law::math::ReplayDraw::Float(v),
            Self::Double(v) => law::math::ReplayDraw::Double(v),
        }
    }
}

pub fn replay_draws(values: &[Draw]) -> Vec<law::math::ReplayDraw> {
    values.iter().copied().map(Draw::into_replay).collect()
}

/// The draws, in the order the AI takes them, taken once each; `taken` is shared so a test can read
/// the count after handing the record to a world.
#[derive(Clone, Debug, Default)]
pub struct Record { values: Vec<Draw>, at: Rc<Cell<usize>> }

impl Record {
    pub fn new(values: &[Draw]) -> Self { Self { values: values.to_vec(), at: Rc::new(Cell::new(0)) } }
    pub fn taken(&self) -> usize { self.at.get() }
    /// A second handle on the same count.
    pub fn counter(&self) -> Rc<Cell<usize>> { self.at.clone() }

    fn next(&mut self, want: &str) -> Draw {
        let at = self.at.get();
        let Some(&draw) = self.values.get(at) else {
            panic!("mob: the AI asked for draw {at} ({want}) and the record ends at {}", self.values.len())
        };
        self.at.set(at + 1);
        draw
    }
}

impl RandomSource for Record {
    fn next_int(&mut self, bound: i32) -> i32 {
        match self.next("nextInt") {
            Draw::Int(v) if v >= 0 && v < bound => v,
            other => panic!("mob: nextInt({bound}) recorded {other:?}, which is not a draw in range"),
        }
    }
    fn next_float(&mut self) -> f32 {
        match self.next("nextFloat") {
            Draw::Float(v) if (0.0..1.0).contains(&v) => v,
            other => panic!("mob: nextFloat recorded {other:?}, which is not a draw in [0, 1)"),
        }
    }
    fn next_double(&mut self) -> f64 {
        match self.next("nextDouble") {
            Draw::Double(v) if (0.0..1.0).contains(&v) => v,
            other => panic!("mob: nextDouble recorded {other:?}, which is not a draw in [0, 1)"),
        }
    }
}

/// The nine candidates `RandomPos.generateRandomPos` draws and drops after the first: 27 `nextInt`s.
pub fn dropped() -> [Draw; 27] { [Draw::Int(0); 27] }

/// A point's draws: the land float, the first candidate's three ints, and the nine dropped.
pub fn point(float: f32, first: [i32; 3]) -> Vec<Draw> {
    [&[Draw::Float(float), Draw::Int(first[0]), Draw::Int(first[1]), Draw::Int(first[2])][..], &dropped()].concat()
}
