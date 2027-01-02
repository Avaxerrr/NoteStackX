//! Read font metadata concurrently on Windows, retaining fontdb's discovery order.
use fontdb::Database;
use std::path::PathBuf;
use std::{env, fs, thread};

pub(super) fn load(db: &mut Database) {
    let Some(paths) = flat_font_files() else {
        db.load_system_fonts();
        return;
    };
    // Keep the number of concurrent file readers small, even on large machines.
    let workers = thread::available_parallelism()
        .map_or(1, usize::from)
        .min(4);
    if workers == 1 || paths.len() < 32 {
        load_chunk(db, &paths);
        return;
    }

    thread::scope(|scope| {
        let mut chunks = paths.chunks(paths.len().div_ceil(workers));
        let first = chunks.next().unwrap();
        let readers: Vec<_> = chunks
            .map(|chunk| {
                let reader = thread::Builder::new().spawn_scoped(scope, move || {
                    let mut local = Database::new();
                    load_chunk(&mut local, chunk);
                    local
                });
                (chunk, reader)
            })
            .collect();
        load_chunk(db, first);
        // IDs break ties during fallback. Never merge in completion order.
        for (chunk, reader) in readers {
            if let Some(local) = reader.ok().and_then(|handle| handle.join().ok()) {
                for face in local.faces() {
                    db.push_face_info(face.clone());
                }
            } else {
                load_chunk(db, chunk);
            }
        }
    });
}

fn load_chunk(db: &mut Database, files: &[PathBuf]) {
    for path in files {
        // As in fontdb, one inaccessible or invalid font must not block the rest.
        let _ = db.load_font_file(path);
    }
}

// Mirror fontdb 0.23's Windows roots and extensions only for flat directories.
// Leave recursive traversal and link handling to its original implementation.
fn flat_font_files() -> Option<Vec<PathBuf>> {
    let system =
        env::var_os("SYSTEMROOT").map_or_else(|| PathBuf::from(r"C:\Windows"), PathBuf::from);
    let mut roots = vec![system.join("Fonts")];
    if let Ok(home) = env::var("USERPROFILE") {
        let home = PathBuf::from(home);
        roots.push(home.join(r"AppData\Local\Microsoft\Windows\Fonts"));
        roots.push(home.join(r"AppData\Roaming\Microsoft\Windows\Fonts"));
    }
    let mut files = Vec::new();
    for root in roots {
        let Ok(entries) = fs::read_dir(root) else {
            continue;
        };
        for entry in entries.flatten() {
            if !entry.file_type().ok()?.is_file() {
                return None;
            }
            let path = entry.path();
            if matches!(
                path.extension().and_then(|ext| ext.to_str()),
                Some("ttf" | "ttc" | "otf" | "otc" | "TTF" | "TTC" | "OTF" | "OTC")
            ) {
                files.push(path);
            }
        }
    }
    Some(files)
}
