//! Persistent browsing history, frequency- and recency-ranked omnibox search, and user-initiated history import.
//!
//! `history.sqlite` holds at most 50,000 HTTP(S) pages. History excludes credentialed URLs, local
//! and extension pages, and visits in private or isolated preview contexts. `PRAGMA secure_delete =
//! ON` overwrites deleted records in SQLite pages.
//!
//! History import runs only on explicit user action and reads a private, read-only snapshot of the source database.

pub mod import;
pub mod page;
pub mod search;
pub mod store;

pub use import::{ImportEngine, read_profile_history, read_profile_history_in, sweep_stale_import_dirs};
pub use page::{FoundPage, MAX_PAGES, MAX_TITLE_LENGTH, MAX_URL_LENGTH, PageVisit, bare, page_key, page_title, web_page};
pub use store::HistoryStore;
