use super::*;
use slint::ComponentHandle as _;
use super::input::{Dir, Key};
use super::navigation::NavCommand;

#[derive(Clone, Default)]
pub(super) struct Sections {
    pub bvid: String,
    pub cid: i64,
    pub parts: Vec<model::VideoPart>,
    pub chapters: Vec<model::Chapter>,
    pub loading: bool,
    pub error: String,
    pub open: bool,
    pub selection: usize,
    pub first: usize,
    pub dirty: bool,
}

impl Sections {
    pub fn part_count(&self) -> usize {
        if self.parts.len() > 1 {
            self.parts.len()
        } else {
            0
        }
    }
    pub fn available(&self) -> bool {
        self.part_count() > 0 || !self.chapters.is_empty()
    }
}

impl App {
    pub(super) fn chapters_loaded(
        &mut self,
        cid: i64,
        result: Result<Vec<model::Chapter>, String>,
    ) {
        if self.overlays.sections.cid == cid {
            self.overlays.sections.loading = false;
            match result {
                Ok(chapters) => self.overlays.sections.chapters = chapters,
                Err(error) => self.overlays.sections.error = error,
            }
            self.overlays.sections.dirty = true;
        }
    }

    pub(super) fn setup_sections(&mut self, bvid: String, cid: i64, parts: Vec<model::VideoPart>) {
        if self.overlays.sections.cid == cid {
            return;
        }
        self.overlays.sections = Sections {
            bvid: bvid.clone(),
            cid,
            parts,
            loading: true,
            dirty: true,
            ..Default::default()
        };
        self.load_chapters();
    }

    pub(super) fn load_chapters(&mut self) {
        self.overlays.sections.loading = true;
        self.overlays.sections.error.clear();
        tasks::playback::chapters(
            self.overlays.sections.bvid.clone(),
            self.overlays.sections.cid,
            self.account.cookies.clone(),
            self.tx.clone(),
        );
    }

    pub(super) fn open_sections(&mut self) {
        self.overlays.sections.open = true;
        self.overlays.sections.dirty = true;
    }

    pub(super) fn sections_key(&mut self, key: Key) {
        let count = self.overlays.sections.part_count() + self.overlays.sections.chapters.len();
        match key {
            Key::Dir(Dir::Up) => self.overlays.sections.selection = self.overlays.sections.selection.saturating_sub(1),
            Key::Dir(Dir::Down) => {
                self.overlays.sections.selection = (self.overlays.sections.selection + 1).min(count.saturating_sub(1))
            }
            Key::Dir(Dir::Left) => self.overlays.sections.selection = self.overlays.sections.selection.saturating_sub(5),
            Key::Dir(Dir::Right) => {
                self.overlays.sections.selection = (self.overlays.sections.selection + 5).min(count.saturating_sub(1))
            }
            Key::Esc | Key::Backspace | Key::Char('p') => self.overlays.sections.open = false,
            Key::Char('r') => self.load_chapters(),
            Key::Enter | Key::Space => {
                let selected = self.overlays.sections.selection;
                let part_count = self.overlays.sections.part_count();
                let (cid, start) = if selected < part_count {
                    (self.overlays.sections.parts[selected].cid, 0.0)
                } else if let Some(chapter) = self.overlays.sections.chapters.get(selected - part_count) {
                    (self.overlays.sections.cid, chapter.start)
                } else {
                    return;
                };
                self.overlays.sections.open = false;
                if self.nav.page == Page::Player
                    && self
                        .playback
                        .session.current_vod()
                        .is_some_and(|info| info.cid == cid)
                {
                    self.playback.seek_pending = Some(start);
                    self.playback.seek_deadline = Some(Instant::now());
                } else {
                    self.request_nav(NavCommand::Play {
                        bvid: self.overlays.sections.bvid.clone(),
                        cid: Some(cid),
                        start,
                    });
                }
            }
            _ => return,
        }
        self.overlays.sections.dirty = true;
    }

    pub(super) fn sync_sections_rows(&mut self) {
        if !self.overlays.sections.dirty {
            return;
        }
        let g_sections = self.ui.global::<crate::Sections>();
        self.overlays.sections.first = ensure_visible(
            self.overlays.sections.first,
            self.overlays.sections.selection,
            5,
        );
        let parts = self
            .overlays
            .sections
            .parts
            .iter()
            .take(self.overlays.sections.part_count())
            .enumerate()
            .map(|(index, part)| Cmt {
                user: format!("P{} {}", index + 1, part.title).into(),
                text: model::mmss(part.duration).into(),
            });
        let chapters = self.overlays.sections.chapters.iter().map(|chapter| Cmt {
            user: chapter.title.as_str().into(),
            text: model::mmss(chapter.start).into(),
        });
        g_sections.set_rows(ModelRc::new(VecModel::from(
            parts
                .chain(chapters)
                .skip(self.overlays.sections.first)
                .take(5)
                .collect::<Vec<_>>(),
        )));
        g_sections
            .set_selected((self.overlays.sections.selection - self.overlays.sections.first) as i32);
        self.overlays.sections.dirty = false;
    }
}
