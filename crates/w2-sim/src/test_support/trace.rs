//! Fixed-capacity traces for synthetic fixtures, without allocation.
//! Overflow rejects instead of dropping an event, and every equality compares
//! the complete live sequence. Storage is filled from the first pushed value,
//! so element types need neither `Default` nor a placeholder.
use core::ops::{Deref, DerefMut};

#[derive(Clone, Copy)]
pub(crate) struct Trace<T: Copy, const N: usize = 256> {
    values: Option<[T; N]>,
    len: usize,
}
impl<T: Copy, const N: usize> Trace<T, N> {
    pub(crate) const fn new() -> Self {
        Self {
            values: None,
            len: 0,
        }
    }
    pub(crate) fn push(&mut self, value: T) {
        assert!(self.len < N, "synthetic trace capacity exceeded");
        self.values.get_or_insert([value; N])[self.len] = value;
        self.len += 1;
    }
    pub(crate) fn clear(&mut self) {
        self.len = 0;
    }
    pub(crate) fn remove(&mut self, index: usize) -> T {
        let value = self[index];
        let len = self.len;
        if let Some(values) = &mut self.values {
            values.copy_within(index + 1..len, index);
        }
        self.len -= 1;
        value
    }
    pub(crate) fn pop_front(&mut self) -> Option<T> {
        (!self.is_empty()).then(|| self.remove(0))
    }
}
impl<T: Copy, const N: usize> Default for Trace<T, N> {
    fn default() -> Self {
        Self::new()
    }
}
impl<T: Copy, const N: usize> Deref for Trace<T, N> {
    type Target = [T];
    fn deref(&self) -> &[T] {
        self.values
            .as_ref()
            .map_or(&[], |values| &values[..self.len])
    }
}
impl<T: Copy, const N: usize> DerefMut for Trace<T, N> {
    fn deref_mut(&mut self) -> &mut [T] {
        match &mut self.values {
            Some(values) => &mut values[..self.len],
            None => &mut [],
        }
    }
}
impl<T: Copy, const N: usize> Extend<T> for Trace<T, N> {
    fn extend<I: IntoIterator<Item = T>>(&mut self, values: I) {
        for value in values {
            self.push(value);
        }
    }
}
impl<T: Copy, const N: usize> FromIterator<T> for Trace<T, N> {
    fn from_iter<I: IntoIterator<Item = T>>(values: I) -> Self {
        let mut trace = Self::new();
        trace.extend(values);
        trace
    }
}
impl<T: Copy, const N: usize, const M: usize> From<[T; M]> for Trace<T, N> {
    fn from(values: [T; M]) -> Self {
        values.into_iter().collect()
    }
}
impl<T: Copy + core::fmt::Debug, const N: usize> core::fmt::Debug for Trace<T, N> {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_list().entries(self.iter()).finish()
    }
}
impl<T: Copy + PartialEq, const N: usize> PartialEq for Trace<T, N> {
    fn eq(&self, other: &Self) -> bool {
        **self == **other
    }
}
impl<T: Copy + Eq, const N: usize> Eq for Trace<T, N> {}
impl<T: Copy + PartialEq, const N: usize, const M: usize> PartialEq<[T; M]> for Trace<T, N> {
    fn eq(&self, other: &[T; M]) -> bool {
        **self == other[..]
    }
}
