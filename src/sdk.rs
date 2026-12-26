//! Stub C-ABI bridge for standalone VISE build (no `bbc_mods.dll` required).

#![allow(dead_code)]

pub fn init() -> bool {
    false
}

pub fn set_dynamic_label(_hash: u32, _text: Option<&str>) {}

pub fn register_switch(
    _group: &str,
    _key: &str,
    _label: &str,
    _help: &str,
    _get: extern "C" fn() -> bool,
    _set: extern "C" fn(bool),
) {
}

pub fn bbc_log(_msg: &str) {}

pub(crate) mod language {
    use std::borrow::Cow;

    pub(crate) fn tr(text: &str) -> Cow<'_, str> {
        Cow::Borrowed(text)
    }
}
