//! One value for each subsystem, app, parameter or command.

use std::marker::PhantomData;
use std::ops::{Index, IndexMut};

/// A handle that can be used to look something up in a [`Table`].
pub trait Key: Copy {
    fn index(self) -> usize;
    /// How many handles of this kind exist.
    fn count() -> usize;
}

/// Holds exactly one value per handle, so looking one up always succeeds.
#[derive(Clone, PartialEq, Debug)]
pub struct Table<K, V> {
    values: Box<[V]>,
    key: PhantomData<K>,
}

impl<K: Key, V> Table<K, V> {
    pub fn filled(value: impl Fn() -> V) -> Self {
        Table { values: (0..K::count()).map(|_| value()).collect(), key: PhantomData }
    }

    pub fn values(&self) -> impl Iterator<Item = &V> {
        self.values.iter()
    }

    pub fn values_mut(&mut self) -> impl Iterator<Item = &mut V> {
        self.values.iter_mut()
    }
}

#[expect(clippy::indexing_slicing, reason = "one value exists for every handle, see `filled`")]
impl<K: Key, V> Index<K> for Table<K, V> {
    type Output = V;
    fn index(&self, key: K) -> &V {
        &self.values[key.index()]
    }
}

#[expect(clippy::indexing_slicing, reason = "one value exists for every handle, see `filled`")]
impl<K: Key, V> IndexMut<K> for Table<K, V> {
    fn index_mut(&mut self, key: K) -> &mut V {
        &mut self.values[key.index()]
    }
}
