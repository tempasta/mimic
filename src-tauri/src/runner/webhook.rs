use std::time::Duration;

use reqwest::StatusCode;
use reqwest::blocking::Client;
use serde_json::{Map, Value};

fn format_http_error(status: StatusCode) -> String {
    let reason = status.canonical_reason().unwrap_or("");
    format!("HTTP {}: {}", status.as_u16(), reason)
}

fn request_error_reason(error: reqwest::Error) -> String {
    if error.is_timeout() {
        return "timed out".to_string();
    }
    if error.is_connect() {
        return "connection failed".to_string();
    }
    error.without_url().to_string()
}

pub fn webhook_error_reason(error: reqwest::Error) -> String {
    request_error_reason(error)
}

pub fn send_webhook_payload(
    url: &str,
    payload: &Map<String, Value>,
    timeout: f64,
) -> Result<(), String> {
    let client = Client::builder()
        .timeout(Duration::from_secs_f64(timeout.max(0.0)))
        .build()
        .map_err(request_error_reason)?;
    let response = client
        .post(url)
        .header("Content-Type", "application/json")
        .json(payload)
        .send()
        .map_err(request_error_reason)?;
    let status = response.status();
    if !status.is_success() {
        return Err(format_http_error(status));
    }
    let _ = response.bytes();
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::io::{Read, Write};
    use std::net::TcpListener;

    #[test]
    fn formats_http_error_without_url_or_payload() {
        let message = format_http_error(StatusCode::BAD_REQUEST);
        assert_eq!(message, "HTTP 400: Bad Request");
    }

    #[test]
    fn posts_json_payload_and_reports_http_failure() {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind test listener");
        let addr = listener.local_addr().expect("listener address");
        let handle = std::thread::spawn(move || {
            if let Ok((mut stream, _)) = listener.accept() {
                let mut buffer = [0u8; 2048];
                let _ = stream.read(&mut buffer);
                let _ = stream.write_all(
                    b"HTTP/1.1 400 Bad Request\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                );
            }
        });
        let payload = json!({"content": "hello"})
            .as_object()
            .cloned()
            .unwrap_or_default();
        let result = send_webhook_payload(&format!("http://{addr}/hook"), &payload, 2.0);
        let _ = handle.join();
        assert_eq!(result, Err("HTTP 400: Bad Request".to_string()));
    }
}
