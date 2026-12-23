use {
    super::{
        TextPoint, TextRange,
        plan::{Key, Pages},
    },
    std::{
        panic::{AssertUnwindSafe, catch_unwind},
        sync::{
            Arc,
            mpsc::{SyncSender, sync_channel},
        },
        thread,
    },
    syna_core::Bitmap,
    syna_messaging::{Handler, Looper},
    syna_pdf::{Annotation, Document, PageIndex},
};

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Replacement {
    pub page: usize,
    pub original: String,
    pub replacement: String,
}

pub(super) enum Job {
    Open(Vec<u8>),
    Paint(Key),
    Index(usize),
    Outline,
    Search {
        page: usize,
        query: Arc<str>,
        index: Option<Arc<PageIndex>>,
    },
    Rewrite(Vec<Replacement>),
    Export(Vec<Annotation>),
}

pub(super) enum Reply {
    Outline(Result<Vec<syna_pdf::Bookmark>, String>),
    Found(usize, Arc<str>, Result<Vec<TextRange>, String>),
    Indexed(usize, Result<PageIndex, String>),
    Rewritten(Result<(), String>),
    Exported(Result<Vec<u8>, String>),
    Opened(Result<Pages, String>),
    Painted(Key, Result<Bitmap, String>),
}

pub(super) struct Worker {
    jobs: SyncSender<Job>,
    replies: Looper<Reply>,
}

impl Worker {
    pub fn new(wake: impl Fn() + Send + Sync + 'static) -> Result<Self, String> {
        let replies = Looper::new(1, wake);
        let address = replies.messenger();
        let (jobs, receiver) = sync_channel(1);
        thread::Builder::new()
            .name("syna-pdf".into())
            .spawn(move || {
                let mut source: Option<Document> = None;
                let mut edited = None;
                while let Ok(job) = receiver.recv() {
                    let current = || {
                        edited
                            .as_ref()
                            .or(source.as_ref())
                            .ok_or_else(|| String::from("Missing document"))
                    };
                    let reply = match job {
                        Job::Search { page, query, index } => {
                            let hits = attempt(|| {
                                let extracted;
                                let text = if let Some(index) = &index {
                                    &index.text
                                } else {
                                    extracted = current()?.page_index(page)?;
                                    &extracted.text
                                };
                                Ok(text
                                    .match_indices(query.as_ref())
                                    .map(|(byte, value)| TextRange {
                                        anchor: TextPoint { page, byte },
                                        focus: TextPoint {
                                            page,
                                            byte: byte + value.len(),
                                        },
                                    })
                                    .collect())
                            });
                            Reply::Found(page, query, hits)
                        }
                        Job::Outline => Reply::Outline(attempt(|| current()?.outline())),
                        Job::Index(page) => {
                            Reply::Indexed(page, attempt(|| current()?.page_index(page)))
                        }
                        Job::Export(annotations) => {
                            Reply::Exported(attempt(|| current()?.export(&annotations)))
                        }
                        Job::Rewrite(changes) => Reply::Rewritten(attempt(|| {
                            // Replay from the immutable source. Publish only after every
                            // replacement has passed the engine's round-trip check.
                            let mut draft: Option<Document> = None;
                            for change in changes {
                                let document = draft
                                    .as_ref()
                                    .or(source.as_ref())
                                    .ok_or("Missing document")?;
                                draft = Some(Document::open(document.replace_run(
                                    change.page,
                                    &change.original,
                                    &change.replacement,
                                )?)?);
                            }
                            edited = draft;
                            Ok(())
                        })),
                        Job::Open(bytes) => {
                            source = None;
                            edited = None;
                            Reply::Opened(attempt(|| {
                                let pdf = Document::open(bytes)?;
                                let pages = Pages::read(&pdf)?;
                                source = Some(pdf);
                                Ok(pages)
                            }))
                        }
                        Job::Paint(key) => Reply::Painted(
                            key,
                            attempt(|| {
                                let pdf = current()?;
                                let raster = pdf.render_region(
                                    key.page,
                                    f32::from_bits(key.scale_bits),
                                    key.origin,
                                    key.extent,
                                    key.bytes(),
                                )?;
                                Ok(Bitmap {
                                    width: raster.width,
                                    height: raster.height,
                                    pixels: raster.rgba.into(),
                                })
                            }),
                        ),
                    };
                    if address.send(reply).is_err() {
                        break;
                    }
                }
            })
            .map_err(|error| error.to_string())?;
        Ok(Self { jobs, replies })
    }

    pub fn submit(&self, job: Job) -> Result<(), String> {
        self.jobs.try_send(job).map_err(|error| error.to_string())
    }

    pub fn take(&mut self) -> Option<Reply> {
        let mut reply = None;
        self.replies.dispatch(1, &mut Receive, &mut reply);
        reply
    }
}

struct Receive;

impl Handler<Reply, Option<Reply>> for Receive {
    fn handle(&mut self, reply: Reply, slot: &mut Option<Reply>) {
        *slot = Some(reply);
    }
}

// Report an interpreter panic instead of leaving the UI waiting for a wake.
fn attempt<T>(work: impl FnOnce() -> Result<T, String>) -> Result<T, String> {
    catch_unwind(AssertUnwindSafe(work)).map_err(|_| "PDF worker panicked".to_owned())?
}
