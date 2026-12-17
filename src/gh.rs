//! GitHub release lookup, download and unpacking.

use std::fs;
use std::io::{Cursor, Read, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct Release {
    pub tag: String,
    pub date: String,
    pub asset_name: String,
    pub asset_url: String,
    pub size: u64,
}

fn agent() -> ureq::Agent {
    ureq::AgentBuilder::new()
        .user_agent("ThermappticSuit")
        .timeout_connect(Duration::from_secs(10))
        .timeout_read(Duration::from_secs(60))
        .build()
}

/// Latest non-draft release (prereleases included, like the website) that has a Windows asset.
pub fn latest(repo: &str) -> Result<Release, String> {
    let url = format!("https://api.github.com/repos/{repo}/releases?per_page=10");
    let resp = agent()
        .get(&url)
        .set("Accept", "application/vnd.github+json")
        .call()
        .map_err(|e| match e {
            ureq::Error::Status(404, _) => "no public release".to_string(),
            ureq::Error::Status(403, _) | ureq::Error::Status(429, _) => {
                "GitHub rate limit, try again later".to_string()
            }
            other => format!("offline? ({other})"),
        })?;
    let body = resp.into_string().map_err(|e| e.to_string())?;
    let json: serde_json::Value = serde_json::from_str(&body).map_err(|e| e.to_string())?;
    for rel in json.as_array().ok_or("bad response")? {
        if rel["draft"].as_bool().unwrap_or(false) {
            continue;
        }
        let assets = rel["assets"].as_array().cloned().unwrap_or_default();
        if let Some(a) = pick_asset(&assets) {
            return Ok(Release {
                tag: rel["tag_name"].as_str().unwrap_or("?").to_string(),
                date: rel["published_at"]
                    .as_str()
                    .or(rel["created_at"].as_str())
                    .unwrap_or("")
                    .chars()
                    .take(10)
                    .collect(),
                asset_name: a["name"].as_str().unwrap_or("").to_string(),
                asset_url: a["browser_download_url"].as_str().unwrap_or("").to_string(),
                size: a["size"].as_u64().unwrap_or(0),
            });
        }
    }
    Err("no release with a Windows file".into())
}

fn pick_asset(assets: &[serde_json::Value]) -> Option<&serde_json::Value> {
    let mut best: Option<(i32, &serde_json::Value)> = None;
    for a in assets {
        let name = a["name"].as_str().unwrap_or("").to_lowercase();
        let is_zip = name.ends_with(".zip");
        let is_exe = name.ends_with(".exe");
        if !is_zip && !is_exe {
            continue;
        }
        if ["linux", "macos", "darwin", "arm64", "aarch64", "source", "src", "setup", "installer"]
            .iter()
            .any(|bad| name.contains(bad))
        {
            continue;
        }
        let mut score = if is_zip { 3 } else { 2 };
        if name.contains("win") || name.contains("x64") {
            score += 1;
        }
        if best.map_or(true, |(s, _)| score > s) {
            best = Some((score, a));
        }
    }
    best.map(|(_, a)| a)
}

/// Downloads the release asset and unpacks it into `dir`, overwriting but never deleting
/// (portable apps keep their settings next to the exe). Returns the exe path relative to `dir`.
pub fn install(
    rel: &Release,
    dir: &Path,
    exe_hints: &[&str],
    mut progress: impl FnMut(f32),
) -> Result<String, String> {
    let resp = agent()
        .get(&rel.asset_url)
        .call()
        .map_err(|e| format!("download failed ({e})"))?;
    let total = resp
        .header("Content-Length")
        .and_then(|v| v.parse::<u64>().ok())
        .unwrap_or(rel.size)
        .max(1);
    let mut reader = resp.into_reader();
    let mut data = Vec::with_capacity(total as usize);
    let mut buf = [0u8; 32 * 1024];
    loop {
        let n = reader.read(&mut buf).map_err(|e| format!("download failed ({e})"))?;
        if n == 0 {
            break;
        }
        data.extend_from_slice(&buf[..n]);
        progress((data.len() as f32 / total as f32).min(1.0));
    }
    progress(1.0);

    fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    cleanup_old(dir);

    if rel.asset_name.to_lowercase().ends_with(".zip") {
        unzip(&data, dir)?;
    } else {
        write_file(&dir.join(&rel.asset_name), &data)?;
    }
    find_exe(dir, exe_hints).ok_or_else(|| "no exe found in the download".to_string())
}

fn unzip(data: &[u8], dir: &Path) -> Result<(), String> {
    let mut zip = zip::ZipArchive::new(Cursor::new(data)).map_err(|e| format!("bad zip ({e})"))?;
    // Strip one shared top-level folder, if the zip has one.
    let mut names = Vec::new();
    for i in 0..zip.len() {
        let f = zip.by_index(i).map_err(|e| e.to_string())?;
        if let Some(p) = f.enclosed_name() {
            names.push(p);
        }
    }
    let strip = common_root(&names);
    for i in 0..zip.len() {
        let mut f = zip.by_index(i).map_err(|e| e.to_string())?;
        let Some(path) = f.enclosed_name() else { continue }; // refuses ../ and absolute paths
        let rel: PathBuf = match &strip {
            Some(root) => match path.strip_prefix(root) {
                Ok(p) => p.to_path_buf(),
                Err(_) => path,
            },
            None => path,
        };
        if rel.as_os_str().is_empty() {
            continue;
        }
        let out = dir.join(&rel);
        if f.is_dir() {
            fs::create_dir_all(&out).map_err(|e| e.to_string())?;
            continue;
        }
        if let Some(parent) = out.parent() {
            fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        let mut bytes = Vec::with_capacity(f.size() as usize);
        f.read_to_end(&mut bytes).map_err(|e| e.to_string())?;
        write_file(&out, &bytes)?;
    }
    Ok(())
}

fn common_root(names: &[PathBuf]) -> Option<PathBuf> {
    let mut root: Option<PathBuf> = None;
    for n in names {
        let mut comps = n.components();
        let first = PathBuf::from(comps.next()?.as_os_str());
        if comps.next().is_none() {
            return None; // a file at the top level: nothing to strip
        }
        match &root {
            None => root = Some(first),
            Some(r) if *r == first => {}
            _ => return None,
        }
    }
    root
}

/// Writes a file. If the target is a running exe (locked), it is renamed to `.old` first;
/// Windows allows renaming a running exe, and the leftover is removed on the next install.
fn write_file(path: &Path, data: &[u8]) -> Result<(), String> {
    let write = |p: &Path| -> std::io::Result<()> {
        let mut f = fs::File::create(p)?;
        f.write_all(data)
    };
    if write(path).is_ok() {
        return Ok(());
    }
    if path.exists() {
        let mut old = path.as_os_str().to_owned();
        old.push(".old");
        let old = PathBuf::from(old);
        let _ = fs::remove_file(&old);
        fs::rename(path, &old).map_err(|e| format!("{} is locked ({e})", file_name(path)))?;
        write(path).map_err(|e| format!("could not write {} ({e})", file_name(path)))
    } else {
        write(path).map_err(|e| format!("could not write {} ({e})", file_name(path)))
    }
}

fn file_name(p: &Path) -> String {
    p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
}

fn cleanup_old(dir: &Path) {
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        let Ok(rd) = fs::read_dir(&d) else { continue };
        for e in rd.flatten() {
            let p = e.path();
            if p.is_dir() {
                stack.push(p);
            } else if p.extension().is_some_and(|x| x == "old") {
                let _ = fs::remove_file(p);
            }
        }
    }
}

/// Picks the program's exe: a name matching a hint wins, else the shallowest/largest exe.
fn find_exe(dir: &Path, hints: &[&str]) -> Option<String> {
    let mut found: Vec<(usize, u64, PathBuf)> = Vec::new();
    let mut stack = vec![(dir.to_path_buf(), 0usize)];
    while let Some((d, depth)) = stack.pop() {
        let Ok(rd) = fs::read_dir(&d) else { continue };
        for e in rd.flatten() {
            let p = e.path();
            if p.is_dir() {
                if depth < 2 {
                    stack.push((p, depth + 1));
                }
            } else if p.extension().is_some_and(|x| x.eq_ignore_ascii_case("exe")) {
                let size = e.metadata().map(|m| m.len()).unwrap_or(0);
                found.push((depth, size, p));
            }
        }
    }
    let norm = |p: &Path| -> String {
        p.file_stem()
            .map(|s| s.to_string_lossy().to_lowercase())
            .unwrap_or_default()
            .chars()
            .filter(|c| c.is_alphanumeric())
            .collect()
    };
    let hinted = found
        .iter()
        .filter(|(_, _, p)| {
            let n = norm(p);
            let s = n.as_str();
            !s.contains("unins") && hints.iter().any(|h| s.contains(&h.replace('-', "")))
        })
        .min_by_key(|(depth, size, _)| (*depth, std::cmp::Reverse(*size)));
    let pick = hinted.or_else(|| {
        found
            .iter()
            .filter(|(_, _, p)| !norm(p).contains("unins"))
            .min_by_key(|(depth, size, _)| (*depth, std::cmp::Reverse(*size)))
    })?;
    pick.2
        .strip_prefix(dir)
        .ok()
        .map(|r| r.to_string_lossy().into_owned())
}

#[cfg(test)]
mod tests {
    /// Network test: `cargo test -- --ignored --nocapture`. Installs every app into a temp dir.
    #[test]
    #[ignore]
    fn install_all() {
        for def in crate::apps::APPS {
            let rel = super::latest(def.repo).unwrap_or_else(|e| panic!("{}: {e}", def.name));
            let dir = std::env::temp_dir().join("suit-test").join(def.name);
            let exe = super::install(&rel, &dir, def.exe_hints, |_| {}).unwrap();
            println!("{} {} {} -> {}", def.name, rel.tag, rel.asset_name, exe);
            assert!(dir.join(&exe).exists());
        }
    }
}
