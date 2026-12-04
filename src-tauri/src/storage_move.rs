use super::{database_location, open_database, record_last_location, STORAGE_LOCK};
#[cfg(test)]
use super::{all_docs, all_literature, ensure_relation_repair_marker, ensure_workspace_generation, repair_document_relations, validate_documents, validate_literature, write_doc, write_repair_report};
use rusqlite::{Connection, TransactionBehavior, params};
use serde_json::json;
use std::{ffi::OsStr, io::{Read,Write}, os::windows::{ffi::OsStrExt,fs::OpenOptionsExt,io::AsRawHandle}, path::{Path,PathBuf}, time::Duration};
use sha2::{Digest,Sha256};
use tauri::Manager;
use windows_sys::Win32::Storage::FileSystem::{MoveFileW,MoveFileExW,MOVEFILE_REPLACE_EXISTING,MOVEFILE_WRITE_THROUGH};

fn wide(path:&OsStr)->Vec<u16>{path.encode_wide().chain(std::iter::once(0)).collect()}
pub(crate) fn move_snapshot_new(from:&Path,to:&Path)->Result<(),String>{
 let (to,guard)=crate::isolation::guard_write_target(to,"snapshot destination")?;
 let from=crate::isolation::confine_file(from,"snapshot source")?;
 if unsafe{MoveFileW(wide(from.as_os_str()).as_ptr(),wide(to.as_os_str()).as_ptr())}==0{return Err(format!("无法创建目标数据库 {}：{}",to.display(),std::io::Error::last_os_error()))}
 drop(guard);Ok(())
}
pub(crate) fn replace_config(from:&Path,to:&Path)->Result<(),String>{
 let (to,guard)=crate::isolation::guard_write_target(to,"configuration target")?;
 let from=crate::isolation::confine_file(from,"configuration temporary file")?;
 if unsafe{MoveFileExW(wide(from.as_os_str()).as_ptr(),wide(to.as_os_str()).as_ptr(),MOVEFILE_REPLACE_EXISTING|MOVEFILE_WRITE_THROUGH)}==0{return Err(format!("无法更新数据位置配置：{}",std::io::Error::last_os_error()))}
 drop(guard);Ok(())
}
struct TempFile(PathBuf);
impl Drop for TempFile{fn drop(&mut self){let _=std::fs::remove_file(&self.0);}}
fn reserve(dir:&Path,kind:&str)->Result<(TempFile,std::fs::File),String>{
 let dir=crate::isolation::confine_directory(dir,"temporary file directory")?;
 let path=crate::isolation::confine_write_target(&dir.join(format!(".nexus-{kind}-{}",uuid::Uuid::new_v4())),"temporary file")?;
 let file=std::fs::OpenOptions::new().write(true).create_new(true).open(&path).map_err(|e|format!("无法在 {} 创建临时文件：{e}",dir.display()))?;Ok((TempFile(path),file))
}
pub(crate) fn atomic_export(path:&Path,content:&str)->Result<(),String>{
 let path=crate::isolation::confine_write_target(path,"export target")?;
 let dir=path.parent().filter(|p|!p.as_os_str().is_empty()).ok_or("保存目录无效")?;
 let (temp,mut file)=reserve(dir,"export")?;
 file.write_all(content.as_bytes()).and_then(|_|file.sync_all()).map_err(|e|format!("写入备份失败：{e}"))?;drop(file);
 let saved=std::fs::read(&temp.0).map_err(|e|format!("校验备份失败：{e}"))?;
 if saved!=content.as_bytes(){return Err("备份校验失败，原文件未改变".into())}
 replace_config(&temp.0,&path).map_err(|e|format!("保存文件失败：{e}"))?;Ok(())
}
fn verify_database(conn:&Connection)->Result<(),String>{let result:String=conn.query_row("PRAGMA quick_check",[],|r|r.get(0)).map_err(|e|format!("数据库校验失败：{e}"))?;if result!="ok"{return Err(format!("数据库完整性检查失败：{result}"))}Ok(())}
fn verify_history(conn:&Connection,version:i64)->Result<u64,String>{if version<4{let unexpected:bool=conn.query_row("SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type='table' AND name='document_versions')",[],|r|r.get(0)).map_err(|e|e.to_string())?;if unexpected{return Err("数据库版本与历史版本表不一致".into())}return Ok(0)}crate::history::verify_schema(conn)?;crate::history::validate_contents(conn)}
pub(crate) fn config_target(app_dir:&Path,exe_dir:&Path)->Result<PathBuf,String>{
 let portable=exe_dir.join("storage-location.json");
 match portable.try_exists(){Ok(true)=>return crate::isolation::confine_write_target(&portable,"portable storage-location config"),Err(e)=>return Err(format!("无法检查数据位置配置：{e}")),_=>{}}
 let app_dir=crate::isolation::ensure_dir_all(app_dir,"application data for storage-location config")?;
 Ok(app_dir.join("storage-location.json"))
}
fn migrate(source:&Path,config:&Path,destination_dir:&Path)->Result<PathBuf,String>{migrate_with_hook(source,config,destination_dir,||Ok(()))}
fn migrate_with_hook(source:&Path,config:&Path,destination_dir:&Path,on_snapshot:impl FnOnce()->Result<(),String>)->Result<PathBuf,String>{
 if !destination_dir.is_absolute() || !destination_dir.is_dir(){return Err("请选择有效的绝对目录".into())}
 let destination_dir=crate::isolation::confine_directory(destination_dir,"migration destination directory")?;
 let source=crate::isolation::confine_file(source,"migration source database")?;
 let destination=crate::isolation::confine_write_target(&destination_dir.join("nexus.sqlite3"),"migration destination database")?;
 let source_real=std::fs::canonicalize(&source).map_err(|e|format!("无法访问原数据库：{e}"))?;
 if destination.try_exists().map_err(|e|e.to_string())? {let dest_real=std::fs::canonicalize(&destination).map_err(|e|e.to_string())?;if dest_real==source_real{return Ok(source.to_path_buf())}return Err("目标目录已存在 nexus.sqlite3，请选择其他目录；现有文件未被覆盖。".into())}
 let config=crate::isolation::confine_write_target(config,"migration storage-location config")?;
 let config_dir=config.parent().ok_or("数据位置配置目录无效")?;
 let (config_temp,mut config_file)=reserve(config_dir,"storage-config")?;
 let content=serde_json::to_vec(&json!({"databasePath":destination.to_str().ok_or("目标路径包含无效字符")?})).map_err(|e|e.to_string())?;
 config_file.write_all(&content).and_then(|_|config_file.sync_all()).map_err(|e|format!("无法写入数据位置配置：{e}"))?;drop(config_file);
 let (snapshot_temp,snapshot_file)=reserve(&destination_dir,"storage-copy")?;drop(snapshot_file);
 let mut original=open_database(&source,true)?;original.busy_timeout(Duration::from_secs(5)).map_err(|e|e.to_string())?;verify_database(&original)?;
 let version_before:i64=original.pragma_query_value(None,"data_version",|r|r.get(0)).map_err(|e|e.to_string())?;
 original.execute("VACUUM INTO ?1",params![snapshot_temp.0.to_str().ok_or("目标路径包含无效字符")?]).map_err(|e|format!("复制数据库失败：{e}"))?;
 on_snapshot()?;
 let source_guard=original.transaction_with_behavior(TransactionBehavior::Immediate).map_err(|e|format!("无法锁定原数据库：{e}"))?;
 let version_after:i64=source_guard.pragma_query_value(None,"data_version",|r|r.get(0)).map_err(|e|e.to_string())?;
 if version_before!=version_after{return Err("复制期间原数据库发生变化，请重试；原数据未更改。".into())}
 let copy=Connection::open_with_flags(&snapshot_temp.0,rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY).map_err(|e|format!("无法验证数据库副本：{e}"))?;verify_database(&copy)?;
 let old_version:i64=source_guard.pragma_query_value(None,"user_version",|r|r.get(0)).map_err(|e|e.to_string())?;
 let new_version:i64=copy.pragma_query_value(None,"user_version",|r|r.get(0)).map_err(|e|e.to_string())?;
 if old_version!=new_version{return Err("数据库副本版本不一致，已取消切换。".into())}
 let source_history=verify_history(&source_guard,old_version)?;let copy_history=verify_history(&copy,new_version)?;if source_history!=copy_history{return Err("数据库副本历史版本数量不一致，已取消切换。".into())}
 for table in ["documents","literature","settings"] {let sql=format!("SELECT count(*) FROM {table}");let a:i64=source_guard.query_row(&sql,[],|r|r.get(0)).map_err(|e|e.to_string())?;let b:i64=copy.query_row(&sql,[],|r|r.get(0)).map_err(|e|e.to_string())?;if a!=b{return Err("数据库副本记录数量不一致，已取消切换。".into())}}
 drop(copy);std::fs::OpenOptions::new().write(true).open(&snapshot_temp.0).and_then(|f|f.sync_all()).map_err(|e|format!("无法保存数据库副本：{e}"))?;
 move_snapshot_new(&snapshot_temp.0,&destination)?;
 if let Err(e)=replace_config(&config_temp.0,&config){return Err(format!("{e}。新副本保留于 {}，原数据位置未变。",destination.display()))}
 drop(source_guard);Ok(destination)
}
// Deletion is permitted only for the source of the most recent successful migration.
static PENDING_DELETE:std::sync::Mutex<Option<(PathBuf,PathBuf)>>=std::sync::Mutex::new(None);
fn hash_file(mut file:impl Read)->Result<Vec<u8>,String>{let mut digest=Sha256::new();let mut buf=[0u8;65536];loop{let n=file.read(&mut buf).map_err(|e|e.to_string())?;if n==0{break}digest.update(&buf[..n]);}Ok(digest.finalize().to_vec())}
fn has_sidecars(path:&Path)->Result<bool,String>{for suffix in ["-wal","-journal"]{let mut name=path.as_os_str().to_os_string();name.push(suffix);if PathBuf::from(name).try_exists().map_err(|e|e.to_string())?{return Ok(true)}}Ok(false)}
fn delete_old_database(source:&Path,destination:&Path,current:&Path)->Result<(),String>{
 use windows_sys::Win32::{Foundation::GENERIC_READ,Storage::FileSystem::{DELETE,SetFileInformationByHandle,FILE_DISPOSITION_INFO,FileDispositionInfo}};
 let source=crate::isolation::confine_file(source,"migration original database")?;
 let destination=crate::isolation::confine_file(destination,"migration destination database")?;
 let current=crate::isolation::confine_file(current,"current database")?;
 if std::fs::canonicalize(&destination).map_err(|e|e.to_string())?!=std::fs::canonicalize(&current).map_err(|e|e.to_string())? || std::fs::canonicalize(&source).map_err(|e|e.to_string())?==std::fs::canonicalize(&current).map_err(|e|e.to_string())?{return Err("当前数据库已改变，原文件未删除".into())}
 let conn=open_database(&source,true)?;conn.busy_timeout(Duration::from_secs(2)).map_err(|e|e.to_string())?;
 conn.execute("ATTACH DATABASE ?1 AS migrated",[destination.to_str().ok_or("路径无效")?]).map_err(|e|e.to_string())?;
 conn.execute_batch("BEGIN IMMEDIATE").map_err(|e|format!("原数据库正在使用，未删除：{e}"))?;
 verify_database(&conn)?;let check:String=conn.query_row("PRAGMA migrated.quick_check",[],|r|r.get(0)).map_err(|e|e.to_string())?;if check!="ok"{return Err("新数据库完整性检查失败，原文件未删除".into())}
 let schema=|db:&str|->Result<Vec<(String,String,String)>,String>{let mut stmt=conn.prepare(&format!("SELECT type,name,coalesce(sql,'') FROM {db}.sqlite_master WHERE name NOT LIKE 'sqlite_%' ORDER BY type,name")).map_err(|e|e.to_string())?;let rows=stmt.query_map([],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?))).map_err(|e|e.to_string())?;rows.collect::<Result<Vec<_>,_>>().map_err(|e|e.to_string())};
 let items=schema("main")?;if items!=schema("migrated")?{return Err("原数据库与新数据库的结构不同，原文件未删除".into())}
 for (_,name,_) in items.iter().filter(|(kind,_,_)|kind=="table") {let name=name.replace('"',"\"\"");let sql=format!("SELECT EXISTS(SELECT * FROM (SELECT * FROM main.\"{name}\" EXCEPT SELECT * FROM migrated.\"{name}\")) OR EXISTS(SELECT * FROM (SELECT * FROM migrated.\"{name}\" EXCEPT SELECT * FROM main.\"{name}\"))");let differs:bool=conn.query_row(&sql,[],|r|r.get(0)).map_err(|e|e.to_string())?;if differs{return Err("原数据库或新数据库已发生变化，原文件未删除".into())}}
 if has_sidecars(&source)?{return Err("原数据库存在日志文件，请关闭其他访问程序后手动检查并删除原文件".into())}
 let before=hash_file(std::fs::File::open(&source).map_err(|e|e.to_string())?)?;drop(conn);
 // A Windows exclusive handle prevents another process opening or replacing the file
 // between the final fingerprint check and the delete disposition.
 let mut file=std::fs::OpenOptions::new().read(true).access_mode(GENERIC_READ|DELETE).share_mode(0).open(&source).map_err(|e|format!("无法独占原数据库，原文件未删除：{e}"))?;
 if has_sidecars(&source)? || hash_file(&mut file)?!=before{return Err("原数据库发生变化，原文件未删除".into())}
 let info=FILE_DISPOSITION_INFO{DeleteFile:true};let ok=unsafe{SetFileInformationByHandle(file.as_raw_handle() as _,FileDispositionInfo,(&info as *const FILE_DISPOSITION_INFO).cast(),std::mem::size_of::<FILE_DISPOSITION_INFO>() as u32)};
 if ok==0{return Err(format!("无法删除原数据库：{}",std::io::Error::last_os_error()))}drop(file);Ok(())
}
#[tauri::command]
pub async fn finish_data_migration(app:tauri::AppHandle,delete_original:bool)->Result<(),String>{
 tauri::async_runtime::spawn_blocking(move||{let _guard=STORAGE_LOCK.lock().map_err(|_|"数据库操作锁不可用")?;let pending=PENDING_DELETE.lock().map_err(|_|"迁移状态不可用")?.take();if !delete_original{return Ok(())}let (source,destination)=pending.ok_or("没有可删除的迁移原文件")?;let (app_dir,exe_dir)=app_dirs(&app)?;let (current,_)=database_location(&app_dir,&exe_dir)?;delete_old_database(&source,&destination,&current)}).await.map_err(|e|e.to_string())?
}
#[cfg(test)]
pub(crate) fn migrate_for_test(source:&Path,config:&Path,destination_dir:&Path)->Result<PathBuf,String>{migrate(source,config,destination_dir)}
#[cfg(test)]
fn connect_existing(config:&Path,path:&Path)->Result<PathBuf,String>{
 if !path.is_absolute() || !path.is_file(){return Err("请选择有效的数据库文件".into())}
 let mut conn=Connection::open_with_flags(&path,rusqlite::OpenFlags::SQLITE_OPEN_READ_WRITE).map_err(|e|format!("无法读写所选数据库：{e}"))?;
 if conn.is_readonly("main").map_err(|e|e.to_string())?{return Err("所选数据库不可写，未切换工作区".into())}
 verify_database(&conn)?;
 let version:i64=conn.pragma_query_value(None,"user_version",|r|r.get(0)).map_err(|e|e.to_string())?;
 if !(1..=4).contains(&version){return Err("不支持的数据库版本".into())}
 if version==4{verify_history(&conn,version)?;}
 for sql in ["SELECT id,data FROM documents LIMIT 0","SELECT id,data FROM literature LIMIT 0","SELECT key,value FROM settings LIMIT 0"] {conn.prepare(sql).map_err(|e|format!("数据库结构无效：{e}"))?;}
 let tx=conn.transaction_with_behavior(TransactionBehavior::Immediate).map_err(|e|format!("所选数据库无法写入，未切换工作区：{e}"))?;
 let mut docs=all_docs(&tx)?;let repairs=repair_document_relations(&mut docs);if !repairs.is_empty(){for doc in &docs{write_doc(&tx,doc,false)?}write_repair_report(&tx,&repairs)?;}
 let literature=all_literature(&tx)?;validate_documents(&docs)?;validate_literature(&literature,&docs)?;ensure_relation_repair_marker(&tx)?;ensure_workspace_generation(&tx)?;
 if version<4{crate::history::create_schema_checked(&tx)?;tx.pragma_update(None,"user_version",4).map_err(|e|e.to_string())?}else{verify_history(&tx,version)?;}
 tx.commit().map_err(|e|format!("所选数据库无法写入，未切换工作区：{e}"))?;
 let (temp,mut file)=reserve(config.parent().ok_or("数据位置配置目录无效")?,"storage-config")?;
 let content=serde_json::to_vec(&json!({"databasePath":path.to_str().ok_or("目标路径包含无效字符")?})).map_err(|e|e.to_string())?;
 file.write_all(&content).and_then(|_|file.sync_all()).map_err(|e|format!("无法写入数据位置配置：{e}"))?;drop(file);
 replace_config(&temp.0,config)?;Ok(path.to_path_buf())
}
pub(crate) fn app_dirs(app:&tauri::AppHandle)->Result<(PathBuf,PathBuf),String>{let app_dir=crate::isolation::app_data_dir(app)?;let exe_dir=crate::isolation::exe_dir(app)?;Ok((app_dir,exe_dir))}

pub(crate) fn choose_file(owner:isize,english:bool)->Result<Option<String>,String>{
 use windows_sys::Win32::UI::Controls::Dialogs::{GetOpenFileNameW,CommDlgExtendedError,OPENFILENAMEW,OFN_FILEMUSTEXIST,OFN_PATHMUSTEXIST,OFN_NOCHANGEDIR};
 let mut filename=vec![0u16;32768];
 let title:Vec<u16>=if english{"Choose a Nexus database"}else{"选择 Nexus 数据库文件"}.encode_utf16().chain(std::iter::once(0)).collect();
 let filter:Vec<u16>=if english{"Nexus snapshots / SQLite\0*.nexus;*.sqlite;*.sqlite3;*.db\0All files\0*.*\0\0"}else{"Nexus 快照 / SQLite\0*.nexus;*.sqlite;*.sqlite3;*.db\0所有文件\0*.*\0\0"}.encode_utf16().collect();
 let initial:Vec<u16>=crate::isolation::dialog_start_dir().map(|path|path.as_os_str().encode_wide().chain(std::iter::once(0)).collect()).unwrap_or_default();
 let mut dialog=OPENFILENAMEW::default();dialog.lStructSize=std::mem::size_of::<OPENFILENAMEW>() as u32;dialog.hwndOwner=owner as _;dialog.lpstrFile=filename.as_mut_ptr();dialog.nMaxFile=filename.len() as u32;dialog.lpstrTitle=title.as_ptr();dialog.lpstrFilter=filter.as_ptr();if !initial.is_empty(){dialog.lpstrInitialDir=initial.as_ptr();}dialog.Flags=OFN_FILEMUSTEXIST|OFN_PATHMUSTEXIST|OFN_NOCHANGEDIR;
 if unsafe{GetOpenFileNameW(&mut dialog)}==0 {let error=unsafe{CommDlgExtendedError()};if error==0{return Ok(None)}return Err(format!("文件选择对话框错误：{error}"))}
 let len=filename.iter().position(|&c|c==0).ok_or("文件路径过长")?;String::from_utf16(&filename[..len]).map(Some).map_err(|e|e.to_string())
}
#[tauri::command]
pub async fn choose_data_directory(app:tauri::AppHandle,english:bool)->Result<Option<String>,String>{
 let owner=app.get_webview_window("main").and_then(|window|window.hwnd().ok()).map(|h|h.0 as isize).unwrap_or(0);
 tauri::async_runtime::spawn_blocking(move||std::thread::spawn(move||choose_folder(owner,english)).join().map_err(|_|"目录选择线程异常".to_string())?).await.map_err(|e|e.to_string())?
}
pub(crate) fn choose_folder(owner:isize,english:bool)->Result<Option<String>,String>{ choose_folder_with_purpose(owner,english,false) }
pub(crate) fn choose_export_folder(owner:isize,english:bool)->Result<Option<String>,String>{ choose_folder_with_purpose(owner,english,true) }
fn choose_folder_with_purpose(owner:isize,english:bool,export:bool)->Result<Option<String>,String>{
 use windows_sys::Win32::{System::Com::{CoInitializeEx,CoTaskMemFree,CoUninitialize,COINIT_APARTMENTTHREADED},UI::Shell::{BROWSEINFOW,SHBrowseForFolderW,SHGetPathFromIDListEx,BIF_RETURNONLYFSDIRS,BIF_NEWDIALOGSTYLE,BIF_EDITBOX}};
 let status=unsafe{CoInitializeEx(std::ptr::null(),COINIT_APARTMENTTHREADED as u32)};if status<0{return Err(format!("无法初始化目录选择器：{status:#x}"))}
 struct ComGuard;impl Drop for ComGuard{fn drop(&mut self){unsafe{CoUninitialize()}}}let _guard=ComGuard;
 let title:Vec<u16>=if export {if english {"Choose where to export"} else {"选择导出位置"}} else if english {"Choose a folder for Nexus data"} else {"选择 Nexus 数据存储目录"}.encode_utf16().chain(std::iter::once(0)).collect();
 let mut info=BROWSEINFOW::default();info.hwndOwner=owner as _;info.lpszTitle=title.as_ptr();info.ulFlags=BIF_RETURNONLYFSDIRS|BIF_NEWDIALOGSTYLE|BIF_EDITBOX;
 let pidl=unsafe{SHBrowseForFolderW(&info)};if pidl.is_null(){return Ok(None)}let mut buffer=vec![0u16;32768];let ok=unsafe{SHGetPathFromIDListEx(pidl,buffer.as_mut_ptr(),buffer.len() as u32,0)};unsafe{CoTaskMemFree(pidl.cast())};if ok==0{return Err("无法读取所选目录".into())}let len=buffer.iter().position(|&c|c==0).ok_or("目录路径过长")?;String::from_utf16(&buffer[..len]).map(Some).map_err(|e|e.to_string())
}
#[tauri::command]
pub async fn move_data_directory(app:tauri::AppHandle,directory:String)->Result<String,String>{
 tauri::async_runtime::spawn_blocking(move||{
  let _guard=STORAGE_LOCK.lock().map_err(|_|"数据库操作锁不可用")?;*PENDING_DELETE.lock().map_err(|_|"迁移状态不可用")?=None;let (app_dir,exe_dir)=app_dirs(&app)?;let (source,_)=database_location(&app_dir,&exe_dir)?;let config=config_target(&app_dir,&exe_dir)?;let path=migrate(&source,&config,Path::new(&directory))?;if let Err(e)=record_last_location(&app_dir,&path){eprintln!("无法记录最近数据位置：{e}")}if std::fs::canonicalize(&source).map_err(|e|e.to_string())?!=std::fs::canonicalize(&path).map_err(|e|e.to_string())?{*PENDING_DELETE.lock().map_err(|_|"迁移状态不可用")?=Some((source,path.clone()));}Ok(path.to_string_lossy().into_owned())
 }).await.map_err(|e|e.to_string())?
}

#[cfg(test)]
mod tests{
 use super::*;
 use serde_json::Value;
 struct Fixture{root:PathBuf,source:PathBuf,config:PathBuf,destination:PathBuf}
 impl Fixture{fn new()->Self{let root=std::env::temp_dir().join(format!("nexus-move-test-{}",uuid::Uuid::new_v4()));let old=root.join("old");let dest=root.join("dest");std::fs::create_dir_all(&old).unwrap();std::fs::create_dir_all(&dest).unwrap();let source=old.join("nexus.sqlite3");let config=root.join("storage-location.json");let c=Connection::open(&source).unwrap();c.execute_batch("PRAGMA journal_mode=WAL; PRAGMA user_version=2; CREATE TABLE documents(id TEXT PRIMARY KEY,data TEXT NOT NULL); CREATE TABLE literature(id TEXT PRIMARY KEY,data TEXT NOT NULL); CREATE TABLE settings(key TEXT PRIMARY KEY,value TEXT NOT NULL); INSERT INTO documents VALUES('a','document data'); INSERT INTO literature VALUES('p','literature data'); INSERT INTO settings VALUES('theme','dark');").unwrap();drop(c);std::fs::write(&config,serde_json::to_vec(&json!({"databasePath":source})).unwrap()).unwrap();Self{root,source,config,destination:dest}}}
 impl Drop for Fixture{fn drop(&mut self){let _=std::fs::remove_dir_all(&self.root);}}
 fn v4_database(path:&Path)->String{
  let mut c=Connection::open(path).unwrap();c.execute_batch("CREATE TABLE documents(id TEXT PRIMARY KEY,data TEXT NOT NULL);CREATE TABLE literature(id TEXT PRIMARY KEY,data TEXT NOT NULL);CREATE TABLE settings(key TEXT PRIMARY KEY,value TEXT NOT NULL);INSERT INTO settings VALUES('initialized','1');INSERT INTO settings VALUES('literature_initialized','1');INSERT INTO settings VALUES('workspace.generation','3');PRAGMA user_version=4;").unwrap();crate::history::create_schema_checked(&c).unwrap();
  let id=uuid::Uuid::new_v4().to_string();let value=json!({"id":id,"kind":"document","parentId":null,"title":"历史文档","body":[{"type":"paragraph","content":"历史正文"}],"text":"历史正文","favorite":false,"order":0,"createdAt":"2026-01-01T00:00:00Z","updatedAt":"2026-01-01T00:00:00Z","deletedAt":null,"deletionBatch":null,"revision":1});crate::write_doc(&c,&value,true).unwrap();{let tx=c.transaction().unwrap();crate::history::record(&tx,&id,"manual",crate::history::Policy::default()).unwrap();tx.commit().unwrap()}drop(c);id
 }
 #[test] fn connect_existing_preserves_database_and_recovers_missing_source(){let f=Fixture::new();let target=f.destination.join("自定义名称.sqlite");std::fs::copy(&f.source,&target).unwrap();let c=Connection::open(&target).unwrap();c.execute("DELETE FROM documents",[]).unwrap();c.execute("DELETE FROM literature",[]).unwrap();c.execute("INSERT INTO settings VALUES('initialized','1')",[]).unwrap();c.execute("INSERT INTO settings VALUES('literature_initialized','1')",[]).unwrap();drop(c);std::fs::remove_file(&f.source).unwrap();assert_eq!(connect_existing(&f.config,&target).unwrap(),target);let c=Connection::open(&target).unwrap();assert_eq!(c.query_row("SELECT value FROM settings WHERE key='initialized'",[],|r|r.get::<_,String>(0)).unwrap(),"1");assert_eq!(c.query_row("SELECT count(*) FROM documents",[],|r|r.get::<_,i64>(0)).unwrap(),0);assert!(c.query_row("SELECT value FROM settings WHERE key='data.relationRepairVersion'",[],|r|r.get::<_,String>(0)).is_ok());drop(c);let config:serde_json::Value=serde_json::from_slice(&std::fs::read(&f.config).unwrap()).unwrap();assert_eq!(config["databasePath"],target.to_str().unwrap());}
 #[test] fn readonly_database_is_rejected_without_switching(){let f=Fixture::new();let target=f.destination.join("readonly.sqlite");std::fs::copy(&f.source,&target).unwrap();let c=Connection::open(&target).unwrap();c.execute("DELETE FROM documents",[]).unwrap();c.execute("DELETE FROM literature",[]).unwrap();c.execute("INSERT INTO settings VALUES('initialized','1')",[]).unwrap();c.execute("INSERT INTO settings VALUES('literature_initialized','1')",[]).unwrap();drop(c);let before=std::fs::read(&f.config).unwrap();let mut permissions=std::fs::metadata(&target).unwrap().permissions();permissions.set_readonly(true);std::fs::set_permissions(&target,permissions).unwrap();let result=connect_existing(&f.config,&target);let mut permissions=std::fs::metadata(&target).unwrap().permissions();permissions.set_readonly(false);std::fs::set_permissions(&target,permissions).unwrap();assert!(result.is_err());assert_eq!(std::fs::read(&f.config).unwrap(),before);}
 #[test] fn connect_invalid_database_does_not_switch(){let f=Fixture::new();let before=std::fs::read(&f.config).unwrap();let target=f.destination.join("nexus.sqlite3");assert!(connect_existing(&f.config,&target).is_err());std::fs::write(&target,b"invalid").unwrap();assert!(connect_existing(&f.config,&target).is_err());assert_eq!(std::fs::read(&f.config).unwrap(),before);std::fs::remove_file(&target).unwrap();let c=Connection::open(&target).unwrap();c.execute_batch("PRAGMA user_version=2; CREATE TABLE documents(id TEXT,data TEXT)").unwrap();drop(c);assert!(connect_existing(&f.config,&target).is_err());assert_eq!(std::fs::read(&f.config).unwrap(),before);}
 #[test] fn connect_accepts_valid_version_three_folder_database(){let f=Fixture::new();let target=f.destination.join("folder-v3.sqlite");std::fs::copy(&f.source,&target).unwrap();let c=Connection::open(&target).unwrap();c.execute("DELETE FROM documents",[]).unwrap();c.execute("DELETE FROM literature",[]).unwrap();let id=uuid::Uuid::new_v4().to_string();let folder=json!({"id":id,"kind":"folder","parentId":null,"title":"folder","body":[],"text":"","favorite":false,"order":0,"createdAt":"2026-01-01T00:00:00Z","updatedAt":"2026-01-01T00:00:00Z","deletedAt":null,"deletionBatch":null,"revision":0});c.execute("INSERT INTO documents(id,data) VALUES(?1,?2)",params![id,folder.to_string()]).unwrap();c.execute("INSERT INTO settings VALUES('initialized','1')",[]).unwrap();c.execute("INSERT INTO settings VALUES('literature_initialized','1')",[]).unwrap();c.pragma_update(None,"user_version",3).unwrap();drop(c);assert_eq!(connect_existing(&f.config,&target).unwrap(),target);let config:serde_json::Value=serde_json::from_slice(&std::fs::read(&f.config).unwrap()).unwrap();assert_eq!(config["databasePath"],target.to_str().unwrap());let c=Connection::open(&target).unwrap();assert_eq!(c.pragma_query_value(None,"user_version",|r|r.get::<_,i64>(0)).unwrap(),4);assert_eq!(c.query_row("SELECT count(*) FROM document_versions",[],|r|r.get::<_,i64>(0)).unwrap(),0);drop(c)}
 #[test] fn connect_repairs_legacy_relations_before_switching(){
  let f=Fixture::new();let target=f.destination.join("repairable.sqlite3");let c=Connection::open(&target).unwrap();
  c.execute_batch("CREATE TABLE documents(id TEXT PRIMARY KEY,data TEXT NOT NULL); CREATE TABLE settings(key TEXT PRIMARY KEY,value TEXT NOT NULL); CREATE TABLE literature(id TEXT PRIMARY KEY,data TEXT NOT NULL); INSERT INTO settings VALUES('initialized','1'); INSERT INTO settings VALUES('literature_initialized','1'); PRAGMA user_version=3;").unwrap();
  let parent=uuid::Uuid::new_v4().to_string();let child=uuid::Uuid::new_v4().to_string();let dangling=uuid::Uuid::new_v4().to_string();let missing=uuid::Uuid::new_v4().to_string();
  let build=|id:&str,parent:Option<&str>,deleted:bool|{let mut value=json!({"id":id,"parentId":parent,"title":id,"body":[],"text":"","favorite":false,"order":0,"createdAt":"2026-01-01T00:00:00Z","updatedAt":"2026-01-01T00:00:00Z","deletedAt":Value::Null,"deletionBatch":Value::Null,"revision":0});if deleted{value["deletedAt"]=json!("2026-01-02T00:00:00Z");value["deletionBatch"]=json!(uuid::Uuid::new_v4().to_string());}value};
  for value in [build(&parent,None,true),build(&child,Some(&parent),false),build(&dangling,Some(&missing),true)]{c.execute("INSERT INTO documents(id,data) VALUES(?1,?2)",params![value["id"].as_str().unwrap(),value.to_string()]).unwrap();}
  drop(c);
  assert_eq!(connect_existing(&f.config,&target).unwrap(),target);
  let c=Connection::open(&target).unwrap();let read=|id:&str|->Value{serde_json::from_str(&c.query_row("SELECT data FROM documents WHERE id=?1",[id],|r|r.get::<_,String>(0)).unwrap()).unwrap()};
  assert!(read(&child)["parentId"].is_null());assert!(read(&dangling)["parentId"].is_null());assert_eq!(read(&dangling)["orphanedParentId"],json!(missing));assert!(read(&parent)["deletedAt"].is_string());
  assert!(c.query_row("SELECT value FROM settings WHERE key='data.repairReport'",[],|r|r.get::<_,String>(0)).is_ok());drop(c);
 }
 #[test] fn connect_accepts_an_empty_version_three_database(){
  let f=Fixture::new();let target=f.destination.join("empty.sqlite3");let c=Connection::open(&target).unwrap();c.execute_batch("CREATE TABLE documents(id TEXT PRIMARY KEY,data TEXT NOT NULL); CREATE TABLE settings(key TEXT PRIMARY KEY,value TEXT NOT NULL); CREATE TABLE literature(id TEXT PRIMARY KEY,data TEXT NOT NULL); PRAGMA user_version=3;").unwrap();drop(c);
  assert_eq!(connect_existing(&f.config,&target).unwrap(),target);let c=Connection::open(&target).unwrap();assert!(c.query_row("SELECT value FROM settings WHERE key='data.relationRepairVersion'",[],|r|r.get::<_,String>(0)).is_ok());assert!(c.query_row("SELECT value FROM settings WHERE key='workspace.generation'",[],|r|r.get::<_,String>(0)).is_ok());assert_eq!(c.pragma_query_value(None,"user_version",|r|r.get::<_,i64>(0)).unwrap(),4);assert!(c.prepare("SELECT id FROM document_versions LIMIT 0").is_ok());drop(c);
 }
 #[test] fn connect_rejects_invalid_content_without_switching(){let f=Fixture::new();let target=f.destination.join("invalid-content.sqlite");std::fs::copy(&f.source,&target).unwrap();let before=std::fs::read(&f.config).unwrap();assert!(connect_existing(&f.config,&target).is_err());assert_eq!(std::fs::read(&f.config).unwrap(),before)}
 #[test] fn connect_rejects_future_version_and_config_failure(){let f=Fixture::new();let target=f.destination.join("nexus.sqlite3");std::fs::copy(&f.source,&target).unwrap();let c=Connection::open(&target).unwrap();c.execute_batch("PRAGMA user_version=5").unwrap();drop(c);let before=std::fs::read(&f.config).unwrap();assert!(connect_existing(&f.config,&target).is_err());assert_eq!(std::fs::read(&f.config).unwrap(),before);let c=Connection::open(&target).unwrap();c.execute_batch("PRAGMA user_version=2").unwrap();drop(c);let contents=std::fs::read(&target).unwrap();assert!(connect_existing(&f.root.join("missing/config"),&target).is_err());assert_eq!(std::fs::read(&target).unwrap(),contents);}
 #[test] fn deletion_preserves_original_when_wal_is_in_use(){let f=Fixture::new();let dest=migrate(&f.source,&f.config,&f.destination).unwrap();let other=Connection::open(&f.source).unwrap();other.execute_batch("BEGIN; SELECT * FROM documents;").unwrap();assert!(delete_old_database(&f.source,&dest,&dest).is_err());assert!(f.source.exists());assert!(dest.exists());}
 #[test] fn deletion_removes_original_after_verified_migration(){let f=Fixture::new();let c=Connection::open(&f.source).unwrap();c.pragma_update(None,"journal_mode","DELETE").unwrap();drop(c);let dest=migrate(&f.source,&f.config,&f.destination).unwrap();delete_old_database(&f.source,&dest,&dest).unwrap();assert!(!f.source.exists());assert!(dest.exists());let c=Connection::open(&dest).unwrap();assert_eq!(c.query_row("SELECT data FROM documents",[],|r|r.get::<_,String>(0)).unwrap(),"document data");}
 #[test] fn deletion_refuses_changed_source_or_current_database(){let f=Fixture::new();let dest=migrate(&f.source,&f.config,&f.destination).unwrap();let c=Connection::open(&f.source).unwrap();c.execute("UPDATE documents SET data='changed'",[]).unwrap();drop(c);assert!(delete_old_database(&f.source,&dest,&dest).is_err());assert!(f.source.exists());assert!(delete_old_database(&f.source,&dest,&f.source).is_err());assert!(f.source.exists());}
 #[test] fn move_preserves_data_settings_and_original(){let f=Fixture::new();let dest=migrate(&f.source,&f.config,&f.destination).unwrap();assert!(f.source.exists());assert_eq!(dest,f.destination.join("nexus.sqlite3"));let c=Connection::open(&dest).unwrap();for (table,field,expected) in [("documents","data","document data"),("literature","data","literature data"),("settings","value","dark")]{let actual:String=c.query_row(&format!("SELECT {field} FROM {table}"),[],|r|r.get(0)).unwrap();assert_eq!(actual,expected)}assert_eq!(c.pragma_query_value(None,"user_version",|r|r.get::<_,i64>(0)).unwrap(),2);drop(c);let config:serde_json::Value=serde_json::from_slice(&std::fs::read(&f.config).unwrap()).unwrap();assert_eq!(config["databasePath"],dest.to_str().unwrap());let original=Connection::open(&f.source).unwrap();assert_eq!(original.query_row("SELECT data FROM documents",[],|r|r.get::<_,String>(0)).unwrap(),"document data");}
 #[test] fn refuses_existing_database_without_touching_either_file(){let f=Fixture::new();let dest=f.destination.join("nexus.sqlite3");std::fs::write(&dest,b"existing unrelated file").unwrap();let before=std::fs::read(&f.config).unwrap();assert!(migrate(&f.source,&f.config,&f.destination).is_err());assert_eq!(std::fs::read(&dest).unwrap(),b"existing unrelated file");assert_eq!(std::fs::read(&f.config).unwrap(),before);assert!(f.source.exists());}
 #[test] fn same_directory_is_a_noop(){let f=Fixture::new();let before=std::fs::read(&f.config).unwrap();assert_eq!(migrate(&f.source,&f.config,f.source.parent().unwrap()).unwrap(),f.source);assert_eq!(std::fs::read(&f.config).unwrap(),before);}
 #[test] fn concurrent_writer_aborts_before_switch(){let f=Fixture::new();let before=std::fs::read(&f.config).unwrap();let r=migrate_with_hook(&f.source,&f.config,&f.destination,||{let c=Connection::open(&f.source).unwrap();c.execute("INSERT INTO documents VALUES('new','concurrent')",[]).unwrap();Ok(())});assert!(r.is_err());assert!(!f.destination.join("nexus.sqlite3").exists());assert_eq!(std::fs::read(&f.config).unwrap(),before);let c=Connection::open(&f.source).unwrap();assert_eq!(c.query_row("SELECT count(*) FROM documents",[],|r|r.get::<_,i64>(0)).unwrap(),2);}
 #[test] fn failed_config_replace_keeps_old_database_and_new_copy(){let f=Fixture::new();let invalid=f.root.join("config-is-a-directory");std::fs::create_dir(&invalid).unwrap();let before=std::fs::read(&f.config).unwrap();let error=migrate(&f.source,&invalid,&f.destination).unwrap_err();assert!(error.contains("原数据位置未变"));assert!(f.destination.join("nexus.sqlite3").exists());assert_eq!(std::fs::read(&f.config).unwrap(),before);let c=Connection::open(&f.source).unwrap();assert_eq!(c.query_row("SELECT data FROM documents",[],|r|r.get::<_,String>(0)).unwrap(),"document data");}
 #[test] fn unwritable_or_invalid_config_does_not_switch(){let f=Fixture::new();let bad=f.root.join("missing").join("storage-location.json");assert!(migrate(&f.source,&bad,&f.destination).is_err());assert!(!f.destination.join("nexus.sqlite3").exists());assert!(f.source.exists());}
 #[test] fn connect_accepts_version_four_history_and_preserves_it(){let f=Fixture::new();let target=f.destination.join("history-v4.sqlite");let id=v4_database(&target);assert_eq!(connect_existing(&f.config,&target).unwrap(),target);let c=Connection::open(&target).unwrap();assert_eq!(c.pragma_query_value(None,"user_version",|r|r.get::<_,i64>(0)).unwrap(),4);assert_eq!(c.query_row("SELECT count(*) FROM document_versions WHERE documentId=?1",[&id],|r|r.get::<_,i64>(0)).unwrap(),1);let body:String=c.query_row("SELECT body FROM document_versions WHERE documentId=?1",[&id],|r|r.get::<_,String>(0)).unwrap();assert!(body.contains("历史正文"));drop(c);let config:serde_json::Value=serde_json::from_slice(&std::fs::read(&f.config).unwrap()).unwrap();assert_eq!(config["databasePath"],target.to_str().unwrap())}
 #[test] fn connect_rejects_tampered_history_without_switching(){let f=Fixture::new();let target=f.destination.join("tampered-v4.sqlite");v4_database(&target);let before=std::fs::read(&f.config).unwrap();{let c=Connection::open(&target).unwrap();c.execute("UPDATE document_versions SET text='tampered'",[]).unwrap();}assert!(connect_existing(&f.config,&target).is_err());assert_eq!(std::fs::read(&f.config).unwrap(),before);let c=Connection::open(&target).unwrap();assert_eq!(c.pragma_query_value(None,"user_version",|r|r.get::<_,i64>(0)).unwrap(),4);drop(c)}
 #[test] fn move_preserves_version_four_history_and_original(){let f=Fixture::new();let source_dir=f.root.join("v4-source");std::fs::create_dir(&source_dir).unwrap();let source=source_dir.join("nexus.sqlite3");let id=v4_database(&source);let original=std::fs::read(&source).unwrap();let config=f.root.join("v4-storage.json");let destination_dir=f.root.join("v4-destination");std::fs::create_dir(&destination_dir).unwrap();let destination=migrate(&source,&config,&destination_dir).unwrap();assert_eq!(std::fs::read(&source).unwrap(),original);let c=Connection::open(&destination).unwrap();assert_eq!(c.pragma_query_value(None,"user_version",|r|r.get::<_,i64>(0)).unwrap(),4);assert_eq!(c.query_row("SELECT count(*) FROM document_versions WHERE documentId=?1",[&id],|r|r.get::<_,i64>(0)).unwrap(),1);drop(c);let config:serde_json::Value=serde_json::from_slice(&std::fs::read(&config).unwrap()).unwrap();assert_eq!(config["databasePath"],destination.to_str().unwrap())}
}
