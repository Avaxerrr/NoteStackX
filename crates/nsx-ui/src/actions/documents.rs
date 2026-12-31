//! File commands from the editor, including forwarded launches.
use super::*;
impl App {
    pub(super) fn document_action(&mut self, msg: Msg) -> Task<Msg> {
        use Msg::*;
        match msg {
            Open => return effects::open(),
            Paths(paths) => {
                return Task::batch(
                    paths
                        .into_iter()
                        .map(|p| self.read(p, None))
                        .collect::<Vec<_>>(),
                );
            }
            Loaded(p, r, id) => return self.loaded(p, r, id),
            Reload(id) => {
                if self.saving == Some(id) {
                    self.tell("Wait for the save to finish");
                    return Task::none();
                }
                if self.tab().file.is_some() {
                    self.prompt = Some(Prompt::Reload(id));
                } else {
                    self.tell("Save this document first");
                }
            }
            SaveNsxd => return self.save(true, true),
            Save(copy) => {
                if let Some(Prompt::Close(id)) = self.prompt.as_ref() {
                    if self.saving.is_some() {
                        self.tell("Wait for the other save to finish");
                        return Task::none();
                    }
                    let Some(index) = self.index(*id) else {
                        self.prompt = None;
                        return Task::none();
                    };
                    self.active = index;
                    self.close_after = Some(*id);
                    self.prompt = None;
                } else if self.prompt.is_some() {
                    return Task::none();
                }
                return self.save(copy, false);
            }
            Saved(id, rev, r) => {
                let ok = matches!(r, Ok(Some(_)));
                let task = self.saved(id, rev, r);
                return Task::batch([task, self.picture_after_save(id, rev, ok)]);
            }
            Export => return self.export(false),
            ExportWord => return self.export(true),
            Exported(r) => match r {
                Ok(true) => self.tell("Exported a copy"),
                Ok(false) => {}
                Err(e) => self.issue(e),
            },

            _ => unreachable!("non-document action"),
        }
        Task::none()
    }
}
