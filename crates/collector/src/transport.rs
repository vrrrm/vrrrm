//! 実際の通信。テストでは `Transport` を差し替える。

use crate::Request;
use std::time::Duration;

/// サイトの画面を開いたときに渡される Cookie
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Session {
    pub cookie: String,
    /// POST に付ける、復号済みの XSRF-TOKEN
    pub xsrf: String,
}

const XSRF: &str = "XSRF-TOKEN";
/// 応答をあきらめるまでの時間
pub(crate) const TIMEOUT: Duration = Duration::from_secs(20);

impl Session {
    pub(crate) fn from_cookies(set_cookies: &[String]) -> Option<Self> {
        let pairs: Vec<(&str, &str)> = set_cookies
            .iter()
            .filter_map(|c| c.split(';').next()?.split_once('='))
            .map(|(k, v)| (k.trim(), v.trim()))
            .collect();
        let (_, token) = pairs.iter().find(|(k, _)| *k == XSRF)?;
        let cookie = pairs.iter().map(|(k, v)| format!("{k}={v}")).collect::<Vec<_>>().join("; ");
        Some(Self { cookie, xsrf: percent_decode(token) })
    }
}

fn percent_decode(s: &str) -> String {
    let mut out = Vec::with_capacity(s.len());
    let mut rest = s.as_bytes();
    while let Some((&first, tail)) = rest.split_first() {
        let hex = |b: u8| char::from(b).to_digit(16);
        if first == b'%'
            && let [a, b, after @ ..] = tail
            && let (Some(a), Some(b)) = (hex(*a), hex(*b))
        {
            out.push((a * 16 + b) as u8);
            rest = after;
        } else {
            out.push(first);
            rest = tail;
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Response {
    pub status: u16,
    pub set_cookies: Vec<String>,
    pub retry_after: Option<Duration>,
    pub text: String,
}

pub trait Transport {
    /// 1回だけ送る。中で再送や転送先の追跡をすると、数と間隔を守れなくなる
    fn send(&mut self, request: &Request, session: Option<&Session>) -> Result<Response, String>;
}

pub struct Http {
    agent: ureq::Agent,
    base: String,
}

impl Http {
    /// `user_agent` はアプリの名前と版にする。ブラウザのふりはしない
    pub fn new(base: &str, user_agent: &str) -> Self {
        let agent = ureq::Agent::config_builder()
            .timeout_global(Some(TIMEOUT))
            .max_redirects(0)
            .max_redirects_will_error(false)
            .http_status_as_error(false)
            .https_only(base.starts_with("https:"))
            .user_agent(user_agent)
            .build()
            .new_agent();
        Self { agent, base: base.trim_end_matches('/').to_owned() }
    }
}

impl Transport for Http {
    fn send(&mut self, request: &Request, session: Option<&Session>) -> Result<Response, String> {
        let url = format!("{}{}", self.base, request.path);
        let result = match &request.body {
            None => {
                let mut r = self.agent.get(&url);
                if let Some(s) = session {
                    r = r.header("Cookie", &s.cookie).header("X-Requested-With", "XMLHttpRequest");
                }
                r.call()
            }
            Some(body) => {
                let mut r = self
                    .agent
                    .post(&url)
                    .header("Content-Type", "application/json")
                    .header("X-Requested-With", "XMLHttpRequest");
                if let Some(s) = session {
                    r = r.header("Cookie", &s.cookie).header("X-XSRF-TOKEN", &s.xsrf);
                }
                r.send(body.to_string())
            }
        };
        let mut response = result.map_err(|e| e.to_string())?;
        let headers = response.headers();
        let text_of = |v: &ureq::http::HeaderValue| v.to_str().ok().map(str::to_owned);
        let set_cookies = headers.get_all("set-cookie").iter().filter_map(text_of).collect();
        let retry_after = headers
            .get("retry-after")
            .and_then(text_of)
            .and_then(|s| s.trim().parse().ok())
            .map(Duration::from_secs);
        let status = response.status().as_u16();
        let text = response.body_mut().read_to_string().map_err(|e| e.to_string())?;
        Ok(Response { status, set_cookies, retry_after, text })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn session_needs_the_token() {
        let cookies = [
            "XSRF-TOKEN=ab%3D%3d%zz; expires=x; path=/".to_owned(),
            "race_info_session=s1; HttpOnly".to_owned(),
        ];
        let s = Session::from_cookies(&cookies).unwrap();
        assert_eq!(s.cookie, "XSRF-TOKEN=ab%3D%3d%zz; race_info_session=s1");
        assert_eq!(s.xsrf, "ab==%zz");
        assert_eq!(Session::from_cookies(&cookies[1..]), None);
    }
}
