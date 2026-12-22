//! Commands for dropped files, the image picker and clipboard bitmaps.
//! A text paste takes precedence unless the user explicitly chose Paste picture.
use super::*;
use image::ImageEncoder;
use nsx_application::rich::MAX_IMAGE_BYTES;
use std::path::Path;

#[derive(Debug, Clone)]
pub(super) enum Action {
    Pick,
    Clipboard,
    Dropped(PathBuf),
    Read(Target, Result<Option<Asset>, String>),
    Stored(Target, Result<String, String>),
}

#[derive(Clone, Debug)]
pub(super) struct Target {
    tab: Id,
    revision: u64,
    caret: ed::Cursor,
    path: Option<PathBuf>,
    rich: bool,
}

impl Target {
    fn new(t: &Tab) -> Self {
        Self {
            tab: t.id,
            revision: t.history.revision,
            caret: t.buffer.cursor(),
            path: t.file.as_ref().map(|f| f.path.clone()),
            rich: t.rich.is_some(),
        }
    }
    fn current(&self, t: &Tab) -> bool {
        t.id == self.tab
            && t.history.revision == self.revision
            && t.file.as_ref().map(|f| &f.path) == self.path.as_ref()
            && t.rich.is_some() == self.rich
            && (self.rich || t.language == "md")
    }
}
#[derive(Clone)]
pub(super) struct Asset {
    source: Option<PathBuf>,
    data: Arc<Vec<u8>>,
    extension: String,
}
impl std::fmt::Debug for Asset {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Picture")
    }
}
pub(super) struct Pending(Target, Asset);

fn extension(path: &Path) -> Option<String> {
    let ext = path.extension()?.to_str()?.to_ascii_lowercase();
    matches!(
        ext.as_str(),
        "jpg" | "jpeg" | "png" | "gif" | "webp" | "svg"
    )
    .then_some(ext)
}

fn png(width: usize, height: usize, rgba: &[u8]) -> Result<Asset, String> {
    if width == 0
        || height == 0
        || width > 8192
        || height > 8192
        || width * height > 16 * 1024 * 1024
        || rgba.len() != width * height * 4
    {
        return Err("Clipboard picture is too large or invalid.".into());
    }
    let mut data = Vec::new();
    image::codecs::png::PngEncoder::new(&mut data)
        .write_image(
            rgba,
            width as u32,
            height as u32,
            image::ExtendedColorType::Rgba8,
        )
        .map_err(|_| "Could not encode the clipboard picture.")?;
    if data.len() > MAX_IMAGE_BYTES {
        return Err("Clipboard picture exceeds 4 MiB.".into());
    }
    Ok(Asset {
        data: Arc::new(data),
        extension: "png".into(),
        source: None,
    })
}
fn clipboard() -> Result<Asset, String> {
    let mut clipboard = arboard::Clipboard::new().map_err(|_| "The clipboard is unavailable.")?;
    let pixels = clipboard
        .get_image()
        .map_err(|_| "Copy a picture to the clipboard first.")?;
    png(pixels.width, pixels.height, &pixels.bytes)
}

fn load_file(services: &dyn Services, path: PathBuf, rich: bool) -> Result<Asset, String> {
    let extension = extension(&path).ok_or("Choose a supported picture file.")?;
    let data = services.read_picture(&path)?;
    let handle = crate::rich::pictures::thumbnail(&data)?;
    if rich
        && !matches!(
            image::guess_format(&data),
            Ok(image::ImageFormat::Jpeg | image::ImageFormat::Png)
        )
    {
        if let iced::widget::image::Handle::Rgba {
            width,
            height,
            pixels,
            ..
        } = handle
        {
            return png(width as usize, height as usize, &pixels);
        }
        return Err("Use a PNG or JPEG for this rich note.".into());
    }
    Ok(Asset {
        source: Some(path),
        data: Arc::new(data),
        extension,
    })
}

impl App {
    pub(super) fn picture_action(&mut self, a: Action) -> Task<Msg> {
        use Action::*;
        match a {
            Dropped(path) if extension(&path).is_none() => return self.update(Msg::Paths(vec![path])),
            _ if self.tab().mode==Mode::Preview=>{
                self.tell("Exit Reading Mode to insert a picture.");
                return Task::none()
            }
            Read(_, Ok(None)) => return focus_editor(),
            Read(target, result) => {
                if !target.current(self.tab()) {
                    self.tell("The note changed. Insert the picture again.");
                    return Task::none();
                }
                match result {
                    Ok(Some(asset)) => return self.insert_asset(target,asset),
                    Err(e) => self.tell(e),
                    _ => {}
                }
            }
            Stored(target, result) => match result {
                Ok(name) if target.current(self.tab()) => {
                    self.ensure_source();
                    self.tab_mut().buffer.move_to(target.caret);
                    let insertion = format!("![Picture]({name})");
                    self.tab_mut().edit(ed::Action::Edit(ed::Edit::Paste(Arc::new(insertion))));
                    self.changed();
                    self.tell("Picture linked. Keep the picture file with the note.");
                    return focus_editor();
                }
                Ok(_) => self.tell(
                    "The note changed. The picture was saved beside the note without inserting a link."
                ),
                Err(e) => self.tell(e),
            },
            input => {
                let t = self.tab();
                if t.language != "md" && t.rich.is_none() {
                    self.tell("Choose a Markdown or rich note to insert a picture.");
                    return Task::none();
                }
                let target = Target::new(t);
                let rich = target.rich;
                let services = self.services.clone();
                return effects::work(
                    move || {
                        let path = match input {
                            Dropped(path) => path,
                            Clipboard => return clipboard().map(Some),
                            Pick => {
                                let Some(path) = rfd::FileDialog::new()
                                    .add_filter("Picture", &["png","jpg","jpeg","webp","gif","svg"])
                                    .pick_file()
                                else { return Ok(None) };
                                path
                            }
                            _ => unreachable!(),
                        };
                        load_file(&*services,path,rich).map(Some)
                    },
                    move |r| Msg::Picture(Read(target.clone(), r)),
                );
            }
        }
        Task::none()
    }

    fn insert_asset(&mut self, target: Target, asset: Asset) -> Task<Msg> {
        if target.rich {
            self.tab_mut().buffer.move_to(target.caret);
            return self.embed_bytes(Arc::unwrap_or_clone(asset.data));
        }
        let Some(path) = target.path.clone() else {
            if self.saving.is_some() {
                self.tell("Wait for the current save before adding a picture.");
                return Task::none();
            }
            self.tell("Save the Markdown note first to choose its picture folder.");
            self.pending_picture = Some(Pending(target, asset));
            return self.save(true, false);
        };
        let services = self.services.clone();
        effects::work(
            move || {
                services.attach_picture(
                    &path,
                    asset.source.as_deref(),
                    &asset.data,
                    &asset.extension,
                )
            },
            move |r| Msg::Picture(Action::Stored(target.clone(), r)),
        )
    }

    pub(super) fn picture_after_save(&mut self, id: Id, rev: u64, ok: bool) -> Task<Msg> {
        if self.pending_picture.as_ref().is_some_and(|p| p.0.tab == id)
            && let Some(Pending(mut target, asset)) = self.pending_picture.take()
            && ok
            && self.tab().id == id
            && target.revision == rev
        {
            target.path = self.tab().file.as_ref().map(|f| f.path.clone());
            if target.path.is_some() && target.current(self.tab()) {
                return self.insert_asset(target, asset);
            }
            self.tell("The note changed while saving. Insert the picture again.");
        }
        Task::none()
    }
}

#[test]
fn clipboard_rgba_is_checked_and_stored_as_png() {
    assert!(png(10000, 10000, &[]).is_err());
    assert!(png(4, 1, &[0; 3]).is_err());
    let pixels = [17, 61, 215, 255, 255, 0, 0, 96];
    let asset = png(2, 1, &pixels).unwrap();
    assert!(asset.source.is_none());
    assert_eq!(
        image::guess_format(&asset.data).unwrap(),
        image::ImageFormat::Png
    );
    assert_eq!(
        image::load_from_memory(&asset.data)
            .unwrap()
            .to_rgba8()
            .as_raw(),
        &pixels
    );
}
