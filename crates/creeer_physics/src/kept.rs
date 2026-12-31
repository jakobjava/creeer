//! Memory the solver's large arrays are made in, kept when they are done with and used again.
//!
//! A blow on a bench makes some forty arrays of 16 to 120 kB: matrices, their answers, joint systems.
//! Windows' heap gives such a block back to the system as soon as it is freed and gets it anew page by
//! page, and every core is told of it. That was a tenth of the worst tick (ADR-0164). What an array
//! holds is never seen by the next: it comes empty.

use creeer_math::glam::DMat3;
use std::ops::{Deref, DerefMut};
use std::sync::{Mutex, PoisonError};

/// Arrays kept of each kind at most, and the largest (bytes): what several blows at once need. The rest
/// is given back.
const MOST: usize = 64;
const LARGEST: usize = 512 * 1024;
/// Smaller ones cost nothing to speak of: not kept.
const LEAST: usize = 8 * 1024;

/// The arrays kept of one kind.
pub(crate) type Pool<T> = Mutex<Vec<Vec<T>>>;

/// What such arrays are made of.
pub(crate) trait Element: Copy + 'static {
    fn pool() -> &'static Pool<Self>;
}

impl Element for DMat3 {
    fn pool() -> &'static Pool<Self> {
        static KEPT: Pool<DMat3> = Mutex::new(Vec::new());
        &KEPT
    }
}

/// An array whose memory is kept when it is dropped.
#[derive(Debug)]
pub(crate) struct Kept<T: Element>(Vec<T>);

impl<T: Element> Kept<T> {
    /// An empty one with room for `room`: the smallest kept that has it.
    pub fn with_room(room: usize) -> Self {
        if room * size_of::<T>() < LEAST {
            return Self(Vec::with_capacity(room));
        }
        let mut pool = T::pool().lock().unwrap_or_else(PoisonError::into_inner);
        let fits = (pool.iter().enumerate())
            .filter(|(_, v)| v.capacity() >= room)
            .min_by_key(|(_, v)| v.capacity())
            .map(|(i, _)| i);
        match fits {
            Some(i) => Self(pool.swap_remove(i)),
            None => {
                drop(pool);
                Self(Vec::with_capacity(room))
            }
        }
    }

    /// `count` times `value`.
    pub fn filled(value: T, count: usize) -> Self {
        let mut new = Self::with_room(count);
        new.0.resize(count, value);
        new
    }
}

impl<T: Element> Drop for Kept<T> {
    fn drop(&mut self) {
        let bytes = self.0.capacity() * size_of::<T>();
        if !(LEAST..=LARGEST).contains(&bytes) {
            return;
        }
        let mut old = std::mem::take(&mut self.0);
        old.clear();
        let mut pool = T::pool().lock().unwrap_or_else(PoisonError::into_inner);
        if pool.len() < MOST {
            pool.push(old);
        }
    }
}

impl<T: Element> Default for Kept<T> {
    fn default() -> Self {
        Self(Vec::new())
    }
}

/// (With the room the first has.)
impl<T: Element> Clone for Kept<T> {
    fn clone(&self) -> Self {
        let mut new = Self::with_room(self.0.capacity());
        new.0.extend_from_slice(&self.0);
        new
    }
}

impl<T: Element> Deref for Kept<T> {
    type Target = Vec<T>;
    fn deref(&self) -> &Vec<T> {
        &self.0
    }
}

impl<T: Element> DerefMut for Kept<T> {
    fn deref_mut(&mut self) -> &mut Vec<T> {
        &mut self.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Used again, an array is as good as new, and the largest are given back.
    #[test]
    fn memory_is_used_again_and_comes_empty() {
        let count = 1237;
        let mut first = Kept::filled(DMat3::IDENTITY, count);
        first[7] = DMat3::ZERO;
        let copy = first.clone();
        assert_eq!(*copy, *first);
        drop((first, copy));
        let again = Kept::filled(DMat3::IDENTITY, count);
        assert_eq!(*again, vec![DMat3::IDENTITY; count]);
        let empty = Kept::<DMat3>::with_room(count);
        assert!(empty.is_empty() && empty.capacity() >= count);
        let huge = 1 + LARGEST / size_of::<DMat3>();
        drop(Kept::filled(DMat3::ZERO, huge));
        let pool = DMat3::pool().lock().expect("not poisoned");
        assert!(pool.len() <= MOST && pool.iter().all(|v| v.capacity() < huge && v.is_empty()));
    }
}
