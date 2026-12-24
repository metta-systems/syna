use {
    super::{
        Request,
        tools::{Dispatch, Tools},
    },
    rmcp::ServiceExt,
    std::{io, sync::Arc},
    tokio::{runtime::Builder, sync::oneshot},
};

pub enum Endpoint {
    Stdio,
    /// A fresh directory on Unix or a short local pipe name on Windows.
    #[cfg(any(unix, windows))]
    Listen(std::path::PathBuf),
}

#[cfg(unix)]
struct Socket(std::path::PathBuf);

#[cfg(unix)]
impl Drop for Socket {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(self.0.join("mcp.sock"));
        let _ = std::fs::remove_dir(&self.0);
    }
}

pub struct Server {
    stop: Option<oneshot::Sender<()>>,
    #[cfg(unix)]
    _socket: Option<Socket>,
}

impl Drop for Server {
    fn drop(&mut self) {
        if let Some(stop) = self.stop.take() {
            let _ = stop.send(());
        }
    }
}

impl Server {
    /// Post requests to the UI owner. None signals EOF for a launched app only.
    pub fn start(
        endpoint: Endpoint,
        dispatch: impl Fn(Option<Request>) + Send + Sync + 'static,
    ) -> Result<Self, String> {
        let dispatch: Dispatch = Arc::new(dispatch);
        let runtime = Builder::new_current_thread()
            .enable_all()
            .build()
            .map_err(message)?;
        let (stop, shutdown) = oneshot::channel();
        #[cfg(not(any(unix, windows)))]
        let Endpoint::Stdio = endpoint;
        #[cfg(windows)]
        let listener = match endpoint {
            Endpoint::Listen(name) => {
                let _guard = runtime.enter();
                let name = super::windows_local::local_pipe(&name).map_err(message)?;
                let pipe = create_pipe(&name, true).map_err(message)?;
                Some((name, pipe))
            }
            Endpoint::Stdio => None,
        };
        #[cfg(unix)]
        let (socket, listener) = match endpoint {
            Endpoint::Listen(directory) => {
                use std::os::unix::fs::DirBuilderExt;
                std::fs::DirBuilder::new()
                    .mode(0o700)
                    .create(&directory)
                    .map_err(message)?;
                let socket = Socket(directory);
                let _guard = runtime.enter();
                let listener =
                    tokio::net::UnixListener::bind(socket.0.join("mcp.sock")).map_err(message)?;
                (Some(socket), Some(listener))
            }
            Endpoint::Stdio => (None, None),
        };
        std::thread::Builder::new()
            .name("syna-mcp".into())
            .spawn(move || {
                runtime.block_on(async move {
                    let serve = async {
                        #[cfg(windows)]
                        if let Some((name, mut listener)) = listener {
                            loop {
                                if let Err(error) = listener.connect().await {
                                    eprintln!("MCP pipe connection: {error}");
                                    return;
                                }
                                // Keep the name reserved while serving one client at a time.
                                let next = match create_pipe(&name, false) {
                                    Ok(next) => next,
                                    Err(error) => {
                                        eprintln!("MCP pipe listener: {error}");
                                        return;
                                    }
                                };
                                if let Ok(service) =
                                    Tools::new(dispatch.clone()).serve(listener).await
                                {
                                    let _ = service.waiting().await;
                                }
                                listener = next;
                            }
                        }
                        #[cfg(unix)]
                        if let Some(listener) = listener {
                            while let Ok((stream, _)) = listener.accept().await {
                                if let Ok(service) =
                                    Tools::new(dispatch.clone()).serve(stream).await
                                {
                                    let _ = service.waiting().await;
                                }
                            }
                            return;
                        }
                        match Tools::new(dispatch.clone())
                            .serve(rmcp::transport::stdio())
                            .await
                        {
                            Ok(service) => {
                                let _ = service.waiting().await;
                            }
                            Err(error) => eprintln!("MCP initialization: {error}"),
                        }
                        dispatch(None);
                    };
                    tokio::select! {
                        _ = shutdown => {},
                        _ = serve => {},
                    }
                });
                runtime.shutdown_background();
            })
            .map_err(message)?;
        Ok(Self {
            stop: Some(stop),
            #[cfg(unix)]
            _socket: socket,
        })
    }
}

fn message(error: io::Error) -> String {
    error.to_string()
}

#[cfg(windows)]
fn create_pipe(
    name: &str,
    first: bool,
) -> io::Result<tokio::net::windows::named_pipe::NamedPipeServer> {
    use tokio::net::windows::named_pipe::ServerOptions;
    super::security::with_user_access(|attrs| {
        // SAFETY: attrs and its descriptor remain live until CreateNamedPipe returns.
        unsafe {
            ServerOptions::new()
                .first_pipe_instance(first)
                .reject_remote_clients(true)
                .create_with_security_attributes_raw(name, std::ptr::from_mut(attrs).cast())
        }
    })
}
