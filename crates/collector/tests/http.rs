//! 本物の通信部品を、自分の PC の中の偽サーバーにつないで確かめる。

use collector::{Http, Request, Response, Session, Transport};
use serde_json::json;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::sync::mpsc::{Receiver, channel};
use std::time::Duration;

/// 渡した応答を順に返し、受け取った要求を記録する。空の応答は、何も返さずに切る
fn serve(replies: Vec<&'static str>) -> (String, Receiver<String>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let (tx, rx) = channel();
    std::thread::spawn(move || {
        for reply in replies {
            let (mut stream, _) = listener.accept().unwrap();
            let mut reader = BufReader::new(stream.try_clone().unwrap());
            let mut text = String::new();
            while !text.ends_with("\r\n\r\n") {
                if reader.read_line(&mut text).unwrap() == 0 {
                    break;
                }
            }
            let lower = text.to_lowercase();
            let length = lower.lines().find_map(|l| l.strip_prefix("content-length: ")?.parse().ok());
            let mut body = vec![0; length.unwrap_or(0)];
            reader.read_exact(&mut body).unwrap();
            text.push_str(&String::from_utf8(body).unwrap());
            tx.send(text).unwrap();
            stream.write_all(reply.as_bytes()).unwrap();
        }
    });
    (base, rx)
}

const PAGE: Request = Request { path: "/race_info/", body: None };

fn send(base: &str, request: &Request, session: Option<&Session>) -> Result<Response, String> {
    Http::new(base, "autorace-next/0.1.0").send(request, session)
}

#[test]
fn the_app_gives_its_own_name() {
    let (base, seen) = serve(vec![
        "HTTP/1.1 200 OK\r\nSet-Cookie: XSRF-TOKEN=a%3D; path=/\r\nSet-Cookie: race_info_session=b\r\nContent-Length: 2\r\nConnection: close\r\n\r\nok",
    ]);
    let r = send(&base, &PAGE, None).unwrap();
    assert_eq!((r.status, r.text.as_str(), r.set_cookies.len()), (200, "ok", 2));
    let text = seen.recv().unwrap().to_lowercase();
    assert!(text.starts_with("get /race_info/ http/1.1\r\n"), "{text}");
    assert!(text.contains("user-agent: autorace-next/0.1.0\r\n"), "{text}");
    assert!(!text.contains("mozilla") && !text.contains("cookie:"), "{text}");
}

#[test]
fn a_post_carries_the_session_and_json() {
    let (base, seen) = serve(vec!["HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\n{}"]);
    let session = Session { cookie: "XSRF-TOKEN=a%3D; race_info_session=b".into(), xsrf: "a=".into() };
    let request = Request { path: "/race_info/Odds", body: Some(json!({"raceNo": 1})) };
    send(&base, &request, Some(&session)).unwrap();
    let text = seen.recv().unwrap();
    let lower = text.to_lowercase();
    assert!(text.ends_with(r#"{"raceNo":1}"#), "{text}");
    for header in
        ["cookie: xsrf-token=a%3d; race_info_session=b", "x-xsrf-token: a=", "content-type: application/json"]
    {
        assert_eq!(lower.matches(&format!("\r\n{header}\r\n")).count(), 1, "{header}\n{text}");
    }
}

#[test]
fn refusals_and_redirects_are_returned_as_they_are() {
    let (base, seen) = serve(vec![
        "HTTP/1.1 429 Too Many Requests\r\nRetry-After: 120\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
        "HTTP/1.1 302 Found\r\nLocation: /elsewhere\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
        "HTTP/1.1 503 Service Unavailable\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
    ]);
    let r = send(&base, &PAGE, None).unwrap();
    assert_eq!((r.status, r.retry_after), (429, Some(Duration::from_secs(120))));
    assert_eq!(send(&base, &PAGE, None).unwrap().status, 302);
    assert_eq!(send(&base, &PAGE, None).unwrap().status, 503);
    assert_eq!(seen.iter().count(), 3, "転送先を追うか、送り直している");
}

#[test]
fn a_dropped_connection_is_not_retried() {
    let (base, seen) = serve(vec!["", ""]);
    assert!(send(&base, &PAGE, None).is_err());
    assert!(seen.recv_timeout(Duration::from_secs(5)).is_ok());
    assert!(seen.recv_timeout(Duration::from_millis(500)).is_err());
}

/// 使い回した接続が切られたときも、部品の中で送り直すと送信の数が合わなくなる
#[test]
fn a_reused_connection_is_not_retried_either() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let (tx, seen) = channel();
    std::thread::spawn(move || {
        for (n, stream) in listener.incoming().enumerate() {
            let mut stream = stream.unwrap();
            let mut reader = BufReader::new(stream.try_clone().unwrap());
            let mut read_request = || {
                let mut text = String::new();
                while !text.ends_with("\r\n\r\n") && reader.read_line(&mut text).unwrap_or(0) > 0 {}
                text.ends_with("\r\n\r\n")
            };
            if read_request() {
                tx.send(n).unwrap();
            }
            stream.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\nok").unwrap();
            // 2件目は、受け取ってから何も返さずに切る
            if read_request() {
                tx.send(n).unwrap();
            }
        }
    });
    let mut http = Http::new(&base, "autorace-next/0.1.0");
    assert_eq!(http.send(&PAGE, None).unwrap().text, "ok");
    assert!(http.send(&PAGE, None).is_err());
    std::thread::sleep(Duration::from_millis(300));
    assert_eq!(seen.try_iter().collect::<Vec<_>>(), [0, 0], "同じ接続で2件だけ届くはず");
}
