//! Thin client for the UniRGB.Fans service (fans/UniRGB.Fans): line-delimited
//! JSON over 127.0.0.1:6744. The service owns all hardware access and the
//! control loop, so fan curves keep running while the UI is closed; this side
//! only forwards requests and passes the JSON through to the UI.

use std::io::{BufRead, BufReader, Write};
use std::net::{SocketAddr, TcpStream};
use std::time::Duration;

use serde_json::{json, Value};

const ADDR: &str = "127.0.0.1:6744";

fn request(body: Value) -> Result<Value, String> {
    let addr: SocketAddr = ADDR.parse().map_err(|e| format!("{e}"))?;
    let stream = TcpStream::connect_timeout(&addr, Duration::from_millis(800))
        .map_err(|_| "Служба вентиляторов не запущена".to_string())?;
    stream.set_read_timeout(Some(Duration::from_secs(15))).ok();
    stream.set_write_timeout(Some(Duration::from_secs(5))).ok();
    let mut writer = stream.try_clone().map_err(|e| e.to_string())?;
    let mut line = serde_json::to_string(&body).map_err(|e| e.to_string())?;
    line.push('\n');
    writer.write_all(line.as_bytes()).map_err(|e| format!("Служба вентиляторов: {e}"))?;
    let mut reply = String::new();
    BufReader::new(stream)
        .read_line(&mut reply)
        .map_err(|e| format!("Служба вентиляторов не ответила: {e}"))?;
    let v: Value = serde_json::from_str(reply.trim()).map_err(|e| format!("Некорректный ответ службы: {e}"))?;
    if v["ok"].as_bool() == Some(true) {
        Ok(v["data"].clone())
    } else {
        Err(v["error"].as_str().unwrap_or("ошибка службы вентиляторов").to_string())
    }
}

async fn run(body: Value) -> Result<Value, String> {
    tauri::async_runtime::spawn_blocking(move || request(body))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn fans_state() -> Result<Value, String> {
    run(json!({ "cmd": "state" })).await
}

#[tauri::command]
pub async fn fans_set_config(config: Value) -> Result<Value, String> {
    run(json!({ "cmd": "setConfig", "config": config })).await
}

#[tauri::command]
pub async fn fans_reset_all() -> Result<Value, String> {
    run(json!({ "cmd": "resetAll" })).await
}

#[tauri::command]
pub async fn fans_rescan() -> Result<Value, String> {
    run(json!({ "cmd": "rescan" })).await
}
