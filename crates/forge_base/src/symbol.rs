//! Identifier interning.

use std::collections::HashMap;

/// An interned string, such as an identifier.
///
/// Comparing two symbols compares integers instead of strings. A symbol only
/// has meaning together with the [`Interner`] that created it.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct Symbol(u32);

impl Symbol {
    /// The index of this symbol in its interner.
    pub const fn index(self) -> usize {
        self.0 as usize
    }
}

/// Deduplicates strings and hands out a [`Symbol`] for each distinct one.
///
/// Symbols are numbered in insertion order, so interning the same strings in
/// the same order always gives the same symbols. The interner is an ordinary
/// value passed explicitly to the stages that need it: there is deliberately
/// no global interner, so every stage stays a function of its inputs.
#[derive(Debug, Default)]
pub struct Interner {
    map: HashMap<Box<str>, Symbol>,
    strings: Vec<Box<str>>,
}

impl Interner {
    /// Creates an empty interner.
    pub fn new() -> Interner {
        Interner::default()
    }

    /// Returns the symbol for `text`, adding it if it has not been seen yet.
    ///
    /// # Panics
    ///
    /// Panics if more than `u32::MAX` distinct strings are interned. Source
    /// files are limited to [`MAX_SOURCE_LEN`](crate::MAX_SOURCE_LEN) bytes,
    /// so real programs cannot reach this.
    pub fn intern(&mut self, text: &str) -> Symbol {
        if let Some(&symbol) = self.map.get(text) {
            return symbol;
        }
        let index = u32::try_from(self.strings.len())
            .expect("the interner holds more than u32::MAX strings");
        let symbol = Symbol(index);
        self.strings.push(text.into());
        self.map.insert(text.into(), symbol);
        symbol
    }

    /// Returns the symbol for `text` if it has already been interned, without
    /// adding it.
    pub fn get(&self, text: &str) -> Option<Symbol> {
        self.map.get(text).copied()
    }

    /// Returns the string for `symbol`, or `None` if `symbol` came from a
    /// different interner.
    pub fn resolve(&self, symbol: Symbol) -> Option<&str> {
        self.strings.get(symbol.index()).map(|text| &**text)
    }

    /// The number of distinct strings interned.
    pub fn len(&self) -> usize {
        self.strings.len()
    }

    /// Whether nothing has been interned yet.
    pub fn is_empty(&self) -> bool {
        self.strings.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn same_text_gives_same_symbol() {
        let mut interner = Interner::new();
        let a = interner.intern("main");
        let b = interner.intern("main");
        assert_eq!(a, b);
        assert_eq!(interner.len(), 1);
    }

    #[test]
    fn distinct_texts_get_distinct_symbols_in_order() {
        let mut interner = Interner::new();
        let symbols: Vec<Symbol> = ["x", "y", "x", "z"]
            .iter()
            .map(|text| interner.intern(text))
            .collect();
        let indices: Vec<usize> = symbols.iter().map(|s| s.index()).collect();
        assert_eq!(indices, [0, 1, 0, 2]);
    }

    #[test]
    fn resolve_round_trips_any_text() {
        let mut interner = Interner::new();
        for text in ["", "_", "fact_iter", "名前", "🦀"] {
            let symbol = interner.intern(text);
            assert_eq!(interner.resolve(symbol), Some(text));
        }
    }

    #[test]
    fn get_does_not_insert() {
        let mut interner = Interner::new();
        assert!(interner.is_empty());
        assert_eq!(interner.get("x"), None);
        assert!(interner.is_empty());
        let x = interner.intern("x");
        assert_eq!(interner.get("x"), Some(x));
    }

    #[test]
    fn foreign_symbols_resolve_to_none() {
        let mut big = Interner::new();
        big.intern("a");
        let b = big.intern("b");
        let small = Interner::new();
        assert_eq!(small.resolve(b), None);
    }
}
