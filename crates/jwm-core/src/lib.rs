//! Domain logic for the modern JW Multimedia + rewrite.
//!
//! The original application (JMultimedia.exe 2.7.0.0, .NET Framework 4.7.2,
//! WinForms + DevExpress) stores its configuration in `config\config` and
//! `config\setting.xml`, its language profiles in `perfiles.txt` and its
//! meeting data in plain-text files. This crate re-implements those concepts
//! from scratch with a clean, cross-platform JSON model.

pub mod bible;
pub mod config;
pub mod countdown;
pub mod jworg;
pub mod library;
pub mod lists;
pub mod meeting;
pub mod profiles;
pub mod remote;
pub mod scriptures;

pub use bible::{BibleVerse, EpubBook, EpubInfo, Section, TocEntry};
pub use config::{BibleConfig, Color, Config, CountdownDisplay, TextTemplate};
pub use countdown::{Assignment, AssignmentView, CountdownEngine, CountdownSnapshot};
pub use jworg::{JwItem, JwResult};
pub use library::{scan, Library, MediaItem, MediaKind};
pub use lists::parse_list_file;
pub use profiles::{load_profiles, Profile};
pub use remote::{RemoteHandle, RemoteState};
pub use scriptures::{ScriptureGroup, ScriptureRef};
