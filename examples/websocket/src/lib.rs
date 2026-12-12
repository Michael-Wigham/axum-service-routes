#![forbid(unsafe_code)]
use axum::{
    Router,
    extract::ws::{Message, WebSocket, WebSocketUpgrade},
    response::{Html, IntoResponse},
};
use axum_service_routes::{ServiceRouter, get, route, web};
use tower_http::trace::TraceLayer;

#[get("/health")]
async fn health() -> &'static str {
    "OK"
}

#[get("/")]
async fn index() -> Html<&'static str> {
    Html(include_str!("client.html"))
}

#[route("/echo", methods(GET, CONNECT))]
async fn echo(ws: WebSocketUpgrade) -> impl IntoResponse {
    ws.max_message_size(64 * 1024)
        .max_frame_size(64 * 1024)
        .on_upgrade(echo_socket)
}

async fn echo_socket(mut socket: WebSocket) {
    while let Some(Ok(message)) = socket.recv().await {
        match message {
            Message::Text(_) | Message::Binary(_) => {
                if socket.send(message).await.is_err() {
                    break;
                }
            }
            Message::Close(_) => break,
            // Axum/tungstenite handles protocol-level pong responses.
            _ => {}
        }
    }
}

fn configure_ws<R: ServiceRouter<()>>(router: R) -> R {
    router.service(echo)
}

pub fn configure_api<R: ServiceRouter<()>>(router: R) -> R {
    router
        .service(index)
        .service(health)
        .service(web::scope("/ws").configure(configure_ws))
}

pub fn app() -> Router {
    Router::new()
        .configure(configure_api)
        .layer(TraceLayer::new_for_http())
}

#[cfg(test)]
mod tests {
    use super::*;
    use futures_util::{SinkExt, StreamExt};
    use tokio_tungstenite::{connect_async, tungstenite::Message};

    #[tokio::test]
    async fn websocket_echo_over_real_tcp() {
        tokio::time::timeout(std::time::Duration::from_secs(10), async {
            let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let addr = listener.local_addr().unwrap();
            let server = tokio::spawn(async move { axum::serve(listener, app()).await.unwrap() });
            let (mut socket, response) =
                connect_async(format!("ws://{addr}/ws/echo")).await.unwrap();
            assert_eq!(response.status().as_u16(), 101);
            for message in [
                Message::Text("hello".into()),
                Message::Binary(vec![0, 1, 255].into()),
            ] {
                socket.send(message.clone()).await.unwrap();
                assert_eq!(socket.next().await.unwrap().unwrap(), message);
            }
            socket.close(None).await.unwrap();
            server.abort();
        })
        .await
        .expect("websocket test timed out");
    }
}
