//! Local file storage and crash recovery for NoteStackX.
#![forbid(unsafe_code)]

mod disk;
mod documents;
mod pictures;
mod recovery;
pub use pictures::attach_picture;

pub use disk::DiskProbe;
pub use documents::{Encoding, Ending, Loaded, Stamp, changed, load, save};
pub use documents::{export_new, read_import};
pub use recovery::{
    Checkpoint, SessionLock, acquire_lock, clear, data_dir, persist, persist_session, restore,
    restore_with_status, try_acquire_lock,
};
