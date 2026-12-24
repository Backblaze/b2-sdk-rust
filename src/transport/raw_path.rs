//! Raw-path HTTP/1 client and connection pooling for native downloads.
use super::*;

pub(super) type RawConnector = hyper_rustls::HttpsConnector<HttpConnector>;
pub(super) type TunnelConnector = hyper_rustls::HttpsConnector<Tunnel<RawConnector>>;
type RawConnection = hyper_rustls::MaybeHttpsStream<hyper_util::rt::TokioIo<tokio::net::TcpStream>>;
type BoxError = Box<dyn std::error::Error + Send + Sync>;

pub(super) fn origin_uri(uri: &http::Uri) -> Result<http::Uri, TransportError> {
    http::Uri::builder()
        .scheme(
            uri.scheme()
                .cloned()
                .ok_or_else(|| TransportError::new("invalid raw request scheme"))?,
        )
        .authority(
            uri.authority()
                .cloned()
                .ok_or_else(|| TransportError::new("invalid raw request host"))?,
        )
        .path_and_query("/")
        .build()
        .map_err(|_| TransportError::new("invalid raw request origin"))
}

// Keep one ready HTTP/1 sender per origin. A sender is returned only after its body is
// consumed, so concurrent requests open another connection instead of sharing an in-flight one.
type RawSender = http1::SendRequest<Full<Bytes>>;
pub(super) struct PooledSender {
    pub(super) sender: RawSender,
    pub(super) progress: Arc<AtomicU64>,
    pub(super) epoch: tokio::time::Instant,
    pub(super) idle_since: tokio::time::Instant,
}
#[derive(Default)]
pub(super) struct SenderPoolState {
    pub(super) entries: HashMap<http::Uri, Vec<PooledSender>>,
    pub(super) janitor_running: bool,
}
type SenderPool = Arc<Mutex<SenderPoolState>>;

pub(super) fn pooled_sender_is_fresh(
    idle_since: tokio::time::Instant,
    now: tokio::time::Instant,
) -> bool {
    now.duration_since(idle_since) < POOL_IDLE_TIMEOUT
}

fn return_sender(pool: &SenderPool, key: http::Uri, mut sender: PooledSender) {
    let Ok(mut state) = pool.lock() else { return };
    sender.idle_since = tokio::time::Instant::now();
    state.entries.entry(key).or_default().push(sender);
    if state.janitor_running {
        return;
    }
    state.janitor_running = true;
    let weak = Arc::downgrade(pool);
    tokio::spawn(async move {
        loop {
            tokio::time::sleep(POOL_IDLE_TIMEOUT).await;
            let Some(pool) = weak.upgrade() else { break };
            let Ok(mut state) = pool.lock() else { break };
            state.entries.retain(|_, senders| {
                senders.retain(|sender| {
                    pooled_sender_is_fresh(sender.idle_since, tokio::time::Instant::now())
                        && !sender.sender.is_closed()
                });
                !senders.is_empty()
            });
            if state.entries.is_empty() {
                state.janitor_running = false;
                break;
            }
        }
    });
}

pub(super) struct PooledClient<C> {
    connector: C,
    pub(super) senders: SenderPool,
}

impl<C: Clone> Clone for PooledClient<C> {
    fn clone(&self) -> Self {
        Self {
            connector: self.connector.clone(),
            senders: self.senders.clone(),
        }
    }
}

impl<C> std::fmt::Debug for PooledClient<C> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PooledClient").finish_non_exhaustive()
    }
}

impl<C> PooledClient<C>
where
    C: Service<http::Uri> + Clone + Send + 'static,
    C::Response: HyperRead + HyperWrite + Unpin + Send + 'static,
    C::Future: Send,
    C::Error: std::fmt::Display,
{
    pub(super) fn new(connector: C) -> Self {
        Self {
            connector,
            senders: Arc::new(Mutex::new(SenderPoolState::default())),
        }
    }

    pub(super) async fn request(
        &self,
        mut request: Request<Full<Bytes>>,
        pool_key: http::Uri,
        absolute_uri: bool,
        idle: Duration,
    ) -> Result<Response<ResponseBody>, TransportError> {
        let destination = request.uri().clone();
        if !request.headers().contains_key(http::header::HOST) {
            let host = destination
                .authority()
                .ok_or_else(|| TransportError::new("invalid raw request host"))?;
            request.headers_mut().insert(
                http::header::HOST,
                http::HeaderValue::from_str(host.as_str())
                    .map_err(|_| TransportError::new("invalid raw request host"))?,
            );
        }
        if !absolute_uri {
            let path = destination
                .path_and_query()
                .map_or("/", |path| path.as_str());
            *request.uri_mut() = path
                .parse()
                .map_err(|_| TransportError::new("invalid raw request path"))?;
        }

        let pooled = self
            .senders
            .lock()
            .map_err(|_| TransportError::new("proxy connection pool unavailable"))?
            .entries
            .get_mut(&pool_key)
            .and_then(|senders| {
                while let Some(pooled) = senders.pop() {
                    if pooled_sender_is_fresh(pooled.idle_since, tokio::time::Instant::now())
                        && !pooled.sender.is_closed()
                    {
                        return Some(pooled);
                    }
                }
                None
            });
        let mut pooled = if let Some(pooled) = pooled {
            pooled
        } else {
            let epoch = tokio::time::Instant::now();
            let progress = Arc::new(AtomicU64::new(0));
            let mut connector = self.connector.clone();
            let connection = connector
                .call(destination)
                .await
                .map_err(|_| TransportError::new("connecting request failed"))?;
            let metered = MeteredIo {
                inner: connection,
                progress: progress.clone(),
                epoch,
            };
            let (sender, connection) = http1::handshake::<_, Full<Bytes>>(metered)
                .await
                .map_err(|_| TransportError::new("connecting request failed"))?;
            tokio::spawn(async move {
                let _ = connection.await;
            });
            PooledSender {
                sender,
                progress,
                epoch,
                idle_since: tokio::time::Instant::now(),
            }
        };
        pooled.progress.store(
            pooled.epoch.elapsed().as_millis().min(u128::from(u64::MAX)) as u64,
            Ordering::Release,
        );
        let response = watch_idle(
            async {
                pooled.sender.ready().await?;
                pooled.sender.send_request(request).await
            },
            pooled.progress.clone(),
            pooled.epoch,
            idle,
            None,
        )
        .await?
        .map_err(|_| TransportError::outcome_unknown("sending request failed"))?;
        let (parts, body) = response.into_parts();
        let senders = self.senders.clone();
        let stream: ResponseBody = Box::pin(futures_util::stream::unfold(
            (Some(body.into_data_stream()), Some(pooled)),
            move |(body, sender)| {
                let senders = senders.clone();
                let pool_key = pool_key.clone();
                async move {
                    let mut body = body?;
                    match body.next().await {
                        Some(chunk) => Some((
                            chunk.map_err(|_| {
                                TransportError::new("reading streaming response failed")
                            }),
                            (Some(body), sender),
                        )),
                        None => {
                            if let Some(pooled) = sender
                                && !pooled.sender.is_closed()
                            {
                                return_sender(&senders, pool_key, pooled);
                            }
                            None
                        }
                    }
                }
            },
        ));
        Ok(Response::from_parts(parts, stream))
    }
}

pub(super) struct MeteredIo<T> {
    pub(super) inner: T,
    pub(super) progress: Arc<AtomicU64>,
    pub(super) epoch: tokio::time::Instant,
}

impl<T: HyperRead + Unpin> HyperRead for MeteredIo<T> {
    fn poll_read(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        mut buf: ReadBufCursor<'_>,
    ) -> Poll<Result<(), std::io::Error>> {
        let mut scratch = [0u8; 8192];
        let limit = scratch.len().min(buf.remaining());
        let mut read_buf = ReadBuf::new(&mut scratch[..limit]);
        match Pin::new(&mut self.inner).poll_read(cx, read_buf.unfilled()) {
            Poll::Ready(Ok(())) => {
                let bytes = read_buf.filled();
                if !bytes.is_empty() {
                    buf.put_slice(bytes);
                    self.progress.store(
                        self.epoch.elapsed().as_millis().min(u128::from(u64::MAX)) as u64,
                        Ordering::Release,
                    );
                }
                Poll::Ready(Ok(()))
            }
            other => other,
        }
    }
}

impl<T: HyperWrite + Unpin> HyperWrite for MeteredIo<T> {
    fn poll_write(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &[u8],
    ) -> Poll<Result<usize, std::io::Error>> {
        Pin::new(&mut self.inner).poll_write(cx, buf)
    }
    fn poll_flush(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
    ) -> Poll<Result<(), std::io::Error>> {
        Pin::new(&mut self.inner).poll_flush(cx)
    }
    fn poll_shutdown(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
    ) -> Poll<Result<(), std::io::Error>> {
        Pin::new(&mut self.inner).poll_shutdown(cx)
    }
}

// Apply the connect timeout to TCP, proxy CONNECT and TLS, without timing out a slow response.
#[derive(Clone, Debug)]
pub(super) struct ConnectTimeout<C>(pub(super) C, pub(super) Duration);
impl<C> Service<http::Uri> for ConnectTimeout<C>
where
    C: Service<http::Uri>,
    C::Future: Send + 'static,
    C::Error: Into<BoxError>,
{
    type Response = C::Response;
    type Error = BoxError;
    type Future = Pin<Box<dyn Future<Output = Result<Self::Response, Self::Error>> + Send>>;
    fn poll_ready(&mut self, cx: &mut Context<'_>) -> Poll<Result<(), Self::Error>> {
        self.0.poll_ready(cx).map_err(Into::into)
    }
    fn call(&mut self, uri: http::Uri) -> Self::Future {
        let connection = self.0.call(uri);
        let timeout = self.1;
        Box::pin(async move {
            let result =
                tokio::time::timeout(timeout, connection)
                    .await
                    .map_err(|_| -> BoxError {
                        std::io::Error::new(std::io::ErrorKind::TimedOut, "connect timeout").into()
                    })?;
            result.map_err(Into::into)
        })
    }
}

// An HTTP forward proxy receives the absolute URI; HTTPS proxies use CONNECT instead.
#[derive(Clone)]
pub(super) struct ForwardProxyConnector {
    pub(super) connector: RawConnector,
    pub(super) destination: http::Uri,
}

pub(super) struct ForwardProxyConnection<C>(pub(super) C);

impl<C: HyperRead + Unpin> HyperRead for ForwardProxyConnection<C> {
    fn poll_read(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: ReadBufCursor<'_>,
    ) -> Poll<Result<(), std::io::Error>> {
        Pin::new(&mut self.get_mut().0).poll_read(cx, buf)
    }
}

impl<C: HyperWrite + Unpin> HyperWrite for ForwardProxyConnection<C> {
    fn poll_write(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &[u8],
    ) -> Poll<Result<usize, std::io::Error>> {
        Pin::new(&mut self.get_mut().0).poll_write(cx, buf)
    }
    fn poll_flush(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Result<(), std::io::Error>> {
        Pin::new(&mut self.get_mut().0).poll_flush(cx)
    }
    fn poll_shutdown(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
    ) -> Poll<Result<(), std::io::Error>> {
        Pin::new(&mut self.get_mut().0).poll_shutdown(cx)
    }
}

impl Service<http::Uri> for ForwardProxyConnector {
    type Response = ForwardProxyConnection<RawConnection>;
    type Error = BoxError;
    type Future = Pin<Box<dyn Future<Output = Result<Self::Response, Self::Error>> + Send>>;
    fn poll_ready(&mut self, cx: &mut Context<'_>) -> Poll<Result<(), Self::Error>> {
        self.connector.poll_ready(cx)
    }
    fn call(&mut self, _destination: http::Uri) -> Self::Future {
        let connection = self.connector.call(self.destination.clone());
        Box::pin(async move { connection.await.map(ForwardProxyConnection) })
    }
}

impl DefaultHttpTransport {
    // Hyper accepts `http::Uri` directly and keeps dot segments intact. Host validation is
    // performed before either transport sees the request; Hyper does not follow redirects.
    pub(super) async fn send_raw_path(
        &self,
        request: Request<Bytes>,
    ) -> Result<Response<ResponseBody>, TransportError> {
        let proxy = self.proxy_matcher.intercept(request.uri());
        let (parts, body) = request.into_parts();
        let mut request = Request::from_parts(parts, Full::new(body));
        let response =
            if let Some(proxy) = proxy {
                if request.uri().scheme_str() == Some("https") {
                    let client = {
                        let mut clients = self.tunnel_clients.lock().map_err(|_| {
                            TransportError::new("proxy connection pool unavailable")
                        })?;
                        clients
                            .entry(proxy.uri().clone())
                            .or_insert_with(|| {
                                let mut tunnel =
                                    Tunnel::new(proxy.uri().clone(), self.raw_connector.clone());
                                if let Some(auth) = proxy.basic_auth() {
                                    tunnel = tunnel.with_auth(auth.clone());
                                }
                                let connector = hyper_rustls::HttpsConnectorBuilder::new()
                                    .with_tls_config(self.raw_tls.clone())
                                    .https_or_http()
                                    .enable_http1()
                                    .wrap_connector(tunnel);
                                PooledClient::new(ConnectTimeout(connector, self.connect_timeout))
                            })
                            .clone()
                    };
                    let key = origin_uri(request.uri())?;
                    client
                        .request(request, key, false, self.timeout_transfer)
                        .await
                } else {
                    if let Some(auth) = proxy.basic_auth() {
                        request
                            .headers_mut()
                            .insert(http::header::PROXY_AUTHORIZATION, auth.clone());
                    }
                    let client = {
                        let mut clients = self.forward_clients.lock().map_err(|_| {
                            TransportError::new("proxy connection pool unavailable")
                        })?;
                        clients
                            .entry(proxy.uri().clone())
                            .or_insert_with(|| {
                                let connector = ForwardProxyConnector {
                                    connector: self.raw_connector.clone(),
                                    destination: proxy.uri().clone(),
                                };
                                PooledClient::new(ConnectTimeout(connector, self.connect_timeout))
                            })
                            .clone()
                    };
                    client
                        .request(request, proxy.uri().clone(), true, self.timeout_transfer)
                        .await
                }
            } else {
                let key = origin_uri(request.uri())?;
                self.raw_path_client
                    .request(request, key, false, self.timeout_transfer)
                    .await
            }?;
        let (parts, body) = response.into_parts();
        Ok(Response::from_parts(
            parts,
            timed_response_body(body, self.timeout_transfer),
        ))
    }
}
