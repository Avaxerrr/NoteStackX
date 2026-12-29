//! Thumbnail handles belong to a single active tab and never enter recovery.
//! Background completions match the requested tab, revision and cache generation.
use super::{Action as RichAction, *};
use base64::{Engine as _, engine::general_purpose::STANDARD};
use iced::widget::{column, image, markdown, scrollable};
use nsx_application::rich::{MAX_IMAGE_BYTES, MAX_IMAGES};
use pulldown_cmark::{Event, Parser, Tag};

mod decode;
mod source;
mod viewer;
pub(crate) use decode::thumbnail;
use source::{Source, source_gallery};
pub(crate) use viewer::LocalPictures;

type Handle = image::Handle;
type Thumbnails = std::collections::BTreeMap<usize, Handle>;

impl Tab {
    pub(crate) fn inline_image(&self, index: usize) -> Option<&Handle> {
        self.pictures
            .get(index)
            .map(|(_, h)| h)
            .or_else(|| self.media.partial.get(&index))
    }
    fn nearby(&self, line: usize) -> bool {
        let top = self
            .source_offset
            .get()
            .map_or(self.scroll.max(0) as usize, |s| s.line);
        let rows = self.page_rows.get().ceil() as usize;
        (top.saturating_sub(8)..=top.saturating_add(rows.max(40) + 8)).contains(&line)
    }
}
#[derive(Default)]
pub(crate) struct Cache {
    pub(crate) gallery: bool,
    pub(crate) selected: Option<usize>,
    hidden: bool,
    file: Option<PathBuf>,
    pending: Option<u64>,
    failures: Vec<String>,
    review: Option<String>,
    scan: Option<u64>,
    rich_failed: bool,
    pub(crate) partial: Thumbnails,
    pub(crate) check_viewport: bool,
}
impl Cache {
    fn invalidate(&mut self) {
        self.selected = None;
        self.pending = None;
        self.failures.clear();
        self.review = None;
        self.scan = None;
        self.rich_failed = false;
        self.partial.clear();
        self.check_viewport = false;
    }
    fn request(&mut self) -> u64 {
        // Reload may reconstruct a tab with its original ID and revision.
        // A new cache must never accept work from the old one.
        use std::sync::atomic::{AtomicU64, Ordering};
        static NEXT: AtomicU64 = AtomicU64::new(1);
        let ticket = NEXT.fetch_add(1, Ordering::Relaxed);
        self.pending = Some(ticket);
        ticket
    }
}

#[derive(Debug, Clone)]
pub(crate) enum Action {
    Visible(Id, u64, String),
    Review(Id, u64, Option<String>),
    Load(Id, u64, String),
    Completed(Id, u64, u64, String, Result<Handle, String>),
    Gallery(Id, u64, u64, Result<Vec<(String, Handle)>, String>),
}

#[derive(Debug, Clone)]
pub(crate) struct Pictures {
    added: Option<(Arc<str>, usize)>,
    handles: Thumbnails,
}

impl App {
    pub(crate) fn refresh_media(&mut self, after_layout: bool) -> Task<Msg> {
        let id = self.tab().id;
        if self.media_owner != Some(id) {
            if let Some(i) = self.media_owner.and_then(|last| self.index(last)) {
                let last = &mut self.tabs[i];
                last.media.invalidate();
                last.pictures.clear();
            }
            self.media_owner = Some(id);
        }
        self.tab_mut().media.check_viewport = false;
        if self.quitting || self.prompt.is_some() || self.palette.is_some() {
            return Task::none();
        }
        let visual = self.visual.is_some();
        // Most Markdown notes have no pictures. Reuse the parser's result
        // and avoid cloning and reparsing the text on an idle tick.
        let no_images = self.visual.as_ref().is_some_and(|v| !v.has_images());
        let t = self.tab_mut();
        if let Some(rich) = &t.rich {
            if t.media.pending.is_none()
                && !t.media.rich_failed
                && !rich.images.is_empty()
                && (!rich.positions.is_empty() || t.media.gallery)
                && t.pictures.len() != rich.images.len()
            {
                // Layout records the actual scroll position during painting.
                // Recheck it once after input, without polling an idle document.
                t.media.check_viewport =
                    !after_layout && rich.positions.keys().any(|&i| t.inline_image(i).is_none());
                if t.media.gallery
                    || rich
                        .positions
                        .iter()
                        .any(|(&i, &line)| t.nearby(line) && t.inline_image(i).is_none())
                {
                    return self.rich_pictures(None, false);
                }
            }
            return Task::none();
        }
        if t.media.file.as_ref() != t.file.as_ref().map(|f| &f.path) {
            t.media.invalidate();
            t.media.file = t.file.as_ref().map(|f| f.path.clone());
            t.pictures.clear();
        }
        if t.media.hidden || t.media.pending.is_some() {
            return Task::none();
        }
        if no_images && !t.media.gallery {
            t.pictures.clear();
            t.media.scan = Some(t.history.revision);
            return Task::none();
        }
        if visual || t.media.gallery {
            if t.media.scan != Some(t.history.revision) && !t.stats_dirty {
                return self.scan_gallery();
            }
        } else {
            t.media.scan = None;
        }
        Task::none()
    }
    pub(crate) fn media_action(&mut self, action: Action) -> Task<Msg> {
        if self.quitting {
            return Task::none();
        }
        match action {
            Action::Gallery(id, rev, ticket, result) => {
                let Some(i) = self.index(id) else {
                    return Task::none();
                };
                let t = &mut self.tabs[i];
                if t.media.pending == Some(ticket) {
                    t.media.pending = None;
                    if rev == t.history.revision {
                        t.pictures = result.unwrap_or_default();
                        if t.media.gallery && t.pictures.is_empty() {
                            t.media.gallery = false;
                            self.tell("No local pictures found. Open Split or Preview to review external images.");
                        }
                    }
                }
            }
            Action::Completed(id, rev, ticket, key, result) => {
                let Some(i) = self.index(id) else {
                    return Task::none();
                };
                let t = &mut self.tabs[i];
                if t.media.pending == Some(ticket) {
                    t.media.pending = None;
                    if rev == t.history.revision
                        && t.media.file.as_ref() == t.file.as_ref().map(|f| &f.path)
                    {
                        match result {
                            Ok(img) => {
                                if t.pictures.len() >= MAX_IMAGES {
                                    t.pictures.remove(0);
                                }
                                t.pictures.push((key, img));
                            }
                            Err(_) => {
                                if t.media.failures.len() < 32 {
                                    t.media.failures.push(key);
                                }
                            }
                        }
                    }
                }
            }
            Action::Review(id, rev, key) => {
                if self.tab().id == id && self.tab().history.revision == rev {
                    self.tab_mut().media.review = key;
                }
            }
            request => {
                let explicit = matches!(&request, Action::Load(..));
                let (Action::Visible(id, rev, key) | Action::Load(id, rev, key)) = request else {
                    unreachable!()
                };
                if explicit
                    && (self.prompt.is_some() || self.palette.is_some() || self.menu.is_some())
                {
                    return Task::none();
                }
                let t = self.tab_mut();
                if t.id != id
                    || t.history.revision != rev
                    || t.rich.is_some()
                    || t.media.hidden
                    || t.mode == Mode::Source
                    || t.media.pending.is_some()
                    || t.pictures.iter().any(|(k, _)| k == &key)
                    || (!explicit
                        && (t.pictures.len() >= MAX_IMAGES
                            || t.media.failures.len() >= 32
                            || t.media.failures.contains(&key)))
                {
                    return Task::none();
                }
                let Some(src) = Source::parse(&key, t.file.as_ref().map(|f| f.path.as_path()))
                else {
                    return Task::none();
                };
                if !src.automatic() && (!explicit || t.media.review.as_ref() != Some(&key)) {
                    return Task::none();
                }
                if explicit {
                    t.media.review = None;
                }
                let token = t.media.request();
                let services = self.services.clone();
                let url = key.clone();
                return effects::work(
                    move || src.read(&*services, &url),
                    move |r| Msg::Media(Action::Completed(id, rev, token, key.clone(), r)),
                );
            }
        }
        Task::none()
    }
    fn scan_gallery(&mut self) -> Task<Msg> {
        let t = self.tab_mut();
        let (id, rev) = (t.id, t.history.revision);
        let ticket = t.media.request();
        t.media.scan = Some(rev);
        let text = t.source();
        let doc = t.file.as_ref().map(|f| f.path.clone());
        let cache = t.pictures.clone();
        let services = self.services.clone();
        effects::work(
            move || Ok(source_gallery(&*services, &text, doc.as_deref(), cache)),
            move |r| Msg::Media(Action::Gallery(id, rev, ticket, r)),
        )
    }
    pub(in crate::rich) fn hide_pictures(&mut self) {
        let t = self.tab_mut();
        t.media.invalidate();
        t.media.gallery = false;
        t.media.hidden = true;
        if t.rich.as_ref().is_none_or(|r| r.positions.is_empty()) {
            t.pictures.clear();
        }
    }

    pub(in crate::rich) fn load_pictures(&mut self, add: bool) -> Task<Msg> {
        if self.tab().rich.is_none() {
            let visual = self.visual.is_some();
            let t = self.tab_mut();
            t.media.invalidate();
            t.media.hidden = false;
            t.media.gallery = t.mode == Mode::Source && !visual;
            if t.media.gallery {
                return self.scan_gallery();
            }
            return Task::none();
        }
        if !add {
            self.tab_mut().media.gallery = true;
            self.tab_mut().media.hidden = false;
        }
        self.rich_pictures(None, add)
    }

    pub(crate) fn embed_bytes(&mut self, bytes: Vec<u8>) -> Task<Msg> {
        self.rich_pictures(Some(bytes), true)
    }

    fn rich_pictures(&mut self, input: Option<Vec<u8>>, add: bool) -> Task<Msg> {
        let t = self.tab_mut();
        let (id, rev) = (t.id, t.history.revision);
        let line = t.buffer.cursor().position.line;
        let Some(rich) = t.rich.clone() else {
            return Task::none();
        };
        if add && rich.images.len() >= MAX_IMAGES {
            self.tell("A note can embed at most eight pictures.");
            return Task::none();
        }
        let all = add || t.media.gallery;
        let mut handles = t.media.partial.clone();
        handles.extend(
            t.pictures
                .iter()
                .enumerate()
                .map(|(i, (_, h))| (i, h.clone())),
        );
        let wanted: Vec<_> = (0..rich.images.len())
            .filter(|i| all || rich.positions.get(i).is_some_and(|&line| t.nearby(line)))
            .collect();
        let token = t.media.request();
        let services = self.services.clone();
        effects::work(
            move || {
                let mut added = None;
                let mut total = 0;
                for index in wanted {
                    if !add && handles.contains_key(&index) {
                        continue;
                    }
                    let data = &rich.images[index];
                    let bytes = STANDARD
                        .decode(data.as_bytes())
                        .map_err(|_| "Invalid picture.")?;
                    total += bytes.len();
                    if let std::collections::btree_map::Entry::Vacant(slot) = handles.entry(index) {
                        slot.insert(thumbnail(&bytes)?);
                    }
                }
                if add {
                    let bytes = if let Some(bytes) = input {
                        bytes
                    } else if let Some(path) = rfd::FileDialog::new()
                        .add_filter("Picture", &["png", "jpg", "jpeg"])
                        .pick_file()
                    {
                        services.read_picture(&path)?
                    } else {
                        return Ok(Pictures { handles, added });
                    };
                    if total + bytes.len() > MAX_IMAGE_BYTES {
                        return Err("Embedded pictures cannot exceed 4 MiB combined.".into());
                    }
                    if !matches!(
                        ::image::guess_format(&bytes),
                        Ok(::image::ImageFormat::Png | ::image::ImageFormat::Jpeg)
                    ) {
                        return Err("Choose a PNG or JPEG for the rich note.".into());
                    }
                    handles.insert(rich.images.len(), thumbnail(&bytes)?);
                    added = Some((STANDARD.encode(bytes).into(), line));
                }
                Ok(Pictures { handles, added })
            },
            move |r| Msg::Rich(RichAction::Pictures(id, rev, token, r)),
        )
    }
    pub(in crate::rich) fn finish_pictures(
        &mut self,
        id: Id,
        rev: u64,
        token: u64,
        r: Result<Pictures, String>,
    ) {
        let Some(i) = self.index(id) else { return };
        if self.quitting || self.tabs[i].media.pending != Some(token) || self.active != i {
            return;
        }
        self.tabs[i].media.pending = None;
        if self.tabs[i].history.revision != rev {
            if r.as_ref().is_ok_and(|p| p.added.is_some()) {
                self.tell("Document changed. Please request the picture again.");
            }
            return;
        }
        let pics = match r {
            Ok(p) => p,
            Err(e) => {
                let media = &mut self.tabs[i].media;
                media.rich_failed = true;
                if i == self.active && self.prompt.is_none() {
                    self.tell(e);
                }
                return;
            }
        };
        if let Some((added, line)) = pics.added
            && let Some(rich) = &self.tabs[i].rich
        {
            let mut rich = rich.as_ref().clone();
            rich.positions.insert(rich.images.len(), line);
            rich.images.push(added);
            self.tabs[i].set_rich(rich);
            self.changed();
        }
        self.tabs[i].media.rich_failed = false;
        let tab = &mut self.tabs[i];
        if tab
            .rich
            .as_ref()
            .is_some_and(|r| r.images.len() == pics.handles.len())
        {
            tab.pictures = pics
                .handles
                .into_values()
                .map(|h| (String::new(), h))
                .collect();
            tab.media.partial.clear();
        } else {
            tab.media.partial = pics.handles;
        }
    }
    pub(crate) fn with_pictures<'a>(&'a self, p: Palette, document: El<'a>) -> El<'a> {
        let t = self.tab();
        if !t.media.gallery
            || self.visual.is_some()
            || t.pictures.is_empty()
            || self.workspace.companion.is_some()
            || t.mode != Mode::Source
        {
            return document;
        }
        let heading = row![
            label(
                if t.rich.is_some() {
                    "Embedded pictures"
                } else {
                    "Local pictures"
                },
                13,
                p.ink
            ),
            gap(),
            tool(
                p,
                "close",
                "Hide pictures",
                Msg::Rich(RichAction::Hide),
                false
            )
        ]
        .align_y(Center);
        let mut content = column![].spacing(8);
        for (i, (_, img)) in t.pictures.iter().enumerate() {
            content = content.push(image(img.clone()).width(Fill));
            if t.rich.is_some() {
                content = content.push(
                    row![
                        pill(p, "Place at cursor", Msg::Rich(RichAction::Place(i)), false),
                        pill(p, "Remove", Msg::Rich(RichAction::Remove(i)), false,)
                    ]
                    .spacing(4),
                );
            }
        }
        // Keep the close button fixed above the track, even when scrolled.
        let gallery = scrollable(
            content
                .width(Fill)
                .padding(iced::Padding::default().right(18).top(8)),
        )
        .height(Fill)
        .direction(scrollable::Direction::Vertical(
            scrollable::Scrollbar::new().width(16).scroller_width(12),
        ))
        .style(move |theme, status| scroll(p, theme, status));
        row![
            document,
            container(column![heading, gallery])
                .padding(10)
                .width(248)
                .height(Fill)
                .style(move |_| surface(p.bg, 0.))
        ]
        .height(Fill)
        .into()
    }
}
#[cfg(test)]
mod tests;
#[cfg(test)]
mod recovery_tests {
    use super::*;
    #[test]
    fn embedded_picture_decode_and_roundtrip() {
        use ::image::ImageEncoder;
        let mut data = Vec::new();
        ::image::codecs::png::PngEncoder::new(&mut data)
            .write_image(&[255, 12, 22, 255], 1, 1, ::image::ExtendedColorType::Rgba8)
            .unwrap();
        thumbnail(&data).unwrap();
        let encoded = STANDARD.encode(&data);
        let mut styles = Rich::default();
        styles.images.push(encoded.into());
        styles.validate("note").unwrap();
        let snap = Snapshot {
            rich: Some(styles.into()),
            text: "note".into(),
            ..Snapshot::default()
        };
        let recovered: Snapshot =
            serde_json::from_str(&serde_json::to_string(&snap).unwrap()).unwrap();
        assert_eq!(snap.rich, recovered.rich);
    }
}
