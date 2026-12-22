//! Chinese proofing (M4), split out of `crates/proof` when upstream moved proofing to
//! craft-libs' `craft-proof`.
//!
//! `craft-proof` has nothing Chinese: `zh` resolves to a `ProofLang::Pack` locale with no
//! dictionary, so every word is right (no spelling marks) and its grammar rules only exist for
//! the built-in languages. Chinese paragraphs therefore come back clean from it. These rules are
//! ours and supply the checks that matter: repeated CJK characters and stray spaces around CJK
//! punctuation.

pub mod grammar;

pub use grammar::check;
