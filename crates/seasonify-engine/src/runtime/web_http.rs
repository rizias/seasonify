use std::io::{Read, Write};
use std::net::TcpStream;

pub(super) const MAX_HTTP_BODY_BYTES: usize = 256 * 1024;
pub(super) const MAX_HTTP_HEADER_BYTES: usize = 16 * 1024;

pub(super) struct HttpRequest {
    pub(super) method: String,
    pub(super) path: String,
    pub(super) query: String,
    pub(super) host: String,
    pub(super) token_header: String,
    pub(super) body: Vec<u8>,
}

pub(super) fn write_http_response(
    stream: &mut TcpStream,
    status: &str,
    content_type: &str,
    body: &[u8],
) {
    let header = format!(
        "HTTP/1.1 {status}\r\nContent-Type: {content_type}\r\nCache-Control: no-store\r\nX-Content-Type-Options: nosniff\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    );
    let _ = stream.write_all(header.as_bytes());
    let _ = stream.write_all(body);
    let _ = stream.flush();
}

pub(super) fn write_json(stream: &mut TcpStream, status: &str, value: &serde_json::Value) {
    let body = serde_json::to_vec(value).unwrap_or_else(|_| b"{}".to_vec());
    write_http_response(stream, status, "application/json; charset=utf-8", &body);
}

pub(super) fn read_http_request(
    stream: &mut TcpStream,
) -> Result<HttpRequest, (&'static str, &'static str)> {
    let mut buf = Vec::with_capacity(2048);
    let mut chunk = [0u8; 2048];
    let header_end = loop {
        if let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
            break pos;
        }
        if buf.len() > MAX_HTTP_HEADER_BYTES {
            return Err(("431 Request Header Fields Too Large", "headers too large"));
        }
        let n = stream
            .read(&mut chunk)
            .map_err(|_| ("400 Bad Request", "read failed"))?;
        if n == 0 {
            return Err(("400 Bad Request", "empty request"));
        }
        buf.extend_from_slice(&chunk[..n]);
    };
    let head = std::str::from_utf8(&buf[..header_end])
        .map_err(|_| ("400 Bad Request", "invalid header utf8"))?;
    let (method, path, query, host, token_header, content_length) = parse_http_head(head)?;
    if content_length > MAX_HTTP_BODY_BYTES {
        return Err(("413 Payload Too Large", "body exceeds 256 KiB"));
    }
    let mut body = buf[header_end + 4..].to_vec();
    while body.len() < content_length {
        let want = (content_length - body.len()).min(chunk.len());
        let n = stream
            .read(&mut chunk[..want])
            .map_err(|_| ("400 Bad Request", "body read failed"))?;
        if n == 0 {
            break;
        }
        body.extend_from_slice(&chunk[..n]);
    }
    body.truncate(content_length);
    Ok(HttpRequest {
        method,
        path,
        query,
        host,
        token_header,
        body,
    })
}

type ParsedHead = (String, String, String, String, String, usize);

fn parse_http_head(head: &str) -> Result<ParsedHead, (&'static str, &'static str)> {
    let mut lines = head.split("\r\n");
    let first = lines
        .next()
        .ok_or(("400 Bad Request", "missing request line"))?;
    let mut parts = first.split_whitespace();
    let method = parts
        .next()
        .ok_or(("400 Bad Request", "missing method"))?
        .to_string();
    let target = parts.next().ok_or(("400 Bad Request", "missing target"))?;
    let (path, query) = target
        .split_once('?')
        .map_or((target.to_string(), String::new()), |(p, q)| {
            (p.to_string(), q.to_string())
        });
    let mut host = String::new();
    let mut token_header = String::new();
    let mut content_length = 0usize;
    for line in lines {
        if let Some((name, val)) = line.split_once(':') {
            let key = name.trim();
            let v = val.trim();
            if key.eq_ignore_ascii_case("host") {
                host = v.to_string();
            } else if key.eq_ignore_ascii_case("x-seasonify-token") {
                token_header = v.to_string();
            } else if key.eq_ignore_ascii_case("content-length") {
                content_length = v
                    .parse::<usize>()
                    .map_err(|_| ("400 Bad Request", "bad content-length"))?;
            }
        }
    }
    Ok((method, path, query, host, token_header, content_length))
}

pub(super) fn is_allowed_host(host: &str, port: u16) -> bool {
    host == format!("127.0.0.1:{port}") || host == format!("localhost:{port}")
}

pub(super) fn query_param<'a>(query: &'a str, key: &str) -> Option<&'a str> {
    query.split('&').find_map(|pair| {
        let (k, v) = pair.split_once('=')?;
        (k == key).then_some(v)
    })
}
