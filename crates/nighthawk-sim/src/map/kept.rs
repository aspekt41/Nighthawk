//! `Kept<T>`: something a map keeps that's worked out from it (D90).

/// Something a map keeps that's worked out from its tiles (its layout,
/// or its wiring), or nothing if they've changed since. Two maps are
/// equal whatever they keep: it only repeats what the tiles already say.
///
/// `<T>` makes it *generic*: one definition that works for any type
/// `T`, so `Kept<Layout>` and `Kept<Wiring>` are both this.
#[derive(Clone)]
pub(crate) struct Kept<T>(pub(crate) Option<T>);

// Written out rather than derived: deriving `Default` would ask for `T`
// to have a default too, which an empty `Option` doesn't need.
impl<T> Default for Kept<T> {
    fn default() -> Self {
        Kept(None)
    }
}

impl<T> PartialEq for Kept<T> {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

impl<T> Eq for Kept<T> {}

/// Says only whether there's something kept: printing all of it would
/// bury the rest of the map.
impl<T> std::fmt::Debug for Kept<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let state = if self.0.is_some() { "kept" } else { "stale" };
        write!(f, "Kept({state})")
    }
}
