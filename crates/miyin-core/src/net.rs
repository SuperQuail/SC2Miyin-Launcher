//! 轻量网络查询：探测 HTTPS 可用性、查找 SC2绝迹 的最新投稿。
//!
//! 投稿查询沿用启动器的网络设置，只读取公开页面和动态。

use std::time::{Duration, Instant};

use crate::update::net::{self, DetectedProxy, NetworkSettings, ProxyMode};

/// 这个 HTTPS 地址能不能用。
///
/// 判据是**拿到了任何一个 HTTP 响应**（哪怕 404 / 403）—— 那说明 TLS 握手过了、
/// 服务器在那儿；连不上、证书不被信任、超时，都算"用不了"，调用方退回 HTTP。
///
/// 代理走环境变量里那一套（reqwest 默认行为）：用户的浏览器要是得穿代理才出得去，
/// 这里也该穿 —— 不然探测结果和用户实际能打开的东西对不上。
pub fn https_usable(url: &str) -> bool {
    let Ok(client) = reqwest::blocking::Client::builder()
        // 最坏 3 秒就放弃：这是用户点了一下按钮在等的结果，
        // 宁可偶尔把"慢但能用"判成不能用（退回 HTTP 照样打得开），也不能让人干等
        .connect_timeout(Duration::from_secs(2))
        .timeout(Duration::from_secs(3))
        .redirect(reqwest::redirect::Policy::limited(5))
        .user_agent("SC2Miyin-Launcher")
        .build()
    else {
        return false;
    };

    // HEAD 最省流量；有些服务器不认 HEAD，那就再试一次 GET（只读头，不读体）
    if client.head(url).send().is_ok() {
        return true;
    }
    client.get(url).send().is_ok()
}

fn video_url(id: &str) -> Option<String> {
    (id.len() == 12 && id.starts_with("BV") && id.bytes().all(|b| b.is_ascii_alphanumeric()))
        .then(|| format!("https://www.bilibili.com/video/{id}/"))
}

fn latest_archive(feed: &serde_json::Value) -> Option<String> {
    feed.pointer("/data/items")?
        .as_array()?
        .iter()
        .filter_map(|item| {
            let author = item.pointer("/modules/module_author")?;
            if author["mid"].as_u64()? != 32724316 || item["type"] != "DYNAMIC_TYPE_AV" {
                return None;
            }
            let id = item
                .pointer("/modules/module_dynamic/major/archive/bvid")?
                .as_str()?;
            Some((author["pub_ts"].as_u64()?, video_url(id)?))
        })
        .max()
        .map(|(_, url)| url)
}

/// 一次查询（含回退代理）的总时限，避免目标服务器不可达时长时间占用后台线程。
const VIDEO_LOOKUP_TIMEOUT: Duration = Duration::from_secs(4);

/// 读取公开作者卡，失败时查动态。国内站点在自动模式下优先直连。
pub fn latest_sc2_video(settings: &NetworkSettings) -> Option<String> {
    let deadline = Instant::now() + VIDEO_LOOKUP_TIMEOUT;
    match settings.proxy_mode {
        ProxyMode::Off => fetch_sc2_video(None, deadline),
        ProxyMode::Manual => fetch_sc2_video(Some(&net::detect_proxy(settings)?), deadline),
        ProxyMode::Auto => fetch_sc2_video(None, deadline)
            .or_else(|| fetch_sc2_video(Some(&net::detect_proxy(settings)?), deadline)),
    }
}

fn remaining(deadline: Instant) -> Option<Duration> {
    deadline
        .checked_duration_since(Instant::now())
        .filter(|left| !left.is_zero())
}

fn fetch_sc2_video(proxy: Option<&DetectedProxy>, deadline: Instant) -> Option<String> {
    let client = net::build_client(
        proxy,
        "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36",
    ).ok()?;
    // 搜索页的作者卡按投稿时间排列，只读指定 UID 卡片内的第一条。
    if let Some(url) = client
        .get("https://search.bilibili.com/all?keyword=SC2绝迹")
        .timeout(remaining(deadline)?)
        .send()
        .ok()
        .and_then(|r| r.error_for_status().ok())
        .and_then(|r| r.text().ok())
        .and_then(|html| card_video(&html))
    {
        return Some(url);
    }
    let feed = client
        .get("https://api.bilibili.com/x/polymer/web-dynamic/v1/feed/space?host_mid=32724316")
        .timeout(remaining(deadline)?)
        .header("Referer", "https://space.bilibili.com/32724316/")
        .send()
        .ok()?
        .error_for_status()
        .ok()?
        .json()
        .ok()?;
    latest_archive(&feed)
}

fn card_video(html: &str) -> Option<String> {
    let videos = html
        .split("class=\"b-user-video-card ")
        .skip(1)
        .filter_map(|card| card.split_once("class=\"user-video-info "))
        .find(|(author, _)| {
            author.contains("href=\"//space.bilibili.com/32724316\"") && author.contains("SC2绝迹")
        })?
        .1;
    let (before, video) = videos.split_once("href=\"//www.bilibili.com/video/")?;
    if before.len() > 4096 {
        return None;
    }
    video_url(video.split_once('/')?.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "requires live Bilibili"]
    fn live_video() {
        println!("{}", latest_sc2_video(&NetworkSettings::default()).unwrap());
    }

    #[test]
    fn card_uses_only_first_video_of_expected_author() {
        let card = r#"<div class="b-user-video-card item"><a href="//space.bilibili.com/32724316">SC2绝迹</a><div class="user-video-info list"><a href="//www.bilibili.com/video/BV1234567890/"></a><a href="//www.bilibili.com/video/BV9999999999/"></a></div></div>"#;
        let other = card
            .replace("32724316", "11")
            .replace("1234567890", "1111111111");
        assert_eq!(card_video(&other), None);
        assert_eq!(card_video(&card.replace("SC2绝迹", "其他用户")), None);
        assert_eq!(card_video(&card.replace("1234567890", "123456789?")), None);
        assert_eq!(
            card_video(&format!("{other}{card}")).as_deref(),
            Some("https://www.bilibili.com/video/BV1234567890/")
        );
    }

    #[test]
    fn latest_ignores_pin_and_other_authors() {
        let item = |mid, pub_ts, bvid: &str| {
            serde_json::json!({
                "type":"DYNAMIC_TYPE_AV","modules":{"module_author":{"mid":mid,"pub_ts":pub_ts},
                "module_dynamic":{"major":{"archive":{"bvid":bvid}}}}
            })
        };
        let feed = serde_json::json!({"data":{"items":[item(32724316,1,"BV1111111111"),item(32724316,2,"BV2222222222"),item(2,3,"BV3333333333")]}});
        assert_eq!(
            latest_archive(&feed).as_deref(),
            Some("https://www.bilibili.com/video/BV2222222222/")
        );
    }

    /// 一个不存在的地址必须干净地返回 false，不能 panic。
    #[test]
    fn unreachable_host_is_false() {
        assert!(!https_usable("https://127.0.0.1:1/"));
    }
}
