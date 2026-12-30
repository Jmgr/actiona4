#![allow(unused)] // TMP

pub use i18n::TranslationKey;

pub mod actions;
pub mod parameters;
pub mod post_run;
pub mod scriptable;
pub mod tree;

pub const EN_US_FTL: &str = include_str!("../locales/en-US.ftl");
