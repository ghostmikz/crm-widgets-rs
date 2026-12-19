use std::sync::atomic::{AtomicBool, Ordering};

static EN: AtomicBool = AtomicBool::new(false);

pub fn set_en(v: bool) {
    EN.store(v, Ordering::Relaxed);
}

pub fn en() -> bool {
    EN.load(Ordering::Relaxed)
}

#[macro_export]
macro_rules! tr {
    ($mn:literal, $en:literal) => {
        if $crate::i18n::en() { String::from($en) } else { String::from($mn) }
    };
    ($mn:literal, $en:literal, $($a:expr),+) => {
        if $crate::i18n::en() { format!($en, $($a),+) } else { format!($mn, $($a),+) }
    };
}
