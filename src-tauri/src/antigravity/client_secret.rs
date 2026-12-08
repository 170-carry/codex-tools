use memchr::memmem;
use std::{fs::File, io::Read, path::Path, sync::Mutex};
use tokio::sync::OnceCell;

const PREFIX: &[u8] = b"GOCSPX-";
const LEN: usize = PREFIX.len() + 28;

static FOUND: OnceCell<Vec<String>> = OnceCell::const_new();
static CONFIRMED: Mutex<Option<String>> = Mutex::new(None);

// Google OAuth client secret is read from the user's installed Antigravity, never shipped with Codex Tools.
pub async fn candidates() -> Result<Vec<String>, String> {
    let found = FOUND
        .get_or_try_init(|| async {
            tokio::task::spawn_blocking(discover)
                .await
                .map_err(|e| e.to_string())?
        })
        .await?;
    Ok(match CONFIRMED.lock().unwrap().clone() {
        Some(secret) => vec![secret],
        None => found.clone(),
    })
}

pub fn confirm(secret: &str) {
    *CONFIRMED.lock().unwrap() = Some(secret.to_string());
}

fn discover() -> Result<Vec<String>, String> {
    let executable = super::desktop::installed_executable()?;
    let executable = executable.canonicalize().unwrap_or(executable);
    let root = executable.parent().ok_or("无效路径")?;
    let found = ["../Resources/bin", "resources/bin"]
        .iter()
        .filter_map(|dir| std::fs::read_dir(root.join(dir)).ok())
        .flatten()
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| {
            path.file_name()
                .is_some_and(|name| name.to_string_lossy().starts_with("language_server"))
        })
        .map(|path| scan(&path))
        .collect::<Result<Vec<_>, _>>()?
        .concat();
    if found.is_empty() {
        return Err("未在 Antigravity 中找到登录配置，请更新 Antigravity 后重试".into());
    }
    Ok(found)
}

fn scan(path: &Path) -> Result<Vec<String>, String> {
    let mut file = File::open(path).map_err(|e| format!("读取 {}: {e}", path.display()))?;
    let finder = memmem::Finder::new(PREFIX);
    let mut buffer = vec![0; 8 << 20];
    let mut carry = 0;
    let mut found = Vec::new();
    loop {
        let read = file
            .read(&mut buffer[carry..])
            .map_err(|e| format!("读取 {}: {e}", path.display()))?;
        let len = carry + read;
        for start in finder.find_iter(&buffer[..len]) {
            if start + LEN > len {
                continue;
            }
            let bytes = &buffer[start..start + LEN];
            if bytes[PREFIX.len()..]
                .iter()
                .all(|b| b.is_ascii_alphanumeric() || *b == b'-' || *b == b'_')
            {
                let secret = String::from_utf8_lossy(bytes).into_owned();
                if !found.contains(&secret) {
                    found.push(secret);
                }
            }
        }
        if read == 0 {
            return Ok(found);
        }
        carry = (LEN - 1).min(len);
        buffer.copy_within(len - carry..len, 0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn scan_finds_secrets_across_chunk_boundaries() {
        let dir = std::env::temp_dir().join(format!("agy-secret-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("language_server");
        let first = format!("GOCSPX-{}", "A".repeat(28));
        let second = format!("GOCSPX-{}", "B".repeat(28));
        let mut bytes = vec![b'x'; (8 << 20) - 10];
        bytes.extend_from_slice(format!("{first}zzGOCSPX-short {second}").as_bytes());
        std::fs::write(&path, bytes).unwrap();
        assert_eq!(scan(&path).unwrap(), [first, second]);
        std::fs::remove_dir_all(dir).unwrap();
    }
}
