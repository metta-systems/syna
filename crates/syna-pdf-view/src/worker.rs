use {
    super::plan::{Key, Pages},
    std::{
        panic::{AssertUnwindSafe, catch_unwind},
        sync::mpsc::{SyncSender, sync_channel},
        thread,
    },
    syna_core::Bitmap,
    syna_messaging::{Handler, Looper},
    syna_pdf::Document,
};

pub(super) enum Job {
    Open(Vec<u8>),
    Paint(Key),
}

pub(super) enum Reply {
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
                let mut document = None;
                while let Ok(job) = receiver.recv() {
                    let reply = match job {
                        Job::Open(bytes) => {
                            document = None;
                            Reply::Opened(attempt(|| {
                                let pdf = Document::open(bytes)?;
                                let pages = Pages::read(&pdf)?;
                                document = Some(pdf);
                                Ok(pages)
                            }))
                        }
                        Job::Paint(key) => Reply::Painted(
                            key,
                            attempt(|| {
                                let pdf = document.as_ref().ok_or("Missing document")?;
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
