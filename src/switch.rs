//! A setting that is on or off, for the menus and the settings file.

pub struct Switch<T: 'static> {
    /// Its name in the settings file.
    pub key: &'static str,
    pub name: &'static str,
    pub help: &'static str,
    /// Where it is among the settings `T`.
    pub of: fn(&mut T) -> &mut bool,
}

impl<T: Copy> Switch<T> {
    pub fn is_on(&self, mut set: T) -> bool {
        *(self.of)(&mut set)
    }
}
