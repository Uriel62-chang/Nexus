use base64::{Engine as _, engine::general_purpose::STANDARD};
use serde_json::Value;
use std::{fs, io::Write, path::{Path,PathBuf}};

fn valid_component(s:&str)->bool {
 !s.is_empty() && s != "." && s != ".." && !s.ends_with([' ','.']) && !s.chars().any(|c|c.is_control() || "\\/:*?\"<>|".contains(c)) && !matches!(s.split('.').next().unwrap_or("").to_ascii_uppercase().as_str(),"CON"|"PRN"|"AUX"|"NUL"|"COM1"|"COM2"|"COM3"|"COM4"|"COM5"|"COM6"|"COM7"|"COM8"|"COM9"|"LPT1"|"LPT2"|"LPT3"|"LPT4"|"LPT5"|"LPT6"|"LPT7"|"LPT8"|"LPT9")
}
fn write_tree(parent:&Path,name:&str,entries:&[Value])->Result<PathBuf,String>{
 if !valid_component(name){return Err("导出目录名称无效".into())}
 let parent=fs::canonicalize(parent).map_err(|e|format!("无法访问导出位置：{e}"))?;if !parent.is_dir(){return Err("导出位置不是目录".into())}
 let final_path=parent.join(name);if final_path.exists(){return Err("目标目录已存在，请选择其他位置或重命名现有目录；没有覆盖任何文件".into())}
 let stage=parent.join(format!(".nexus-export-{}",uuid::Uuid::new_v4()));fs::create_dir(&stage).map_err(|e|e.to_string())?;
 let result=(||{for entry in entries {let parts=entry["path"].as_array().ok_or("导出路径无效")?;if parts.is_empty()||parts.len()>256{return Err("导出路径无效或过深".into())}let mut path=stage.clone();for part in parts{let s=part.as_str().ok_or("导出路径无效")?;if !valid_component(s){return Err("导出路径名称无效".into())}path.push(s)}
 if let Some(content)=entry.get("content").and_then(Value::as_str){let dir=path.parent().ok_or("导出路径无效")?;fs::create_dir_all(dir).map_err(|e|e.to_string())?;let data=if entry["base64"].as_bool()==Some(true){STANDARD.decode(content).map_err(|e|format!("附件解码失败：{e}"))?}else{content.as_bytes().to_vec()};let mut file=fs::OpenOptions::new().write(true).create_new(true).open(&path).map_err(|e|format!("无法写入导出文件：{e}"))?;file.write_all(&data).map_err(|e|e.to_string())?;}else{fs::create_dir_all(&path).map_err(|e|e.to_string())?;}}
 fs::rename(&stage,&final_path).map_err(|e|format!("无法完成导出（目标可能已存在）：{e}"))?;Ok(final_path.clone())})();if result.is_err(){let _=fs::remove_dir_all(&stage);}result
}
#[tauri::command]
pub async fn export_tree(app:tauri::AppHandle,name:String,entries:Vec<Value>,english:bool)->Result<Option<String>,String>{
 use tauri::Manager;
 let owner=app.get_webview_window("main").and_then(|w|w.hwnd().ok()).map(|h|h.0 as isize).unwrap_or(0);
 tauri::async_runtime::spawn_blocking(move||{let selected=std::thread::spawn(move||crate::storage_move::choose_export_folder(owner,english)).join().map_err(|_|"目录选择线程异常")??;let Some(selected)=selected else{return Ok(None)};let parent=crate::isolation::confine_write_target(Path::new(&selected),"tree export directory")?;write_tree(&parent,&name,&entries).map(|p|Some(p.to_string_lossy().into_owned()))}).await.map_err(|e|e.to_string())?
}
#[cfg(test)] mod tests {use super::*;use serde_json::json;#[test]fn safe_staged_export_never_overwrites(){let p=std::env::temp_dir().join(format!("nexus-export-test-{}",uuid::Uuid::new_v4()));fs::create_dir(&p).unwrap();let entries=vec![json!({"path":["doc.md"],"content":"hello"}),json!({"path":["doc","child.md"],"content":"child"})];let out=write_tree(&p,"root",&entries).unwrap();assert_eq!(fs::read_to_string(out.join("doc/child.md")).unwrap(),"child");assert!(write_tree(&p,"root",&entries).is_err());assert!(write_tree(&p,"other",&[json!({"path":["..","escape"],"content":"bad"})]).is_err());assert!(!p.join("escape").exists());fs::remove_dir_all(p).unwrap();}}
