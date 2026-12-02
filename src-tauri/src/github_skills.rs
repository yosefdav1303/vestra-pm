//! Pemasang skill Assistant dari GitHub.
//!
//! Repository hanya diunduh sebagai ZIP dan file Markdown skill dibaca di
//! memori. Tidak ada file yang diekstrak ke disk atau script yang dijalankan.

use serde::Serialize;
use std::io::{Cursor, Read};

const MAX_ZIP_BYTES: usize = 15 * 1024 * 1024;
const MAX_SKILL_BYTES: usize = 200 * 1024;
const MAX_SKILL_FILES: usize = 16;

#[derive(Debug, Serialize)]
pub struct GithubSkillFile {
    pub path: String,
    pub text: String,
}

fn repo_slug(input: &str) -> Result<String, String> {
    let cleaned = input
        .trim()
        .trim_start_matches("https://github.com/")
        .trim_start_matches("http://github.com/")
        .trim_start_matches("github.com/")
        .trim_end_matches('/')
        .trim_end_matches(".git");
    let valid = cleaned.split('/').count() == 2
        && cleaned
            .split('/')
            .all(|part| !part.is_empty() && part.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | '-')));
    if valid {
        Ok(cleaned.to_string())
    } else {
        Err("Use a GitHub repository like owner/repo".into())
    }
}

fn client() -> Result<reqwest::Client, String> {
    reqwest::Client::builder()
        .user_agent("Vestra skill installer")
        .timeout(std::time::Duration::from_secs(25))
        .build()
        .map_err(|error| error.to_string())
}

async fn default_branch(client: &reqwest::Client, slug: &str) -> Option<String> {
    #[derive(serde::Deserialize)]
    struct Repo {
        default_branch: Option<String>,
    }
    let response = client
        .get(format!("https://api.github.com/repos/{slug}"))
        .header("Accept", "application/vnd.github+json")
        .send()
        .await
        .ok()?;
    if !response.status().is_success() {
        return None;
    }
    response
        .json::<Repo>()
        .await
        .ok()?
        .default_branch
        .filter(|branch| !branch.is_empty())
}

async fn download_zip(
    client: &reqwest::Client,
    slug: &str,
    branch: &str,
) -> Result<Vec<u8>, String> {
    let response = client
        .get(format!(
            "https://codeload.github.com/{slug}/zip/refs/heads/{branch}"
        ))
        .send()
        .await
        .map_err(|error| error.to_string())?;
    if !response.status().is_success() {
        return Err(format!("HTTP {}", response.status()));
    }
    if response
        .content_length()
        .is_some_and(|length| length as usize > MAX_ZIP_BYTES)
    {
        return Err("The repository is too large".into());
    }
    let mut response = response;
    let mut bytes = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(|error| error.to_string())? {
        if bytes.len() + chunk.len() > MAX_ZIP_BYTES {
            return Err("The repository is too large".into());
        }
        bytes.extend_from_slice(&chunk);
    }
    Ok(bytes)
}

fn is_skill_path(path: &str) -> bool {
    let lower = path.to_ascii_lowercase();
    let parts: Vec<&str> = lower.split('/').collect();
    if lower == "skill.md" || lower == "antislop.md" {
        return true;
    }
    parts.len() == 3 && parts[0] == "skills" && parts[2] == "skill.md"
}

fn read_skill_files(bytes: &[u8]) -> Result<Vec<GithubSkillFile>, String> {
    let mut archive = zip::ZipArchive::new(Cursor::new(bytes))
        .map_err(|error| format!("The repository archive could not be read: {error}"))?;
    let mut files = Vec::new();
    for index in 0..archive.len() {
        if files.len() >= MAX_SKILL_FILES {
            break;
        }
        let mut file = archive.by_index(index).map_err(|error| error.to_string())?;
        if file.is_dir() {
            continue;
        }
        let name = file.name().to_string();
        let Some((_, relative)) = name.split_once('/') else {
            continue;
        };
        if !is_skill_path(relative) {
            continue;
        }
        if file.size() as usize > MAX_SKILL_BYTES {
            continue;
        }
        let mut text = String::new();
        file.read_to_string(&mut text)
            .map_err(|error| error.to_string())?;
        files.push(GithubSkillFile {
            path: relative.to_string(),
            text,
        });
    }
    Ok(files)
}

/// Mengunduh file SKILL.md repository GitHub tanpa mengekstrak atau menjalankan isi repo.
#[tauri::command]
pub async fn download_github_skill_files(repo: String) -> Result<Vec<GithubSkillFile>, String> {
    let slug = repo_slug(&repo)?;
    let client = client()?;
    let mut branches = Vec::new();
    if let Some(branch) = default_branch(&client, &slug).await {
        branches.push(branch);
    }
    for fallback in ["main", "master"] {
        if !branches.iter().any(|branch| branch == fallback) {
            branches.push(fallback.to_string());
        }
    }
    let mut last_error = "The repository archive could not be downloaded".to_string();
    for branch in branches {
        match download_zip(&client, &slug, &branch).await {
            Ok(bytes) => {
                let files = read_skill_files(&bytes)?;
                if !files.is_empty() {
                    return Ok(files);
                }
                last_error = "No SKILL.md files were found in that repository".into();
            }
            Err(error) => last_error = error,
        }
    }
    Err(last_error)
}
