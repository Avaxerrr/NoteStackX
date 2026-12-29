//! The app chooses a destination for an incoming launch. File handling stays
//! in the usual Paths/Loaded pipeline so drafts and duplicate tabs are safe.
use super::*;
#[cfg(windows)]
use std::sync::atomic::{AtomicBool, Ordering};

#[derive(Default)]
pub(super) struct Launches {
    queued: Vec<PathBuf>,
    #[cfg(windows)]
    paused: Arc<AtomicBool>,
}

impl App {
    #[cfg(windows)]
    pub(super) fn listen_launches(&self) -> Task<Msg> {
        use window::raw_window_handle::RawWindowHandle;
        let services = self.services.clone();
        let paused = self.desktop.launches.paused.clone();
        let (sender, rx) = iced::futures::channel::mpsc::channel(32);
        let register = window::oldest().and_then(move |id| {
            let services = services.clone();
            let paused = paused.clone();
            let mut sender = sender.clone();
            window::run(id, move |window| {
                let Ok(RawWindowHandle::Win32(handle)) = window.window_handle().map(|h| h.as_raw())
                else {
                    return Err("Could not attach the launch receiver.".into());
                };
                services.listen_launches(
                    handle.hwnd.get(),
                    Box::new(move |paths| {
                        !paused.load(Ordering::Acquire) && sender.try_send(paths).is_ok()
                    }),
                )
            })
            .map(|result| Msg::Desktop(Action::Listening(result)))
        });
        Task::batch([
            register,
            Task::run(rx, |paths| Msg::Desktop(Action::Launch(paths))),
        ])
    }

    pub(super) fn raise_window() -> Task<Msg> {
        window::oldest().and_then(|id| window::minimize(id, false).chain(window::gain_focus(id)))
    }

    #[cfg(any(windows, test))]
    pub(super) fn receive_launch(&mut self, paths: Vec<PathBuf>) -> Task<Msg> {
        if self.private || self.quitting {
            return Task::none();
        }
        self.defer_paths(paths);
        Self::raise_window()
    }

    pub(crate) fn defer_paths(&mut self, paths: Vec<PathBuf>) {
        self.desktop.launches.queued.extend(paths);
    }

    pub(crate) fn resume_launches(&mut self, task: Task<Msg>) -> Task<Msg> {
        #[cfg(windows)]
        self.desktop.launches.paused.store(
            self.private
                || self.quitting
                || matches!(self.prompt, Some(Prompt::Clear))
                || self.desktop.launches.queued.len() >= 256,
            Ordering::Release,
        );
        if self.desktop.launches.queued.is_empty()
            || self.quitting
            || self.prompt.is_some()
            || self.desktop.preview.is_some()
            || self.desktop.pdf.is_some()
            || self.desktop.printing
            || self.desktop.preparing
        {
            return task;
        }
        self.palette = None;
        let paths = std::mem::take(&mut self.desktop.launches.queued);
        Task::batch([task, self.dispatch(Msg::Paths(paths))])
    }
}
