//! Wire fields from app_center_ratings_client at 2b5dab45. The service uses
//! the same per-user pseudonym as Ubuntu. Only contact it after an explicit
//! request. Never persist the token or put it into the UI mailbox.
use {
    crate::model::{RatingRequest, Votes},
    prost::Message,
    sha2::{Digest, Sha256},
    std::time::Duration,
    tonic::{
        Request,
        client::Grpc,
        transport::{Channel, ClientTlsConfig, Endpoint},
    },
};

#[derive(Message)]
struct Scalar {
    #[prost(string, tag = "1")]
    value: String,
}
#[derive(Message)]
struct Query {
    #[prost(string, tag = "1")]
    id: String,
    #[prost(string, tag = "2")]
    name: String,
}
#[derive(Message)]
struct Summary {
    #[prost(message, optional, tag = "1")]
    rating: Option<Rating>,
}
#[derive(Message)]
struct Rating {
    #[prost(string, tag = "4")]
    name: String,
    #[prost(uint64, tag = "2")]
    count: u64,
    #[prost(int32, tag = "3")]
    band: i32,
}
#[derive(Message)]
struct Vote {
    #[prost(string, tag = "1")]
    id: String,
    #[prost(int32, tag = "2")]
    revision: i32,
    #[prost(bool, tag = "3")]
    up: bool,
    #[prost(string, tag = "4")]
    name: String,
}
#[derive(Message)]
struct History {
    #[prost(message, repeated, tag = "1")]
    items: Vec<PastVote>,
}
#[derive(Message)]
struct PastVote {
    #[prost(int32, tag = "2")]
    revision: i32,
    #[prost(bool, tag = "3")]
    up: bool,
}

type Error = Box<dyn std::error::Error + Send + Sync>;
async fn call<I: Message + Send + Sync + 'static, O: Message + Default + Send + Sync + 'static>(
    client: &mut Grpc<Channel>,
    path: &'static str,
    token: Option<&str>,
    input: I,
) -> Result<O, Error> {
    let mut request = Request::new(input);
    if let Some(token) = token {
        request
            .metadata_mut()
            .insert("authorization", format!("Bearer {token}").parse()?);
    }
    client.ready().await?;
    Ok(client
        .unary(
            request,
            tonic::codegen::http::uri::PathAndQuery::from_static(path),
            tonic_prost::ProstCodec::default(),
        )
        .await?
        .into_inner())
}

async fn request(
    (mut client, auth): (Grpc<Channel>, Scalar),
    name: String,
    id: String,
    revision: Option<i32>,
    action: RatingRequest,
) -> Result<Option<Votes>, Error> {
    let token = Some(auth.value.as_str());
    match action {
        RatingRequest::Delete => {
            let _: () = call(&mut client, "/ratings.features.user.User/Delete", token, ()).await?;
            return Ok(None);
        }
        RatingRequest::Vote(up) => {
            let vote = Vote {
                id: id.clone(),
                revision: revision.ok_or("No installed revision")?,
                up,
                name: name.clone(),
            };
            let _: () = call(&mut client, "/ratings.features.user.User/Vote", token, vote).await?;
        }
        RatingRequest::Fetch => {}
    }
    let summary: Summary = call(
        &mut client,
        "/ratings.features.app.App/GetRating",
        token,
        Query {
            id: id.clone(),
            name,
        },
    )
    .await?;
    let previous = if let Some(current) = revision {
        let history: History = call(
            &mut client,
            "/ratings.features.user.User/GetSnapVotes",
            token,
            Scalar { value: id },
        )
        .await?;
        history
            .items
            .iter()
            .find(|row| row.revision == current)
            .map(|row| row.up)
    } else {
        None
    };
    let rating = summary.rating.unwrap_or(Rating {
        band: 5,
        count: 0,
        ..Default::default()
    });
    Ok(Some(Votes {
        band: rating.band,
        count: rating.count,
        previous,
    }))
}

pub fn load(
    name: String,
    id: String,
    revision: Option<i32>,
    action: RatingRequest,
) -> Result<Option<Votes>, String> {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|e| e.to_string())?;
    runtime
        .block_on(async { request(authenticate().await?, name, id, revision, action).await })
        .map_err(|_| "Ratings unavailable".into())
}

#[test]
fn ubuntu_wire_fields_preserve_negative_votes_and_counts() {
    let history = History::decode(&[10u8, 2, 16, 29][..]).unwrap();
    assert_eq!(history.items[0].revision, 29);
    assert!(!history.items[0].up);
    let summary = Summary::decode(&[10u8, 5, 16, 172, 2, 24, 3][..]).unwrap();
    let rating = summary.rating.unwrap();
    assert_eq!((rating.count, rating.band), (300, 3));
    let vote = Vote {
        id: "x".into(),
        name: "y".into(),
        revision: 29,
        up: true,
    };
    assert_eq!(
        vote.encode_to_vec(),
        [10, 1, b'x', 16, 29, 24, 1, 34, 1, b'y']
    );
}

async fn authenticate() -> Result<(Grpc<Channel>, Scalar), Error> {
    let user = std::env::var("USER")?;
    let machine = std::fs::read_to_string("/etc/machine-id")?;
    let digest = Sha256::digest(format!("[{user}:{}]", machine.trim()));
    use std::fmt::Write;
    let mut value = String::with_capacity(64);
    for byte in digest {
        write!(value, "{byte:02x}")?;
    }
    let channel = Endpoint::from_static("https://ratings.ubuntu.com:443")
        .tls_config(ClientTlsConfig::new().with_webpki_roots())?
        .connect_timeout(Duration::from_secs(5))
        .timeout(Duration::from_secs(8))
        .connect()
        .await?;
    login(channel, value).await
}

async fn login(channel: Channel, value: String) -> Result<(Grpc<Channel>, Scalar), Error> {
    let mut client = Grpc::new(channel);
    let auth: Scalar = call(
        &mut client,
        "/ratings.features.user.User/Authenticate",
        None,
        Scalar { value },
    )
    .await?;
    Ok((client, auth))
}

#[derive(Message)]
struct ChartRequest {
    #[prost(int32, tag = "2")]
    category: i32,
}
#[derive(Message)]
struct Chart {
    #[prost(message, repeated, tag = "2")]
    rows: Vec<ChartRow>,
}
#[derive(Message)]
struct ChartRow {
    #[prost(message, optional, tag = "2")]
    rating: Option<Rating>,
}

pub fn top_games() -> Result<Vec<String>, String> {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|e| e.to_string())?;
    runtime
        .block_on(async {
            let (mut client, auth) = authenticate().await?;
            let chart: Chart = call(
                &mut client,
                "/ratings.features.chart.Chart/GetChart",
                Some(&auth.value),
                ChartRequest { category: 8 },
            )
            .await?;
            Ok::<_, Error>(
                chart
                    .rows
                    .into_iter()
                    .filter_map(|row| row.rating.map(|rating| rating.name))
                    .filter(|n| !n.is_empty())
                    .collect(),
            )
        })
        .map_err(|_| "Ratings unavailable".into())
}

// Exercise the real tonic client over an in-memory HTTP/2 link. No sockets,
// real machine identity or Ubuntu account are involved.
#[cfg(test)]
mod tests {
    use {
        super::*,
        http_body_util::{BodyExt, Full},
        hyper::{
            Response,
            body::{Bytes, Incoming},
        },
        hyper_util::rt::{TokioExecutor, TokioIo},
        std::sync::{Arc, Mutex},
    };

    async fn respond(
        req: hyper::Request<Incoming>,
        state: Arc<Mutex<Option<bool>>>,
    ) -> Result<Response<Full<Bytes>>, Error> {
        let (parts, body) = req.into_parts();
        let data = body.collect().await?.to_bytes();
        let message = &data[5..];
        let mut previous = state.lock().unwrap();
        let path = parts.uri.path();
        if path != "/ratings.features.user.User/Authenticate" {
            assert_eq!(parts.headers["authorization"], "Bearer test-token");
        }
        let bytes = match path {
            "/ratings.features.user.User/Authenticate" => {
                assert_eq!(Scalar::decode(message)?.value, "test-identity");
                Scalar {
                    value: "test-token".into(),
                }
                .encode_to_vec()
            }
            "/ratings.features.user.User/Vote" => {
                let vote = Vote::decode(message)?;
                assert_eq!(
                    (vote.id.as_str(), vote.name.as_str(), vote.revision),
                    ("id", "game", 29)
                );
                *previous = Some(vote.up);
                vec![]
            }
            "/ratings.features.app.App/GetRating" => {
                assert_eq!(Query::decode(message)?.id, "id");
                Summary {
                    rating: Some(Rating {
                        name: "game".into(),
                        count: 100,
                        band: 1,
                    }),
                }
                .encode_to_vec()
            }
            "/ratings.features.user.User/GetSnapVotes" => {
                assert_eq!(Scalar::decode(message)?.value, "id");
                History {
                    items: previous
                        .iter()
                        .map(|up| PastVote {
                            revision: 29,
                            up: *up,
                        })
                        .collect(),
                }
                .encode_to_vec()
            }
            "/ratings.features.user.User/Delete" => {
                *previous = None;
                vec![]
            }
            _ => panic!("Unexpected ratings call {path}"),
        };
        let mut payload = vec![0];
        payload.extend((bytes.len() as u32).to_be_bytes());
        payload.extend(bytes);
        Ok(Response::builder()
            .header("content-type", "application/grpc")
            .header("grpc-status", "0")
            .body(Full::new(payload.into()))?)
    }

    #[test]
    fn authenticate_fetch_vote_change_delete_and_refetch() {
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap()
            .block_on(async {
                let state = Arc::new(Mutex::new(None));
                let channel = Endpoint::from_static("http://mock.invalid")
                    .timeout(Duration::from_secs(3))
                    .connect_with_connector(tower::service_fn(move |_| {
                        let state = state.clone();
                        async move {
                            let (a, b) = tokio::io::duplex(8192);
                            tokio::spawn(async move {
                                hyper::server::conn::http2::Builder::new(TokioExecutor::new())
                                    .serve_connection(
                                        TokioIo::new(a),
                                        hyper::service::service_fn(move |req| {
                                            respond(req, state.clone())
                                        }),
                                    )
                                    .await
                                    .unwrap();
                            });
                            Ok::<_, std::io::Error>(TokioIo::new(b))
                        }
                    }))
                    .await
                    .unwrap();
                use RatingRequest::*;
                for (action, expected) in [
                    (Fetch, None),
                    (Vote(true), Some(true)),
                    (Vote(false), Some(false)),
                    (Delete, None),
                    (Fetch, None),
                ] {
                    let session = login(channel.clone(), "test-identity".into())
                        .await
                        .unwrap();
                    let deleted = action == Delete;
                    let result = request(session, "game".into(), "id".into(), Some(29), action)
                        .await
                        .unwrap();
                    assert_eq!(
                        result,
                        (!deleted).then_some(Votes {
                            band: 1,
                            count: 100,
                            previous: expected
                        })
                    );
                }
            });
    }
}
