//! NexBox Rune Lane C shared base crate.
//!
//! Holds the stable, page-independent foundation modules (theme, glass, icons, images, fonts,
//! i18n and i18n_data tables, and the backend api bridge). Because this is its own crate, Cargo
//! recompiles it only when one of these files changes — page/view/shell iterations reuse its
//! cached `.rlib` without re-running type checking or codegen on ~20k lines (incl. the 18k-line
//! `i18n_data` table).

pub mod api;
pub mod fonts;
pub mod glass;
pub mod i18n;
pub mod i18n_data;
pub mod icons;
pub mod images;
pub mod theme;
