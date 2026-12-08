use crate::prefs::{log_line, resolve_save_dir, Prefs};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashSet;
use std::fs::{self, File};
use std::io;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const PARSE_API: &str = "https://parse.rcuts.com:8443/v1/parse";
const UA_IOS: &str = "Mozilla/5.0 (iPhone; CPU iPhone OS 13_3 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) Mobile/15E148 aweme_8.3.1 JsSdk/2.0 NetType/WIFI Channel/App Store ByteLocale/zh Region/CN";
const UA_PC: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36";

#[derive(Debug, Deserialize)]
pub struct SaveRequest {
    pub task_id: Option<String>,
    pub aweme_id: String,
    pub via: Option<String>,
    pub title: Option<String>,
    pub selected: Vec<String>,
}

#[derive(Debug, Serialize)]
pub struct SaveResult {
    pub task_id: String,
    pub ok: bool,
    pub files: Vec<String>,
    pub error: Option<String>,
}

fn sanitize(s: &str) -> String {
    let cleaned: String = s
        .chars()
        .map(|c| match c {
            '\\' | '/' | ':' | '*' | '?' | '"' | '<' | '>' | '|' | '\r' | '\n' | '\t' => ' ',
            _ => c,
        })
        .collect();
    cleaned
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .take(60)
        .collect()
}

fn ext_of(url: &str) -> &'static str {
    let base = url.split('?').next().unwrap_or("");
    let lower = base.to_ascii_lowercase();
    if lower.ends_with(".png") {
        ".png"
    } else if lower.ends_with(".webp") {
        ".webp"
    } else if lower.ends_with(".gif") {
        ".gif"
    } else {
        ".jpg"
    }
}

fn top_quality(ql: &str) -> String {
    ql.split('|')
        .map(|s| s.trim())
        .find(|s| !s.is_empty())
        .unwrap_or("")
        .to_string()
}

fn format_stamp() -> String {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    // 简洁 UTC 时间戳或秒数编码
    format!("{secs}")
}

fn parse_once(aweme_id: &str, quality: &str) -> Result<Value, String> {
    let agent = ureq::AgentBuilder::new()
        .timeout(Duration::from_secs(25))
        .build();
    let body = serde_json::json!({
        "url": format!("https://www.douyin.com/video/{aweme_id}"),
        "sv": "1",
        "client": "ios-shortcut",
        "quality": quality,
    });
    let resp = agent
        .post(PARSE_API)
        .set("Content-Type", "application/json")
        .set("User-Agent", UA_IOS)
        .send_json(body)
        .map_err(|e| format!("parse http: {e}"))?;
    let j: Value = resp
        .into_json()
        .map_err(|e| format!("invalid json: {e}"))?;
    let code = j.get("code").and_then(|v| v.as_i64()).unwrap_or(-1);
    if code != 0 || j.get("data").is_none() {
        let msg = j.get("msg").and_then(|v| v.as_str()).unwrap_or("");
        return Err(format!("code={code} {msg}"));
    }
    Ok(j.get("data").cloned().unwrap_or(Value::Null))
}

/// 流式下载直接写盘，不在内存中缓冲整段视频
fn download_stream(url: &str, dest: &Path) -> Result<u64, String> {
    let agent = ureq::AgentBuilder::new()
        .timeout(Duration::from_secs(120))
        .build();
    let resp = agent
        .get(url)
        .set("Referer", "https://www.douyin.com/")
        .set("User-Agent", UA_PC)
        .call()
        .map_err(|e| format!("http: {e}"))?;
    if resp.status() < 200 || resp.status() >= 300 {
        return Err(format!("http {}", resp.status()));
    }
    let mut reader = resp.into_reader();
    let mut file = File::create(dest).map_err(|e| format!("create file: {e}"))?;
    let bytes = io::copy(&mut reader, &mut file).map_err(|e| format!("write: {e}"))?;
    Ok(bytes)
}

pub fn execute_save(req: SaveRequest, prefs: &Prefs, data_dir: &Path) -> SaveResult {
    let task_id = req.task_id.clone().unwrap_or_else(|| "?".to_string());
    let tag = format!("[DouyinSave] task={task_id}");

    let id = req.aweme_id.trim().to_string();
    if id.len() < 8 || !id.chars().all(|c| c.is_ascii_digit()) {
        log_line(data_dir, &format!("{tag} refuse invalid id={id}"));
        return SaveResult {
            task_id,
            ok: false,
            files: vec![],
            error: Some("无效的作品 ID".to_string()),
        };
    }

    log_line(
        data_dir,
        &format!(
            "{tag} click id={id} via={}",
            req.via.as_deref().unwrap_or("?")
        ),
    );

    let mut d = match parse_once(&id, "all") {
        Ok(v) => v,
        Err(e) => {
            log_line(data_dir, &format!("{tag} parse failed: {e}"));
            return SaveResult {
                task_id,
                ok: false,
                files: vec![],
                error: Some(format!("解析失败: {e}")),
            };
        }
    };

    let got_id = d
        .get("id")
        .and_then(|v| v.as_str().map(|s| s.to_string()).or_else(|| v.as_i64().map(|n| n.to_string())))
        .unwrap_or_default();
    if !got_id.is_empty() && got_id != id {
        log_line(data_dir, &format!("{tag} ABORT id mismatch {got_id} != {id}"));
        return SaveResult {
            task_id,
            ok: false,
            files: vec![],
            error: Some("解析结果与当前作品不一致，已取消".to_string()),
        };
    }

    let ql = d.get("quality_list").and_then(|v| v.as_str()).unwrap_or("");
    let cur_q = d.get("quality").and_then(|v| v.as_str()).unwrap_or("");
    let top = top_quality(ql);
    if !top.is_empty() && cur_q != top {
        if let Ok(d2) = parse_once(&id, &top) {
            let id2 = d2
                .get("id")
                .and_then(|v| v.as_str().map(|s| s.to_string()).or_else(|| v.as_i64().map(|n| n.to_string())))
                .unwrap_or_default();
            if id2 == id {
                d = d2;
                log_line(data_dir, &format!("{tag} upgraded quality to {top}"));
            }
        }
    }

    let title = d
        .get("title")
        .and_then(|v| v.as_str())
        .or_else(|| d.get("desc").and_then(|v| v.as_str()))
        .or(req.title.as_deref())
        .unwrap_or("douyin")
        .trim()
        .to_string();
    let base = {
        let s = sanitize(&title);
        if s.is_empty() { "douyin".to_string() } else { s }
    };
    let stamp = format_stamp();
    let dir_str = resolve_save_dir(prefs);
    let dir = PathBuf::from(&dir_str);
    if let Err(e) = fs::create_dir_all(&dir) {
        return SaveResult {
            task_id,
            ok: false,
            files: vec![],
            error: Some(format!("无法创建保存目录: {e}")),
        };
    }

    let item_type = d
        .get("type")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    let medias = d
        .get("medias")
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default();

    let mut seen_urls = HashSet::new();
    let mut imgs: Vec<(usize, String)> = medias
        .iter()
        .enumerate()
        .filter_map(|(i, m)| {
            let t = m.get("type").and_then(|v| v.as_str())?;
            let u = m.get("url").and_then(|v| v.as_str())?;
            if t == "image" && !u.is_empty() && seen_urls.insert(u.to_string()) {
                let idx = m.get("index").and_then(|v| v.as_u64()).unwrap_or(i as u64) as usize;
                Some((idx, u.to_string()))
            } else {
                None
            }
        })
        .collect();
    imgs.sort_by_key(|x| x.0);

    let is_image_post = item_type != "video" && !imgs.is_empty();
    let mut stem = format!("{base}_{stamp}");
    for k in 0..100 {
        let cand = if k == 0 {
            stem.clone()
        } else {
            format!("{stem}_{k}")
        };
        let probe = dir.join(format!(
            "{cand}{}",
            if is_image_post { "_01.jpg" } else { ".mp4" }
        ));
        if !probe.exists() {
            stem = cand;
            break;
        }
    }

    let sel: HashSet<&str> = req.selected.iter().map(|s| s.as_str()).collect();
    let mut jobs: Vec<(String, String)> = Vec::new();

    if sel.contains("media") {
        if is_image_post {
            for (i, (_, u)) in imgs.iter().enumerate() {
                jobs.push((format!("{stem}_{:02}.jpg", i + 1), u.clone()));
            }
        } else {
            let v_url = d
                .get("video")
                .and_then(|v| v.as_str())
                .or_else(|| medias.first().and_then(|m| m.get("url")).and_then(|v| v.as_str()))
                .unwrap_or("");
            if !v_url.is_empty() {
                jobs.push((format!("{stem}.mp4"), v_url.to_string()));
            }
        }
    }

    if sel.contains("music") {
        let mu = d
            .get("music")
            .and_then(|m| m.get("url"))
            .and_then(|v| v.as_str())
            .or_else(|| d.get("audio").and_then(|v| v.as_str()))
            .unwrap_or("");
        if !mu.is_empty() {
            jobs.push((format!("{stem}.mp3"), mu.to_string()));
        }
    }

    if sel.contains("cover") {
        if let Some(cu) = d.get("cover").and_then(|v| v.as_str()).filter(|s| !s.is_empty()) {
            jobs.push((format!("{stem}_cover{}", ext_of(cu)), cu.to_string()));
        }
    }

    if sel.contains("music_cover") {
        if let Some(mc) = d
            .get("music")
            .and_then(|m| m.get("cover"))
            .and_then(|v| v.as_str())
            .filter(|s| !s.is_empty())
        {
            jobs.push((format!("{stem}_music_cover{}", ext_of(mc)), mc.to_string()));
        }
    }

    if sel.contains("avatar") {
        if let Some(av) = d
            .get("author")
            .and_then(|a| a.get("avatar"))
            .and_then(|v| v.as_str())
            .filter(|s| !s.is_empty())
        {
            jobs.push((format!("{stem}_avatar{}", ext_of(av)), av.to_string()));
        }
    }

    let wants_text = sel.contains("text") && !title.is_empty();
    if jobs.is_empty() && !wants_text {
        return SaveResult {
            task_id,
            ok: false,
            files: vec![],
            error: Some("所选资源均为空".to_string()),
        };
    }

    let mut files = Vec::new();
    for (name, url) in jobs {
        let dest = dir.join(&name);
        match download_stream(&url, &dest) {
            Ok(bytes) => {
                log_line(data_dir, &format!("{tag} ok -> {name} ({bytes}B)"));
                files.push(name);
            }
            Err(e) => {
                log_line(data_dir, &format!("{tag} fail {name}: {e}"));
            }
        }
    }

    if wants_text {
        let txt_name = format!("{stem}.txt");
        if let Err(e) = fs::write(dir.join(&txt_name), format!("{title}\n")) {
            log_line(data_dir, &format!("{tag} fail text: {e}"));
        } else {
            files.push(txt_name);
        }
    }

    let ok = !files.is_empty();
    log_line(data_dir, &format!("{tag} DONE ok={ok} files={}", files.len()));
    SaveResult {
        task_id,
        ok,
        files,
        error: if ok { None } else { Some("全部文件下载失败".to_string()) },
    }
}
