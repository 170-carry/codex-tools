use base64::{engine::general_purpose::STANDARD, Engine};
use std::{
    io::Write,
    process::{Command, Stdio},
};

pub fn read() -> Result<Option<Vec<u8>>, String> {
    let output = Command::new("/usr/bin/security")
        .args([
            "find-generic-password",
            "-s",
            "gemini",
            "-a",
            "antigravity",
            "-w",
        ])
        .output()
        .map_err(|e| e.to_string())?;
    match output.status.code() {
        Some(0) => {
            let text = String::from_utf8(output.stdout).map_err(|e| e.to_string())?;
            let bytes = match text.trim().strip_prefix("go-keyring-base64:") {
                Some(encoded) => STANDARD.decode(encoded).map_err(|e| e.to_string())?,
                None => text.trim().as_bytes().to_vec(),
            };
            Ok(Some(bytes))
        }
        Some(44) => Ok(None),
        _ => Err("无法读取 Antigravity 钥匙串，请在系统提示中允许访问".into()),
    }
}

pub fn delete() -> Result<(), String> {
    let deleted = Command::new("/usr/bin/security")
        .args([
            "delete-generic-password",
            "-s",
            "gemini",
            "-a",
            "antigravity",
        ])
        .output()
        .map_err(|e| e.to_string())?;
    if !deleted.status.success() && deleted.status.code() != Some(44) {
        return Err("无法更新 Antigravity 钥匙串".into());
    }
    Ok(())
}

pub fn write(bytes: &[u8]) -> Result<(), String> {
    // go-keyring items must keep the apple-tool partition used by Antigravity.
    delete()?;
    let value = format!("go-keyring-base64:{}", STANDARD.encode(bytes));
    let mut process = Command::new("/usr/bin/security")
        .arg("-i")
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| e.to_string())?;
    process
        .stdin
        .take()
        .ok_or("无法写入钥匙串")?
        .write_all(
            format!("add-generic-password -s gemini -a antigravity -w {value} -A\n").as_bytes(),
        )
        .map_err(|e| e.to_string())?;
    let output = process.wait_with_output().map_err(|e| e.to_string())?;
    if !output.status.success() {
        return Err("保存 Antigravity 钥匙串失败".into());
    }
    let actual = read()?.ok_or("保存 Antigravity 钥匙串失败")?;
    let stored = super::super::credentials::decode(&actual)?;
    let expected = super::super::credentials::decode(bytes)?;
    if stored.token.refresh_token != expected.token.refresh_token
        || stored.token.access_token != expected.token.access_token
    {
        return Err("Antigravity 钥匙串写入校验失败".into());
    }
    Ok(())
}
