use std::{
    io::Write,
    process::{Command, Stdio},
};

pub fn read() -> Result<Option<Vec<u8>>, String> {
    let output = Command::new("secret-tool")
        .args(["lookup", "service", "gemini", "username", "antigravity"])
        .output()
        .map_err(|e| format!("读取系统密钥环失败（需要 secret-tool）: {e}"))?;
    if output.status.success() {
        Ok(Some(output.stdout))
    } else if output.stderr.is_empty() {
        Ok(None)
    } else {
        Err("无法读取 Antigravity 系统密钥环".into())
    }
}

pub fn write(bytes: &[u8]) -> Result<(), String> {
    let mut process = Command::new("secret-tool")
        .args([
            "store",
            "--label=Antigravity",
            "service",
            "gemini",
            "username",
            "antigravity",
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("保存系统密钥环失败（需要 secret-tool）: {e}"))?;
    process
        .stdin
        .take()
        .ok_or("无法写入系统密钥环")?
        .write_all(bytes)
        .map_err(|e| e.to_string())?;
    if !process
        .wait_with_output()
        .map_err(|e| e.to_string())?
        .status
        .success()
    {
        return Err("保存 Antigravity 系统密钥环失败".into());
    }
    Ok(())
}

pub fn delete() -> Result<(), String> {
    let output = Command::new("secret-tool")
        .args(["clear", "service", "gemini", "username", "antigravity"])
        .output()
        .map_err(|e| e.to_string())?;
    if !output.status.success() && !output.stderr.is_empty() {
        return Err("无法清除 Antigravity 系统密钥环".into());
    }
    Ok(())
}
