use std::{fs::{self,File,OpenOptions},io::{Read,Seek,SeekFrom,Write},path::{Path,PathBuf},time::Duration};
use rusqlite::{Connection,OpenFlags,OptionalExtension,TransactionBehavior,params};
use serde_json::{json,Value};
use sha2::{Digest,Sha256};
use crate::{all_docs,all_literature,validate_documents,validate_literature};

// A single file keeps the manifest and SQLite image together. The digest covers
// the complete database image, not the manifest itself.
const MAGIC:&[u8;8]=b"NEXSNAP1";
struct Temp(PathBuf);
impl Drop for Temp{fn drop(&mut self){let _=fs::remove_file(&self.0);}}
fn reserve(dir:&Path,kind:&str)->Result<(Temp,File),String>{let path=dir.join(format!(".nexus-{kind}-{}",uuid::Uuid::new_v4()));let f=OpenOptions::new().write(true).create_new(true).open(&path).map_err(|e|e.to_string())?;Ok((Temp(path),f))}
fn hash(path:&Path)->Result<String,String>{let mut file=File::open(path).map_err(|e|e.to_string())?;let mut digest=Sha256::new();let mut buf=[0u8;65536];loop{let n=file.read(&mut buf).map_err(|e|e.to_string())?;if n==0{break}digest.update(&buf[..n]);}Ok(format!("{:x}",digest.finalize()))}
fn table_columns(conn:&Connection,name:&str)->Result<Vec<(String,String,i64,i64,i64)>,String>{
 let mut stmt=conn.prepare(&format!("PRAGMA table_xinfo({name})")).map_err(|e|format!("数据库结构无效：{e}"))?;
 let rows=stmt.query_map([],|r|Ok((r.get::<_,String>(1)?,r.get::<_,String>(2)?,r.get::<_,i64>(3)?,r.get::<_,i64>(5)?,r.get::<_,i64>(6)?))).map_err(|e|e.to_string())?;
 rows.collect::<Result<Vec<_>,_>>().map_err(|e|e.to_string())
}
fn require_columns(conn:&Connection,name:&str,expected:&[(&str,&str,i64,i64)])->Result<(),String>{
 let actual=table_columns(conn,name)?;
 if actual.len()!=expected.len(){return Err(format!("{name} 表结构无效：存在隐藏列或额外列"))}
 for (column,kind,not_null,pk) in expected{
  let found=actual.iter().find(|(actual_name,_,_,_,_)|actual_name==column).ok_or_else(||format!("{name} 表缺少列 {column}"))?;
  if found.4!=0{return Err(format!("{name} 表包含隐藏列：{column}"))}
  if !found.1.eq_ignore_ascii_case(kind)||found.2!=*not_null||found.3!=*pk{return Err(format!("{name} 表结构无效：{column}"))}
 }
 Ok(())
}
fn quote_identifier(name:&str)->String{format!("\"{}\"",name.replace('"',"\"\""))}
fn reject_foreign_keys(conn:&Connection,name:&str)->Result<(),String>{
 let mut stmt=conn.prepare(&format!("PRAGMA foreign_key_list({})",quote_identifier(name))).map_err(|e|format!("数据库结构无效：{e}"))?;
 let mut rows=stmt.query([]).map_err(|e|e.to_string())?;
 if rows.next().map_err(|e|e.to_string())?.is_some(){return Err(format!("{name} 表包含不支持的外键"))}
 Ok(())
}
fn reject_all_foreign_keys(conn:&Connection)->Result<(),String>{
 let mut stmt=conn.prepare("SELECT name FROM sqlite_master WHERE type='table' AND name NOT LIKE 'sqlite_%'").map_err(|e|e.to_string())?;
 let names=stmt.query_map([],|r|r.get::<_,String>(0)).map_err(|e|e.to_string())?.collect::<Result<Vec<_>,_>>().map_err(|e|e.to_string())?;
 for name in names{reject_foreign_keys(conn,&name)?}
 Ok(())
}
fn contains_sql_keyword(sql:&str,keyword:&str)->bool{
 let bytes=sql.as_bytes();let mut i=0usize;
 while i<bytes.len(){
  match bytes[i]{
   b'\''=>{i+=1;while i<bytes.len(){if bytes[i]==b'\''{if i+1<bytes.len()&&bytes[i+1]==b'\''{i+=2;continue}i+=1;break}i+=1}},
   b'"'|b'`'=>{let quote=bytes[i];i+=1;while i<bytes.len(){if bytes[i]==quote{if i+1<bytes.len()&&bytes[i+1]==quote{i+=2;continue}i+=1;break}i+=1}},
   b'['=>{i+=1;while i<bytes.len(){if bytes[i]==b']'{i+=1;break}i+=1}},
   b'-' if i+1<bytes.len()&&bytes[i+1]==b'-'=>{i+=2;while i<bytes.len()&&bytes[i]!=b'\n'{i+=1}},
   b'/' if i+1<bytes.len()&&bytes[i+1]==b'*'=>{i+=2;while i+1<bytes.len()&&!(bytes[i]==b'*'&&bytes[i+1]==b'/'){i+=1}i=(i+2).min(bytes.len())},
   b if b.is_ascii_alphabetic()||b==b'_'=>{let start=i;i+=1;while i<bytes.len()&&(bytes[i].is_ascii_alphanumeric()||bytes[i]==b'_'||bytes[i]==b'$'){i+=1}if sql[start..i].eq_ignore_ascii_case(keyword){return true}},
   _=>i+=1
  }
 }
 false
}
fn reject_check_constraints(conn:&Connection,name:&str)->Result<(),String>{
 let sql:Option<String>=conn.query_row("SELECT sql FROM sqlite_master WHERE type='table' AND name=?1",[name],|r|r.get(0)).optional().map_err(|e|e.to_string())?;
 if sql.is_some_and(|sql|contains_sql_keyword(&sql,"CHECK")){return Err(format!("{name} 表包含不支持的 CHECK 约束"))}
 Ok(())
}
fn index_columns(conn:&Connection,index:&str)->Result<Vec<String>,String>{
 let mut stmt=conn.prepare(&format!("PRAGMA index_info({index})")).map_err(|e|format!("数据库结构无效：{e}"))?;
 let rows=stmt.query_map([],|r|r.get::<_,String>(2)).map_err(|e|e.to_string())?;
 rows.collect::<Result<Vec<_>,_>>().map_err(|e|e.to_string())
}
fn reject_extra_indexes(conn:&Connection,name:&str,allowed:&[(&str,&[&str])])->Result<(),String>{
 let mut stmt=conn.prepare(&format!("PRAGMA index_list({name})")).map_err(|e|format!("数据库结构无效：{e}"))?;
 let rows=stmt.query_map([],|r|Ok((r.get::<_,String>(1)?,r.get::<_,i64>(2)?,r.get::<_,String>(3)?,r.get::<_,i64>(4)?))).map_err(|e|e.to_string())?;
 let mut seen=std::collections::HashSet::new();
 for row in rows{
  let (index,unique,origin,partial)=row.map_err(|e|e.to_string())?;
  if partial!=0{return Err(format!("{name} 表包含不支持的部分索引：{index}"))}
  if origin=="pk"{continue}
  let allowed_columns=allowed.iter().find(|(allowed_name,_)|*allowed_name==index).map(|(_,columns)|*columns).ok_or_else(||format!("{name} 表包含额外索引：{index}"))?;
  if unique!=0{return Err(format!("{name} 表包含不支持的唯一索引：{index}"))}
  let columns=index_columns(conn,&index)?;
  let expected:Vec<&str>=allowed_columns.to_vec();
  if columns.len()!=expected.len()||columns.iter().zip(expected.iter()).any(|(actual,expected)|actual.as_str()!=*expected){return Err(format!("{name} 表索引结构无效：{index}"))}
  seen.insert(index);
 }
 for (index,_) in allowed{if !seen.contains(*index){return Err(format!("{name} 表缺少索引：{index}"))}}
 Ok(())
}
fn validate_schema(conn:&Connection,version:i64)->Result<(),String>{
 // Snapshots are application-owned data. Views, virtual tables and triggers
 // can silently rewrite writes or turn a restore into a denial of service.
 let unsafe_item:Option<String>=conn.query_row("SELECT name FROM sqlite_master WHERE type IN ('trigger','view') LIMIT 1",[],|r|r.get(0)).optional().map_err(|e|e.to_string())?;
 if let Some(name)=unsafe_item{return Err(format!("快照包含不支持的触发器或视图：{name}"))}
 let virtual_table:Option<String>=conn.query_row("SELECT name FROM sqlite_master WHERE type='table' AND lower(COALESCE(sql,'')) LIKE 'create virtual table%' LIMIT 1",[],|r|r.get(0)).optional().map_err(|e|e.to_string())?;
 if let Some(name)=virtual_table{return Err(format!("快照包含不支持的虚拟表：{name}"))}
 require_columns(conn,"documents",&[("id","TEXT",0,1),("data","TEXT",1,0)])?;
 require_columns(conn,"settings",&[("key","TEXT",0,1),("value","TEXT",1,0)])?;
 let has_literature:bool=conn.query_row("SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type='table' AND name='literature')",[],|r|r.get(0)).map_err(|e|e.to_string())?;
 if has_literature{require_columns(conn,"literature",&[("id","TEXT",0,1),("data","TEXT",1,0)])?;}
 if version==4{require_columns(conn,"document_versions",&[("id","TEXT",0,1),("documentId","TEXT",1,0),("revision","INTEGER",1,0),("title","TEXT",1,0),("body","TEXT",1,0),("text","TEXT",1,0),("createdAt","TEXT",1,0),("reason","TEXT",1,0),("contentHash","TEXT",1,0),("sizeBytes","INTEGER",1,0)])?;}
 for name in ["documents","settings"]{reject_check_constraints(conn,name)?;}
 if has_literature{reject_check_constraints(conn,"literature")?;}
 if version==4{reject_check_constraints(conn,"document_versions")?;}
 reject_all_foreign_keys(conn)?;
 reject_extra_indexes(conn,"documents",&[])?;
 reject_extra_indexes(conn,"settings",&[])?;
 if has_literature{reject_extra_indexes(conn,"literature",&[])?;}
 if version==4{reject_extra_indexes(conn,"document_versions",&[("document_versions_document_created",&["documentId","createdAt"]),("document_versions_document_hash",&["documentId","contentHash"])])?;}
 Ok(())
}
fn validate(path:&Path)->Result<Value,String>{
 let c=Connection::open_with_flags(path,OpenFlags::SQLITE_OPEN_READ_ONLY).map_err(|e|format!("无法读取数据库：{e}"))?;
 c.execute_batch("PRAGMA trusted_schema=OFF;").map_err(|e|e.to_string())?;
 let result:String=c.query_row("PRAGMA quick_check",[],|r|r.get(0)).map_err(|e|e.to_string())?;if result!="ok"{return Err(format!("数据库完整性检查失败：{result}"))}
 let version:i64=c.pragma_query_value(None,"user_version",|r|r.get(0)).map_err(|e|e.to_string())?;if !(1..=4).contains(&version){return Err("不支持的数据库版本".into())}
 validate_schema(&c,version)?;
 for sql in ["SELECT id,data FROM documents LIMIT 0","SELECT key,value FROM settings LIMIT 0"]{c.prepare(sql).map_err(|e|format!("数据库结构无效：{e}"))?;}
 let has_literature:bool=c.query_row("SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type='table' AND name='literature')",[],|r|r.get(0)).map_err(|e|e.to_string())?;if !has_literature&&version!=1{return Err("数据库缺少文献表".into())}if has_literature{c.prepare("SELECT id,data FROM literature LIMIT 0").map_err(|e|format!("数据库结构无效：{e}"))?;}
 let has_history:bool=c.query_row("SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type='table' AND name='document_versions')",[],|r|r.get(0)).map_err(|e|e.to_string())?;
 if version==4&&!has_history{return Err("数据库缺少历史版本表".into())}if version<4&&has_history{return Err("数据库版本与历史版本表不一致".into())}
 let docs=all_docs(&c)?;let items=if has_literature{all_literature(&c)?}else{Vec::new()};validate_documents(&docs)?;validate_literature(&items,&docs)?;
 let history=if version==4{crate::history::validate_contents(&c)?}else{0};
 Ok(json!({"version":version,"documents":docs.len(),"literature":items.len(),"history":history}))
}
fn sidecar(path:&Path,suffix:&str)->PathBuf{let mut p=path.as_os_str().to_os_string();p.push(suffix);PathBuf::from(p)}
fn reject_sidecars(path:&Path)->Result<(),String>{for suffix in ["-wal","-journal"]{if sidecar(path,suffix).try_exists().map_err(|e|e.to_string())?{return Err("数据库存在 WAL 或日志文件，请先使用 Nexus 创建一致性快照".into())}}Ok(())}
fn read_to_staging(path:&Path,dir:&Path)->Result<(Temp,Value),String>{
 if let Some(mut guard)=crate::isolation::open_existing_handle(path,"snapshot staging read")?{
  let final_path=guard.final_path.clone();
  let file=guard.file()?;
  return read_to_staging_input(&final_path,dir,file)
 }
 use std::os::windows::fs::OpenOptionsExt;
 let mut input=OpenOptions::new().read(true).share_mode(0).open(path).map_err(|e|format!("无法独占读取备份，请先关闭其他访问程序：{e}"))?;
 read_to_staging_input(path,dir,&mut input)
}
fn read_to_staging_input(path:&Path,dir:&Path,input:&mut File)->Result<(Temp,Value),String>{
 let mut magic=[0u8;8];let n=input.read(&mut magic).map_err(|e|e.to_string())?;input.seek(SeekFrom::Start(0)).map_err(|e|e.to_string())?;
 let (temp,mut output)=reserve(dir,"snapshot-read")?;let mut manifest=None;
 if n==8&&&magic==MAGIC{input.seek(SeekFrom::Start(8)).map_err(|e|e.to_string())?;let mut len=[0u8;4];input.read_exact(&mut len).map_err(|e|e.to_string())?;let len=u32::from_le_bytes(len) as usize;if len==0||len>65536{return Err("快照清单无效".into())}let mut bytes=vec![0u8;len];input.read_exact(&mut bytes).map_err(|e|e.to_string())?;let m:Value=serde_json::from_slice(&bytes).map_err(|_|"快照清单无效")?;manifest=Some(m)}else{reject_sidecars(path)?}
 std::io::copy(input,&mut output).map_err(|e|e.to_string())?;output.sync_all().map_err(|e|e.to_string())?;drop(output);
 if let Some(m)=manifest.as_ref(){let expected=m["sha256"].as_str().ok_or("快照清单缺少校验值")?;if hash(&temp.0)?!=expected{return Err("快照 SHA-256 校验失败".into())}}
 let mut info=validate(&temp.0)?;
 if let Some(m)=manifest{if m["version"]!=info["version"]||m["documents"]!=info["documents"]||m["literature"]!=info["literature"]||m.get("history").is_some_and(|value|value!=&info["history"]){return Err("快照清单与数据不一致".into())}info["checksum"]=json!("verified");info["createdAt"]=m["createdAt"].clone()}else{info["checksum"]=json!("unavailable");info["createdAt"]=Value::Null}
 Ok((temp,info))
}
pub(crate) fn inspect(path:&Path)->Result<Value,String>{
 let path=crate::isolation::confine_file(path,"snapshot inspection source")?;
 let before=hash(&path)?;
 let dir=crate::isolation::temp_dir();
 crate::isolation::ensure_dir_all(&dir,"snapshot inspection staging directory")?;
 let (_temp,mut info)=read_to_staging(&path,&dir)?;
 if before!=hash(&path)?{return Err("检查期间文件发生变化，请重试".into())}
 info["fileHash"]=json!(before);Ok(info)
}
pub(crate) fn save(source:&Path,destination:&Path)->Result<Value,String>{save_with_hook(source,destination,||Ok(()))}
fn save_with_hook(source:&Path,destination:&Path,on_snapshot:impl FnOnce()->Result<(),String>)->Result<Value,String>{
 save_impl(source,destination,false,on_snapshot)
}
fn save_impl(source:&Path,destination:&Path,omit_history:bool,on_snapshot:impl FnOnce()->Result<(),String>)->Result<Value,String>{
 let source=crate::isolation::confine_file(source,"snapshot source database")?;
 let destination=crate::isolation::confine_write_target(destination,"snapshot destination")?;
 if !source.is_file(){return Err("当前数据库不存在".into())}if destination.exists(){return Err("目标文件已存在，请选择其他文件名".into())}let dir=destination.parent().ok_or("目标目录无效")?;
 let (_source_final,_source_guard)=crate::isolation::guard_database(&source,false,"snapshot source database")?;
 let (raw,empty)=reserve(dir,"snapshot-db")?;drop(empty);
 let mut original=Connection::open_with_flags(source,OpenFlags::SQLITE_OPEN_READ_WRITE).map_err(|e|e.to_string())?;original.busy_timeout(Duration::from_secs(5)).map_err(|e|e.to_string())?;
 let before:i64=original.pragma_query_value(None,"data_version",|r|r.get(0)).map_err(|e|e.to_string())?;original.execute("VACUUM INTO ?1",params![raw.0.to_str().ok_or("目标路径无效")?]).map_err(|e|format!("生成数据库快照失败：{e}"))?;on_snapshot()?;
 let guard=original.transaction_with_behavior(TransactionBehavior::Immediate).map_err(|e|e.to_string())?;let after:i64=guard.pragma_query_value(None,"data_version",|r|r.get(0)).map_err(|e|e.to_string())?;if before!=after{return Err("快照期间数据库发生变化，请重试".into())}
 if omit_history{let copy=Connection::open(&raw.0).map_err(|e|e.to_string())?;let version:i64=copy.pragma_query_value(None,"user_version",|r|r.get(0)).map_err(|e|e.to_string())?;if version==4{crate::history::verify_schema(&copy)?;copy.execute("DELETE FROM document_versions",[]).map_err(|e|e.to_string())?;}drop(copy);reject_sidecars(&raw.0)?;}
 let mut info=validate(&raw.0)?;info["createdAt"]=json!(chrono::Utc::now().to_rfc3339());info["sha256"]=json!(hash(&raw.0)?);let manifest=serde_json::to_vec(&info).map_err(|e|e.to_string())?;
 let (file,mut output)=reserve(dir,"snapshot")?;output.write_all(MAGIC).and_then(|_|output.write_all(&(manifest.len() as u32).to_le_bytes())).and_then(|_|output.write_all(&manifest)).map_err(|e|e.to_string())?;std::io::copy(&mut File::open(&raw.0).map_err(|e|e.to_string())?,&mut output).map_err(|e|e.to_string())?;output.sync_all().map_err(|e|e.to_string())?;drop(output);
 let (_,verified)=read_to_staging(&file.0,dir)?;crate::storage_move::move_snapshot_new(&file.0,&destination)?;drop(guard);Ok(verified)
}
fn configured_source(config:&Path,app_dir:&Path)->Result<PathBuf,String>{
 configured_source_inner(config,app_dir,false)
}
fn configured_source_allow_missing(config:&Path,app_dir:&Path)->Result<PathBuf,String>{
 configured_source_inner(config,app_dir,true)
}
#[cfg(test)]
pub(crate) fn configured_source_for_test(config:&Path,app_dir:&Path,allow_missing:bool)->Result<PathBuf,String>{
 configured_source_inner(config,app_dir,allow_missing)
}
fn configured_source_inner(config:&Path,app_dir:&Path,allow_missing:bool)->Result<PathBuf,String>{
 if config.exists(){
  let data=crate::isolation::read_config(config,"storage-location config")?;
  let value:Value=serde_json::from_slice(&data).map_err(|_|"数据库位置配置无效，未更改文件")?;
  let path=PathBuf::from(value["databasePath"].as_str().ok_or("数据库位置配置无效")?);
  if !path.is_absolute(){return Err("数据库位置必须为绝对路径".into())}
  return if allow_missing{crate::isolation::confine_write_target(&path,"configured database")}else{crate::isolation::confine_file(&path,"configured database")}
 }
 let fallback=crate::read_last_location(app_dir)?.unwrap_or_else(||app_dir.join("nexus.sqlite3"));
 if allow_missing{crate::isolation::confine_write_target(&fallback,"current database")}else{crate::isolation::confine_file(&fallback,"current database")}
}
fn previous_source(config:&Path,current:&Path)->Result<PathBuf,String>{
 let data=crate::isolation::read_config(config,"storage-location config")?;
 let value:Value=serde_json::from_slice(&data).map_err(|_|"数据库位置配置无效")?;
 let previous=PathBuf::from(value["previousDatabase"].as_str().ok_or("没有记录上一次数据库")?);
 if !previous.is_absolute()||!previous.is_file(){return Err("上一次数据库不存在或路径无效".into())}
 let previous=crate::isolation::confine_file(&previous,"previous database")?;
 let current=if current.try_exists().map_err(|e|e.to_string())?{crate::isolation::confine_file(current,"current database")?}else{crate::isolation::confine_write_target(current,"current database")?};
 let previous_real=fs::canonicalize(&previous).unwrap_or_else(|_|previous.clone());
 let current_real=fs::canonicalize(&current).unwrap_or_else(|_|current.clone());
 if current.exists()&&previous_real==current_real{return Err("上一次数据库与当前数据库相同".into())}
 Ok(previous)
}
fn config_referenced_paths(app_dir:&Path,exe_dir:&Path)->Vec<PathBuf>{
 let mut paths=Vec::new();
 for config in [exe_dir.join("storage-location.json"),app_dir.join("storage-location.json")]{
  if !config.exists(){continue}
  let Ok(bytes)=crate::isolation::read_config(&config,"storage-location config for restore protection")else{continue};
  let Ok(value)=serde_json::from_slice::<Value>(&bytes)else{continue};
  for key in ["databasePath","previousDatabase","preRestoreBackup"]{
   if let Some(path)=value[key].as_str(){let path=PathBuf::from(path);if path.is_absolute(){paths.push(path.clone());if let Some(parent)=path.parent(){paths.push(parent.to_path_buf())}}}
  }
 }
 if let Ok(Some(path))=crate::read_last_location(app_dir){paths.push(path)}
 paths
}
fn lock_current_files(path:&Path)->Result<Vec<File>,String>{
 use std::os::windows::fs::OpenOptionsExt;
 let mut files=Vec::new();for suffix in ["","-wal","-shm","-journal"]{let candidate=sidecar(path,suffix);match OpenOptions::new().read(true).share_mode(0).open(&candidate){Ok(file)=>files.push(file),Err(e) if e.kind()==std::io::ErrorKind::NotFound=>{},Err(e)=>return Err(format!("当前数据库正在使用或无法独占，恢复已取消：{e}"))}}
 Ok(files)
}
#[cfg(test)]
fn restore_copy(source:&Path,expected_hash:&str,current:&Path,config:&Path,app_dir:&Path)->Result<PathBuf,String>{
 restore_copy_with_protected(source,expected_hash,current,config,app_dir,&[]).map(|result|result.path)
}
struct RestoreOutcome{path:PathBuf,warning:Option<String>}
fn restore_copy_with_protected(source:&Path,expected_hash:&str,current:&Path,config:&Path,app_dir:&Path,extra_protected:&[PathBuf])->Result<RestoreOutcome,String>{
 let source=crate::isolation::confine_file(source,"snapshot restore source")?;
 let current=if current.is_file(){crate::isolation::confine_file(current,"current database")?}else{crate::isolation::confine_write_target(current,"current database")?};
 let config=crate::isolation::confine_write_target(config,"storage-location config")?;
 let app_dir=crate::isolation::confine_directory(app_dir,"application data directory")?;
 if hash(&source)?!=expected_hash{return Err("快照自检查后发生变化，请重新检查".into())}
 let dir=current.parent().filter(|p|p.is_dir()).unwrap_or(&app_dir).to_path_buf();
 let dir=crate::isolation::ensure_dir_all(&dir,"restore staging directory")?;
 let (staging,_info)=read_to_staging(&source,&dir)?;if hash(&source)?!=expected_hash{return Err("恢复期间快照发生变化，当前数据库未改变".into())}
 // Keep a separate, verified rollback artifact before switching. If the current
 // database is damaged, retain its original bytes and sidecars instead.
 let backup=if current.is_file(){
  let snapshot=dir.join(format!("nexus-before-restore-{}.nexus",uuid::Uuid::new_v4()));
  match save(&current,&snapshot){Ok(_)=>Some(snapshot),Err(snapshot_error)=>match raw_copy(&current,&dir){Ok(path)=>Some(path),Err(raw_error)=>return Err(format!("恢复前无法备份当前数据库：{snapshot_error}；原始救援也失败：{raw_error}"))}}
 }else{None};
 let mut preferences=Vec::new();let mut old_generation=0u64;
 if let Ok(old)=Connection::open_with_flags(&current,OpenFlags::SQLITE_OPEN_READ_ONLY){for key in ["theme","language","sidebar.width","backup.reminderDays"]{if let Ok(value)=old.query_row("SELECT value FROM settings WHERE key=?1",[key],|r|r.get::<_,String>(0)){preferences.push((key.to_string(),value))}}old_generation=crate::workspace_generation(&old).unwrap_or(0)}
 let _exclusive=lock_current_files(&current)?;
 let mut staged=Connection::open(&staging.0).map_err(|e|e.to_string())?;staged.execute_batch("PRAGMA trusted_schema=OFF;").map_err(|e|e.to_string())?;let snapshot_generation=crate::workspace_generation(&staged)?;let generation=old_generation.max(snapshot_generation).checked_add(1).ok_or("工作区版本溢出")?;
 {let tx=staged.transaction_with_behavior(TransactionBehavior::Immediate).map_err(|e|e.to_string())?;tx.execute_batch("CREATE TABLE IF NOT EXISTS literature(id TEXT PRIMARY KEY,data TEXT NOT NULL)").map_err(|e|e.to_string())?;for key in ["initialized","literature_initialized"]{tx.execute("INSERT INTO settings(key,value) VALUES(?1,'1') ON CONFLICT(key) DO UPDATE SET value='1'",[key]).map_err(|e|e.to_string())?;}tx.commit().map_err(|e|e.to_string())?;}
 crate::initialize_database(&mut staged)?;
 {let tx=staged.transaction_with_behavior(TransactionBehavior::Immediate).map_err(|e|e.to_string())?;tx.execute("DELETE FROM settings WHERE key IN ('current','recent','backup.lastCompletedAt','backup.reminderSince','history.errors')",[]).map_err(|e|e.to_string())?;for (key,value) in preferences{tx.execute("INSERT INTO settings(key,value) VALUES(?1,?2) ON CONFLICT(key) DO UPDATE SET value=excluded.value",params![key,value]).map_err(|e|e.to_string())?;}tx.execute("INSERT INTO settings(key,value) VALUES('workspace.generation',?1) ON CONFLICT(key) DO UPDATE SET value=excluded.value",[generation.to_string()]).map_err(|e|e.to_string())?;tx.commit().map_err(|e|e.to_string())?;}
 let journal:String=staged.query_row("PRAGMA journal_mode=DELETE",[],|r|r.get(0)).map_err(|e|format!("无法合并暂存库日志：{e}"))?;if !journal.eq_ignore_ascii_case("delete"){return Err("暂存库日志未合并，当前数据库未改变".into())}drop(staged);reject_sidecars(&staging.0)?;validate(&staging.0)?;OpenOptions::new().write(true).open(&staging.0).and_then(|f|f.sync_all()).map_err(|e|e.to_string())?;
 let destination=dir.join(format!("nexus-restored-{}.sqlite3",uuid::Uuid::new_v4()));crate::storage_move::move_snapshot_new(&staging.0,&destination)?;
 let config_value=serde_json::to_string(&json!({"databasePath":destination.to_str().ok_or("路径无效")?,"previousDatabase":current.to_str().ok_or("路径无效")?,"preRestoreBackup":backup.as_ref().map(|p|p.to_string_lossy().into_owned())})).map_err(|e|e.to_string())?;
 if let Err(e)=crate::storage_move::atomic_export(&config,&config_value){let _=fs::remove_file(&destination);return Err(format!("切换失败，原数据库未改变：{e}"))}
 let mut protected_artifacts=vec![destination.clone(),current.clone(),source.clone()];
 protected_artifacts.extend(extra_protected.iter().cloned());
 if let Some(path)=backup.as_ref(){protected_artifacts.push(path.clone())}
 // Registration is limited to artifacts created by this restore. If the
 // registry is missing or invalid, existing unregistered files are never adopted.
 let registration=(||->Result<(),String>{
  if let Some(path)=backup.as_ref(){crate::artifact_registry::register(&dir,path,if path.is_dir(){"raw"}else{"before"})?;}
  crate::artifact_registry::register(&dir,&destination,"restored")?;
  Ok(())
 })();
 let warning=registration.and_then(|_|crate::artifact_registry::cleanup(&dir,3,&protected_artifacts)).err();
 Ok(RestoreOutcome{path:destination,warning})
}
#[tauri::command]
pub async fn inspect_snapshot(path:String)->Result<Value,String>{tauri::async_runtime::spawn_blocking(move||inspect(Path::new(&path))).await.map_err(|e|e.to_string())?}
#[tauri::command]
pub async fn choose_snapshot_file(app:tauri::AppHandle,english:bool)->Result<Option<String>,String>{use tauri::Manager;let owner=app.get_webview_window("main").and_then(|window|window.hwnd().ok()).map(|h|h.0 as isize).unwrap_or(0);tauri::async_runtime::spawn_blocking(move||std::thread::spawn(move||crate::storage_move::choose_file(owner,english)).join().map_err(|_|"文件选择失败".to_string())?).await.map_err(|e|e.to_string())?}
#[tauri::command]
pub async fn restore_snapshot(app:tauri::AppHandle,path:String,expected_hash:String)->Result<Value,String>{tauri::async_runtime::spawn_blocking(move||{let _guard=crate::STORAGE_LOCK.lock().map_err(|_|"数据库操作锁不可用")?;let (app_dir,exe_dir)=crate::storage_move::app_dirs(&app)?;let config=crate::storage_move::config_target(&app_dir,&exe_dir)?;let current=configured_source_allow_missing(&config,&app_dir)?;let mut result=restore_copy_with_protected(Path::new(&path),&expected_hash,&current,&config,&app_dir,&config_referenced_paths(&app_dir,&exe_dir))?;if let Err(e)=crate::record_last_location(&app_dir,&result.path){let message=format!("无法记录数据位置：{e}");result.warning=Some(match result.warning{Some(previous)=>format!("{previous}；{message}"),None=>message})}Ok(json!({"path":result.path.to_string_lossy(),"warning":result.warning}))}).await.map_err(|e|e.to_string())?}
#[tauri::command]
pub async fn inspect_previous_database(app:tauri::AppHandle)->Result<Value,String>{tauri::async_runtime::spawn_blocking(move||{let _guard=crate::STORAGE_LOCK.lock().map_err(|_|"数据库操作锁不可用")?;let (app_dir,exe_dir)=crate::storage_move::app_dirs(&app)?;let config=crate::storage_move::config_target(&app_dir,&exe_dir)?;let current=configured_source_allow_missing(&config,&app_dir)?;let previous=previous_source(&config,&current)?;let mut info=inspect(&previous)?;info["path"]=json!(previous.to_string_lossy());Ok(info)}).await.map_err(|e|e.to_string())?}
#[tauri::command]
pub async fn restore_previous_database(app:tauri::AppHandle,expected_hash:String)->Result<Value,String>{tauri::async_runtime::spawn_blocking(move||{let _guard=crate::STORAGE_LOCK.lock().map_err(|_|"数据库操作锁不可用")?;let (app_dir,exe_dir)=crate::storage_move::app_dirs(&app)?;let config=crate::storage_move::config_target(&app_dir,&exe_dir)?;let current=configured_source_allow_missing(&config,&app_dir)?;let previous=previous_source(&config,&current)?;let mut result=restore_copy_with_protected(&previous,&expected_hash,&current,&config,&app_dir,&config_referenced_paths(&app_dir,&exe_dir))?;if let Err(e)=crate::record_last_location(&app_dir,&result.path){let message=format!("无法记录数据位置：{e}");result.warning=Some(match result.warning{Some(previous)=>format!("{previous}；{message}"),None=>message})}Ok(json!({"path":result.path.to_string_lossy(),"warning":result.warning}))}).await.map_err(|e|e.to_string())?}
#[tauri::command]
pub async fn list_restore_artifacts(app:tauri::AppHandle)->Result<Value,String>{tauri::async_runtime::spawn_blocking(move||{let _guard=crate::STORAGE_LOCK.lock().map_err(|_|"数据库操作锁不可用")?;let (app_dir,exe_dir)=crate::storage_move::app_dirs(&app)?;let config=crate::storage_move::config_target(&app_dir,&exe_dir)?;let current=configured_source_allow_missing(&config,&app_dir)?;let dir=current.parent().ok_or("当前数据库没有目录")?;restore_artifact_report(dir)}).await.map_err(|e|e.to_string())?}
fn choose_save(owner:isize)->Result<Option<String>,String>{
 use windows_sys::Win32::UI::Controls::Dialogs::{GetSaveFileNameW,CommDlgExtendedError,OPENFILENAMEW,OFN_PATHMUSTEXIST,OFN_NOCHANGEDIR};
 let mut filename=vec![0u16;32768];let default_name=format!("Nexus备份-{}.nexus",chrono::Local::now().format("%Y%m%d-%H%M%S"));for (i,ch) in default_name.encode_utf16().enumerate(){filename[i]=ch}let title:Vec<u16>="保存 Nexus 快照".encode_utf16().chain(std::iter::once(0)).collect();let filter:Vec<u16>="Nexus 快照\0*.nexus\0\0".encode_utf16().collect();let extension:Vec<u16>="nexus".encode_utf16().chain(std::iter::once(0)).collect();let initial:Vec<u16>=crate::isolation::dialog_start_dir().map(|path|{use std::os::windows::ffi::OsStrExt;path.as_os_str().encode_wide().chain(std::iter::once(0)).collect()}).unwrap_or_default();let mut dialog=OPENFILENAMEW::default();dialog.lStructSize=std::mem::size_of::<OPENFILENAMEW>() as u32;dialog.hwndOwner=owner as _;dialog.lpstrFile=filename.as_mut_ptr();dialog.nMaxFile=filename.len() as u32;dialog.lpstrTitle=title.as_ptr();dialog.lpstrFilter=filter.as_ptr();dialog.lpstrDefExt=extension.as_ptr();if !initial.is_empty(){dialog.lpstrInitialDir=initial.as_ptr();}dialog.Flags=OFN_PATHMUSTEXIST|OFN_NOCHANGEDIR;if unsafe{GetSaveFileNameW(&mut dialog)}==0{let e=unsafe{CommDlgExtendedError()};return if e==0{Ok(None)}else{Err(format!("保存对话框错误：{e}"))}}let n=filename.iter().position(|c|*c==0).ok_or("路径过长")?;String::from_utf16(&filename[..n]).map(Some).map_err(|e|e.to_string())
}
#[tauri::command]
pub async fn save_snapshot(app:tauri::AppHandle)->Result<Option<Value>,String>{
 use tauri::Manager;let owner=app.get_webview_window("main").and_then(|window|window.hwnd().ok()).map(|h|h.0 as isize).unwrap_or(0);
 let selected=tauri::async_runtime::spawn_blocking(move||std::thread::spawn(move||choose_save(owner)).join().map_err(|_|"保存对话框失败".to_string())?).await.map_err(|e|e.to_string())??;let Some(path)=selected else{return Ok(None)};
 let path=crate::isolation::confine_write_target(Path::new(&path),"snapshot destination")?;
 tauri::async_runtime::spawn_blocking(move||{let _guard=crate::STORAGE_LOCK.lock().map_err(|_|"数据库操作锁不可用")?;let (app_dir,exe_dir)=crate::storage_move::app_dirs(&app)?;let config=crate::storage_move::config_target(&app_dir,&exe_dir)?;let source=configured_source(&config,&app_dir)?;let mut info=save(&source,&path)?;info["path"]=json!(path.to_string_lossy());Ok(Some(info))}).await.map_err(|e|e.to_string())?
}
#[tauri::command]
pub async fn save_snapshot_without_history(app:tauri::AppHandle)->Result<Option<Value>,String>{
 use tauri::Manager;let owner=app.get_webview_window("main").and_then(|window|window.hwnd().ok()).map(|h|h.0 as isize).unwrap_or(0);
 let selected=tauri::async_runtime::spawn_blocking(move||std::thread::spawn(move||choose_save(owner)).join().map_err(|_|"保存对话框失败".to_string())?).await.map_err(|e|e.to_string())??;let Some(path)=selected else{return Ok(None)};
 let path=crate::isolation::confine_write_target(Path::new(&path),"snapshot destination")?;
 tauri::async_runtime::spawn_blocking(move||{let _guard=crate::STORAGE_LOCK.lock().map_err(|_|"数据库操作锁不可用")?;let (app_dir,exe_dir)=crate::storage_move::app_dirs(&app)?;let config=crate::storage_move::config_target(&app_dir,&exe_dir)?;let source=configured_source(&config,&app_dir)?;let mut info=save_impl(&source,&path,true,||Ok(()))?;info["path"]=json!(path.to_string_lossy());Ok(Some(info))}).await.map_err(|e|e.to_string())?
}
fn raw_copy(source:&Path,dir:&Path)->Result<PathBuf,String>{
 use std::os::windows::fs::OpenOptionsExt;
 let source=crate::isolation::confine_file(source,"raw rescue source database")?;
 let dir=crate::isolation::confine_directory(dir,"raw rescue destination directory")?;
 if !source.is_file(){return Err("当前数据库文件不存在，无法导出原始数据".into())}let mut handles=Vec::new();for suffix in ["","-wal","-shm","-journal"]{let path=sidecar(&source,suffix);if path.try_exists().map_err(|e|format!("无法检查数据库文件：{e}"))?{let file=OpenOptions::new().read(true).share_mode(0).open(&path).map_err(|e|format!("无法独占数据库文件，请先关闭其他访问程序：{e}"))?;handles.push((suffix,file))}}
 let destination=dir.join(format!("Nexus-原始救援-{}",uuid::Uuid::new_v4()));fs::create_dir(&destination).map_err(|e|e.to_string())?;
 for (suffix,input) in &mut handles{let name=format!("nexus.sqlite3{suffix}");let mut output=OpenOptions::new().write(true).create_new(true).open(destination.join(name)).map_err(|e|e.to_string())?;std::io::copy(input,&mut output).and_then(|_|output.sync_all()).map_err(|e|format!("原始文件复制失败，部分文件位于 {}：{e}",destination.display()))?;}Ok(destination)
}

fn artifact_kind(name:&str)->Option<(&'static str,bool)>{
 if name.starts_with("nexus-before-restore-")&&name.ends_with(".nexus"){Some(("before",false))}
 else if name.starts_with("nexus-restored-")&&name.ends_with(".sqlite3"){Some(("restored",false))}
 else if name.starts_with("Nexus-原始救援-"){Some(("raw",true))}
 else{None}
}
fn restore_artifact_report(dir:&Path)->Result<Value,String>{
 use std::os::windows::fs::MetadataExt;
 let dir=crate::isolation::confine_directory(dir,"restore artifact report directory")?;
 let (registered,registry_warning)=match crate::artifact_registry::registered_names(&dir){Ok(names)=>(names,None),Err(error)=>(std::collections::HashSet::new(),Some(error))};
 let mut items=Vec::new();
 for entry in fs::read_dir(&dir).map_err(|e|format!("无法读取恢复产物目录 {}：{e}",dir.display()))?{
  let entry=entry.map_err(|e|e.to_string())?;let name=entry.file_name().to_string_lossy().into_owned();let Some((kind,is_dir))=artifact_kind(&name)else{continue};
  let path=entry.path();let metadata=fs::symlink_metadata(&path).map_err(|e|format!("无法检查恢复产物 {}：{e}",path.display()))?;if metadata.is_dir()!=is_dir{continue}
  if metadata.file_attributes()&0x400!=0{continue}
  let modified=metadata.modified().map(|value|chrono::DateTime::<chrono::Utc>::from(value).to_rfc3339()).unwrap_or_default();
  let is_registered=registered.contains(&name.to_lowercase());
  items.push(json!({"name":name,"kind":kind,"bytes":metadata.len(),"modified":modified,"registered":is_registered}));
 }
 items.sort_by(|a,b|b["modified"].as_str().cmp(&a["modified"].as_str()));
 Ok(json!({"directory":dir.to_string_lossy(),"keep":3,"items":items,"registryWarning":registry_warning}))
}
#[tauri::command]
pub async fn save_raw_database(app:tauri::AppHandle,english:bool)->Result<Option<String>,String>{use tauri::Manager;let owner=app.get_webview_window("main").and_then(|window|window.hwnd().ok()).map(|h|h.0 as isize).unwrap_or(0);let selected=tauri::async_runtime::spawn_blocking(move||std::thread::spawn(move||crate::storage_move::choose_folder(owner,english)).join().map_err(|_|"目录选择失败".to_string())?).await.map_err(|e|e.to_string())??;let Some(dir)=selected else{return Ok(None)};let dir=crate::isolation::confine_directory(Path::new(&dir),"raw rescue destination directory")?;tauri::async_runtime::spawn_blocking(move||{let _guard=crate::STORAGE_LOCK.lock().map_err(|_|"数据库操作锁不可用")?;let (app_dir,exe_dir)=crate::storage_move::app_dirs(&app)?;let config=crate::storage_move::config_target(&app_dir,&exe_dir)?;let source=configured_source(&config,&app_dir)?;raw_copy(&source,&dir).map(|p|Some(p.to_string_lossy().into_owned()))}).await.map_err(|e|e.to_string())?}
#[cfg(test)]
mod tests{
 use super::*;
 #[test] fn snapshot_preserves_optional_pdf_path_without_needing_the_file(){
  let dir=std::env::temp_dir().join(format!("nexus-pdf-snapshot-{}",uuid::Uuid::new_v4()));fs::create_dir(&dir).unwrap();
  let source=dir.join("source.sqlite3");v4_source(&source);let c=Connection::open(&source).unwrap();let id=uuid::Uuid::new_v4().to_string();
  let item=json!({"id":id,"title":"示例文献","authors":"A","year":2024,"status":"未读","kind":"论文","noteId":null,"pdfPath":"C:\\Papers\\missing.pdf","createdAt":"2026-01-01T00:00:00Z","updatedAt":"2026-01-01T00:00:00Z"});
  c.execute("INSERT INTO literature(id,data) VALUES(?1,?2)",params![id,item.to_string()]).unwrap();drop(c);
  let snapshot=dir.join("backup.nexus");save(&source,&snapshot).unwrap();assert_eq!(inspect(&snapshot).unwrap()["literature"],1);
  let current=dir.join("current.sqlite3");v4_source(&current);let config=dir.join("config.json");let restored=restore_copy(&snapshot,&hash(&snapshot).unwrap(),&current,&config,&dir).unwrap();
  let restored_conn=Connection::open(&restored).unwrap();let data:String=restored_conn.query_row("SELECT data FROM literature WHERE id=?1",[id],|r|r.get(0)).unwrap();assert_eq!(serde_json::from_str::<Value>(&data).unwrap()["pdfPath"],json!("C:\\Papers\\missing.pdf"));drop(restored_conn);fs::remove_dir_all(dir).unwrap();
 }
 #[test] fn saving_snapshot_refuses_to_overwrite_existing_file(){
  let dir=std::env::temp_dir().join(format!("nexus-no-overwrite-{}",uuid::Uuid::new_v4()));fs::create_dir(&dir).unwrap();
  let source=dir.join("source.sqlite3");v4_source(&source);let target=dir.join("backup.nexus");fs::write(&target,b"existing backup").unwrap();
  assert!(save(&source,&target).unwrap_err().contains("目标文件已存在"));assert_eq!(fs::read(&target).unwrap(),b"existing backup");fs::remove_dir_all(dir).unwrap();
 }
 #[test] fn tampered_snapshot_reports_checksum_before_database_validation(){
  let dir=std::env::temp_dir().join(format!("nexus-checksum-priority-{}",uuid::Uuid::new_v4()));fs::create_dir(&dir).unwrap();
  let source=dir.join("source.sqlite3");v4_source(&source);let snapshot=dir.join("backup.nexus");save(&source,&snapshot).unwrap();
  let mut bytes=fs::read(&snapshot).unwrap();let manifest_len=u32::from_le_bytes(bytes[8..12].try_into().unwrap()) as usize;bytes[12+manifest_len]^=0xff;fs::write(&snapshot,&bytes).unwrap();
  assert!(inspect(&snapshot).unwrap_err().contains("SHA-256 校验失败"));
  let current=dir.join("current.sqlite3");let config=dir.join("config.json");fs::write(&current,b"original").unwrap();fs::write(&config,b"config").unwrap();
  assert!(restore_copy(&snapshot,&hash(&snapshot).unwrap(),&current,&config,&dir).unwrap_err().contains("SHA-256 校验失败"));
  assert_eq!(fs::read(current).unwrap(),b"original");assert_eq!(fs::read(config).unwrap(),b"config");fs::remove_dir_all(dir).unwrap();
 }
 #[test] fn restore_reports_registry_failure_after_successful_switch(){
  let dir=std::env::temp_dir().join(format!("nexus-registry-warning-{}",uuid::Uuid::new_v4()));fs::create_dir(&dir).unwrap();
  let source=dir.join("backup.sqlite3");v4_source(&source);let current=dir.join("current.sqlite3");v4_source(&current);
  let config=dir.join("config.json");fs::write(dir.join(".nexus-restore-artifacts.protected"),b"invalid").unwrap();
  let result=restore_copy_with_protected(&source,&hash(&source).unwrap(),&current,&config,&dir,&[]).unwrap();
  assert!(result.path.exists());assert!(current.exists());assert!(result.warning.is_some());
  let config_value:Value=serde_json::from_slice(&fs::read(config).unwrap()).unwrap();assert_eq!(config_value["databasePath"],result.path.to_string_lossy().as_ref());
  fs::remove_dir_all(dir).unwrap();
 }
 #[test] fn corrupted_registry_does_not_hide_recovery_files(){
  let dir=std::env::temp_dir().join(format!("nexus-registry-report-{}",uuid::Uuid::new_v4()));fs::create_dir(&dir).unwrap();
  let backup=dir.join(format!("nexus-before-restore-{}.nexus",uuid::Uuid::new_v4()));fs::write(&backup,b"retained").unwrap();
  fs::write(dir.join(".nexus-restore-artifacts.protected"),b"corrupt").unwrap();
  let report=restore_artifact_report(&dir).unwrap();assert!(report["registryWarning"].is_string());assert_eq!(report["items"].as_array().unwrap().len(),1);
  assert!(backup.exists());fs::remove_dir_all(dir).unwrap();
 }
 #[test] fn restore_preserves_unregistered_artifacts(){
  let dir=std::env::temp_dir().join(format!("nexus-preserve-unregistered-{}",uuid::Uuid::new_v4()));fs::create_dir(&dir).unwrap();
  let source=dir.join("source.sqlite3");v4_source(&source);let current=dir.join("missing.sqlite3");let config=dir.join("config.json");
  let mut paths=Vec::new();for i in 0..5{let path=dir.join(format!("Nexus-原始救援-user-{i}"));fs::create_dir(&path).unwrap();fs::write(path.join("user-data"),b"preserve").unwrap();paths.push(path);}
  restore_copy(&source,&hash(&source).unwrap(),&current,&config,&dir).unwrap();
  for path in paths{assert_eq!(fs::read(path.join("user-data")).unwrap(),b"preserve");}
  fs::remove_dir_all(dir).unwrap();
 }
 fn v4_source(path:&Path)->(String,String){
  let mut c=Connection::open(path).unwrap();c.execute_batch("CREATE TABLE documents(id TEXT PRIMARY KEY,data TEXT NOT NULL);CREATE TABLE literature(id TEXT PRIMARY KEY,data TEXT NOT NULL);CREATE TABLE settings(key TEXT PRIMARY KEY,value TEXT NOT NULL);INSERT INTO settings VALUES('initialized','1');INSERT INTO settings VALUES('literature_initialized','1');INSERT INTO settings VALUES('workspace.generation','7');PRAGMA user_version=4;").unwrap();crate::history::create_schema_checked(&c).unwrap();
  let id=uuid::Uuid::new_v4().to_string();let value=json!({"id":id,"kind":"document","parentId":null,"title":"历史文档","body":[{"type":"paragraph","content":"历史正文"}],"text":"历史正文","favorite":false,"order":0,"createdAt":"2026-01-01T00:00:00Z","updatedAt":"2026-01-01T00:00:00Z","deletedAt":null,"deletionBatch":null,"revision":3});crate::write_doc(&c,&value,true).unwrap();
  {let tx=c.transaction().unwrap();crate::history::record(&tx,&id,"manual",crate::history::Policy::default()).unwrap();tx.commit().unwrap()}
  drop(c);(id,"历史正文".into())
 }
 #[test] fn version_four_snapshot_preserves_history_and_source_is_unchanged(){
  let dir=std::env::temp_dir().join(format!("nexus-history-snapshot-{}",uuid::Uuid::new_v4()));fs::create_dir(&dir).unwrap();let source=dir.join("source.sqlite3");let out=dir.join("history.nexus");let (id,text)=v4_source(&source);
  let info=save(&source,&out).unwrap();assert_eq!(info["history"],1);assert_eq!(info["checksum"],"verified");let original=fs::read(&out).unwrap();let inspected=inspect(&out).unwrap();assert_eq!(inspected["version"],4);assert_eq!(inspected["history"],1);assert_eq!(inspected["checksum"],"verified");
  let destination=restore_copy(&out,&hash(&out).unwrap(),&dir.join("missing.sqlite3"),&dir.join("config.json"),&dir).unwrap();assert_eq!(fs::read(&out).unwrap(),original);let c=Connection::open_with_flags(&destination,OpenFlags::SQLITE_OPEN_READ_ONLY).unwrap();assert_eq!(c.pragma_query_value(None,"user_version",|r|r.get::<_,i64>(0)).unwrap(),4);assert_eq!(c.query_row("SELECT count(*) FROM document_versions WHERE documentId=?1",[&id],|r|r.get::<_,i64>(0)).unwrap(),1);let body:String=c.query_row("SELECT body FROM document_versions WHERE documentId=?1",[&id],|r|r.get::<_,String>(0)).unwrap();assert!(body.contains(&text));assert_eq!(c.query_row("SELECT value FROM settings WHERE key='workspace.generation'",[],|r|r.get::<_,String>(0)).unwrap(),"8");drop(c);fs::remove_dir_all(dir).unwrap();
 }
 #[test] fn restored_snapshot_history_can_be_previewed_and_restored(){
  let dir=std::env::temp_dir().join(format!("nexus-history-workflow-{}",uuid::Uuid::new_v4()));fs::create_dir(&dir).unwrap();
  let source=dir.join("source.sqlite3");let out=dir.join("backup.nexus");let config=dir.join("storage-location.json");let (id,old_text)=v4_source(&source);
  {
   let mut c=Connection::open(&source).unwrap();
   crate::execute(&mut c,"save",&json!({"id":id,"revision":3,"body":[{"type":"paragraph","content":"更新正文"}],"text":"更新正文","generation":7})).unwrap();
  }
  save(&source,&out).unwrap();let inspection=inspect(&out).unwrap();assert_eq!(inspection["history"],1);
  let destination=restore_copy(&out,inspection["fileHash"].as_str().unwrap(),&source,&config,&dir).unwrap();
  assert_eq!(serde_json::from_slice::<Value>(&fs::read(&config).unwrap()).unwrap()["databasePath"],destination.to_str().unwrap());
  let mut c=Connection::open(&destination).unwrap();let list=crate::execute(&mut c,"history_list",&json!({"documentId":id,"generation":8})).unwrap();
  let version=list[0]["id"].as_str().unwrap();let preview=crate::execute(&mut c,"history_preview",&json!({"documentId":id,"id":version,"generation":8})).unwrap();assert_eq!(preview["text"],old_text);
  assert!(crate::execute(&mut c,"history_restore",&json!({"documentId":id,"id":version,"revision":4,"title":"历史文档","generation":7})).is_err());
  let restored=crate::execute(&mut c,"history_restore",&json!({"documentId":id,"id":version,"revision":4,"title":"历史文档","generation":8})).unwrap();assert_eq!(restored["document"]["text"],old_text);
  assert_eq!(crate::execute(&mut c,"history_list",&json!({"documentId":id,"generation":8})).unwrap().as_array().unwrap().len(),2);
  drop(c);let original=Connection::open(&source).unwrap();assert_eq!(crate::read_doc(&original,&id).unwrap().unwrap()["text"],"更新正文");drop(original);fs::remove_dir_all(dir).unwrap();
 }
 #[test] fn version_four_snapshot_rejects_tampered_history_without_touching_current(){
  let dir=std::env::temp_dir().join(format!("nexus-history-tamper-{}",uuid::Uuid::new_v4()));fs::create_dir(&dir).unwrap();let source=dir.join("source.sqlite3");let (_,_)=v4_source(&source);{let c=Connection::open(&source).unwrap();c.execute("UPDATE document_versions SET body='[{\"type\":\"paragraph\",\"content\":\"tampered\"}]'",[]).unwrap();}assert!(inspect(&source).is_err());let current=dir.join("current.sqlite3");let config=dir.join("config.json");fs::write(&current,b"current-data").unwrap();fs::write(&config,b"current-config").unwrap();let expected=hash(&source).unwrap();let original=fs::read(&source).unwrap();assert!(restore_copy(&source,&expected,&current,&config,&dir).is_err());assert_eq!(fs::read(&current).unwrap(),b"current-data");assert_eq!(fs::read(&config).unwrap(),b"current-config");assert_eq!(fs::read(&source).unwrap(),original);fs::remove_dir_all(dir).unwrap();
 }
 #[test] fn snapshot_without_history_recovers_valid_documents_without_changing_source(){
  let dir=std::env::temp_dir().join(format!("nexus-history-salvage-{}",uuid::Uuid::new_v4()));fs::create_dir(&dir).unwrap();let source=dir.join("source.sqlite3");let out=dir.join("salvage.nexus");let (id,_)=v4_source(&source);
  {let c=Connection::open(&source).unwrap();c.execute("UPDATE document_versions SET text='tampered'",[]).unwrap();}let before=fs::read(&source).unwrap();assert!(save(&source,&dir.join("regular.nexus")).is_err());
  let info=save_impl(&source,&out,true,||Ok(())).unwrap();assert_eq!(info["history"],0);assert_eq!(info["documents"],1);assert_eq!(inspect(&out).unwrap()["checksum"],"verified");assert_eq!(fs::read(&source).unwrap(),before);
  let restored=restore_copy(&out,&hash(&out).unwrap(),&dir.join("missing.sqlite3"),&dir.join("location.json"),&dir).unwrap();let c=Connection::open(&restored).unwrap();assert!(crate::read_doc(&c,&id).unwrap().is_some());assert_eq!(c.query_row("SELECT count(*) FROM document_versions",[],|r|r.get::<_,i64>(0)).unwrap(),0);drop(c);fs::remove_dir_all(dir).unwrap();
 }
 fn reject_snapshot(dir:&Path,path:&Path){
  assert!(inspect(path).is_err(),"inspect accepted {}",path.display());
  let current=dir.join(format!("current-{}.sqlite3",uuid::Uuid::new_v4()));let config=dir.join(format!("config-{}.json",uuid::Uuid::new_v4()));
  assert!(restore_copy(path,&hash(path).unwrap(),&current,&config,dir).is_err(),"restore accepted {}",path.display());
 }
 #[test] fn snapshot_validation_rejects_triggers_views_and_unsafe_schema(){
  let dir=std::env::temp_dir().join(format!("nexus-schema-{}",uuid::Uuid::new_v4()));fs::create_dir(&dir).unwrap();
  let trigger=dir.join("trigger.sqlite3");let c=Connection::open(&trigger).unwrap();c.execute_batch("PRAGMA user_version=3;CREATE TABLE documents(id TEXT PRIMARY KEY,data TEXT NOT NULL);CREATE TABLE literature(id TEXT PRIMARY KEY,data TEXT NOT NULL);CREATE TABLE settings(key TEXT PRIMARY KEY,value TEXT NOT NULL);INSERT INTO settings VALUES('initialized','1');INSERT INTO settings VALUES('literature_initialized','1');CREATE TRIGGER documents_guard AFTER UPDATE ON documents BEGIN UPDATE documents SET data=OLD.data WHERE id=NEW.id; END;").unwrap();drop(c);reject_snapshot(&dir,&trigger);
  let view=dir.join("view.sqlite3");let c=Connection::open(&view).unwrap();c.execute_batch("PRAGMA user_version=3;CREATE TABLE documents(id TEXT PRIMARY KEY,data TEXT NOT NULL);CREATE TABLE literature(id TEXT PRIMARY KEY,data TEXT NOT NULL);CREATE TABLE settings(key TEXT PRIMARY KEY,value TEXT NOT NULL);DROP TABLE documents;CREATE VIEW documents AS SELECT 'id' AS id,'{}' AS data;").unwrap();drop(c);reject_snapshot(&dir,&view);
  let extra=dir.join("extra.sqlite3");let c=Connection::open(&extra).unwrap();c.execute_batch("PRAGMA user_version=3;CREATE TABLE documents(id TEXT PRIMARY KEY,data TEXT NOT NULL,extra TEXT NOT NULL DEFAULT '');CREATE TABLE literature(id TEXT PRIMARY KEY,data TEXT NOT NULL);CREATE TABLE settings(key TEXT PRIMARY KEY,value TEXT NOT NULL);").unwrap();drop(c);reject_snapshot(&dir,&extra);
  let good=dir.join("good.sqlite3");let c=Connection::open(&good).unwrap();c.execute_batch("PRAGMA user_version=3;CREATE TABLE documents(id TEXT PRIMARY KEY,data TEXT NOT NULL);CREATE TABLE literature(id TEXT PRIMARY KEY,data TEXT NOT NULL);CREATE TABLE settings(key TEXT PRIMARY KEY,value TEXT NOT NULL);").unwrap();drop(c);assert!(inspect(&good).is_ok());
  fs::remove_dir_all(dir).unwrap();
 }
 #[test] fn snapshot_validation_rejects_fk_hidden_generated_unique_and_missing_pk(){
  let dir=std::env::temp_dir().join(format!("nexus-schema-extra-{}",uuid::Uuid::new_v4()));fs::create_dir(&dir).unwrap();
  let base="PRAGMA user_version=3;CREATE TABLE literature(id TEXT PRIMARY KEY,data TEXT NOT NULL);CREATE TABLE settings(key TEXT PRIMARY KEY,value TEXT NOT NULL);";
  let fk_column=dir.join("fk-column.sqlite3");let c=Connection::open(&fk_column).unwrap();c.execute_batch(&format!("{base}CREATE TABLE documents(id TEXT PRIMARY KEY,data TEXT NOT NULL REFERENCES parent(id));")).unwrap();drop(c);reject_snapshot(&dir,&fk_column);
  let fk_newline=dir.join("fk-newline.sqlite3");let c=Connection::open(&fk_newline).unwrap();c.execute_batch(&format!("{base}CREATE TABLE documents(id TEXT PRIMARY KEY,data TEXT NOT NULL,\nFOREIGN\nKEY(data) REFERENCES parent(id));")).unwrap();drop(c);reject_snapshot(&dir,&fk_newline);
  let hidden=dir.join("hidden.sqlite3");let c=Connection::open(&hidden).unwrap();c.execute_batch(&format!("{base}CREATE TABLE documents(id TEXT PRIMARY KEY,data TEXT NOT NULL,evil TEXT GENERATED ALWAYS AS ('x') STORED);")).unwrap();drop(c);reject_snapshot(&dir,&hidden);
  let unique=dir.join("unique.sqlite3");let c=Connection::open(&unique).unwrap();c.execute_batch(&format!("{base}CREATE TABLE documents(id TEXT PRIMARY KEY,data TEXT NOT NULL);CREATE UNIQUE INDEX one_row ON documents(data);")).unwrap();drop(c);reject_snapshot(&dir,&unique);
  let no_pk=dir.join("no-pk.sqlite3");let c=Connection::open(&no_pk).unwrap();c.execute_batch(&format!("{base}CREATE TABLE documents(id TEXT,data TEXT NOT NULL);")).unwrap();drop(c);reject_snapshot(&dir,&no_pk);
  fs::remove_dir_all(dir).unwrap();
 }
 #[test] fn snapshot_validation_rejects_check_partial_index_and_extra_table_fk(){
  let dir=std::env::temp_dir().join(format!("nexus-schema-check-{}",uuid::Uuid::new_v4()));fs::create_dir(&dir).unwrap();
  let base="PRAGMA user_version=3;CREATE TABLE literature(id TEXT PRIMARY KEY,data TEXT NOT NULL);CREATE TABLE settings(key TEXT PRIMARY KEY,value TEXT NOT NULL);";
  let check=dir.join("check.sqlite3");let c=Connection::open(&check).unwrap();c.execute_batch(&format!("{base}CREATE TABLE documents(id TEXT PRIMARY KEY,data TEXT NOT NULL CHECK(id='a'));")).unwrap();drop(c);reject_snapshot(&dir,&check);
  let partial=dir.join("partial.sqlite3");v4_source(&partial);{let c=Connection::open(&partial).unwrap();c.execute_batch("DROP INDEX document_versions_document_created;CREATE INDEX document_versions_document_created ON document_versions(documentId,createdAt) WHERE reason='manual';").unwrap();}reject_snapshot(&dir,&partial);
  let extra_fk=dir.join("extra-fk.sqlite3");let (doc_id,_)=v4_source(&extra_fk);{let c=Connection::open(&extra_fk).unwrap();c.execute("CREATE TABLE blocker(doc_id TEXT REFERENCES documents(id))",[]).unwrap();c.execute("INSERT INTO blocker VALUES(?1)",[doc_id]).unwrap();}reject_snapshot(&dir,&extra_fk);
  fs::remove_dir_all(dir).unwrap();
 }
 #[test] fn check_keyword_tokenizer_ignores_strings_identifiers_and_comments(){
  assert!(contains_sql_keyword("CREATE TABLE x(a TEXT CHECK(a <> ''))","CHECK"));
  assert!(!contains_sql_keyword("CREATE TABLE x(a TEXT DEFAULT 'CHECK')","CHECK"));
  assert!(!contains_sql_keyword("CREATE TABLE x(\"CHECK\" TEXT)","CHECK"));
  assert!(!contains_sql_keyword("CREATE TABLE x(`CHECK` TEXT)","CHECK"));
  assert!(!contains_sql_keyword("CREATE TABLE x([CHECK] TEXT)","CHECK"));
  assert!(!contains_sql_keyword("-- CHECK\nCREATE TABLE x(a TEXT)","CHECK"));
  assert!(!contains_sql_keyword("/* CHECK */ CREATE TABLE x(a TEXT)","CHECK"));
 }
 #[test] fn snapshot_roundtrip_and_tamper_detection(){let dir=std::env::temp_dir().join(format!("nexus-snapshot-{}",uuid::Uuid::new_v4()));fs::create_dir(&dir).unwrap();let source=dir.join("source.sqlite3");let out=dir.join("backup.nexus");let c=Connection::open(&source).unwrap();c.execute_batch("PRAGMA journal_mode=WAL; PRAGMA user_version=3; CREATE TABLE documents(id TEXT PRIMARY KEY,data TEXT NOT NULL); CREATE TABLE literature(id TEXT PRIMARY KEY,data TEXT NOT NULL); CREATE TABLE settings(key TEXT PRIMARY KEY,value TEXT NOT NULL); INSERT INTO settings VALUES('initialized','1'); INSERT INTO settings VALUES('literature_initialized','1');").unwrap();let id=uuid::Uuid::new_v4().to_string();let doc=json!({"id":id,"parentId":null,"title":"WAL 中的文档","body":[],"text":"","favorite":false,"order":0,"createdAt":"2026-01-01T00:00:00Z","updatedAt":"2026-01-01T00:00:00Z","deletedAt":null,"deletionBatch":null,"revision":0});c.execute("INSERT INTO documents(id,data) VALUES(?1,?2)",params![id,doc.to_string()]).unwrap();assert!(sidecar(&source,"-wal").exists());let info=save(&source,&out).unwrap();assert_eq!(info["checksum"],"verified");assert_eq!(info["documents"],1);assert_eq!(inspect(&out).unwrap()["version"],3);let mut f=OpenOptions::new().append(true).open(&out).unwrap();f.write_all(b"x").unwrap();drop(f);assert!(inspect(&out).is_err());drop(c);fs::remove_dir_all(dir).unwrap();}
 #[test] fn restore_copies_and_preserves_original_and_preferences(){
  let dir=std::env::temp_dir().join(format!("nexus-restore-{}",uuid::Uuid::new_v4()));fs::create_dir(&dir).unwrap();let source=dir.join("backup.sqlite3");let current=dir.join("current.sqlite3");let config=dir.join("storage-location.json");
  for (path,version,theme) in [(&source,2,"light"),(&current,3,"dark")]{let c=Connection::open(path).unwrap();c.execute_batch("CREATE TABLE documents(id TEXT PRIMARY KEY,data TEXT NOT NULL);CREATE TABLE literature(id TEXT PRIMARY KEY,data TEXT NOT NULL);CREATE TABLE settings(key TEXT PRIMARY KEY,value TEXT NOT NULL);INSERT INTO settings VALUES('initialized','1');INSERT INTO settings VALUES('literature_initialized','1');INSERT INTO settings VALUES('workspace.generation','4');INSERT INTO settings VALUES('backup.lastCompletedAt','old');INSERT INTO settings VALUES('history.errors','{\"doc\":\"stale\"}');").unwrap();c.pragma_update(None,"user_version",version).unwrap();c.execute("INSERT INTO settings VALUES('theme',?1)",[theme]).unwrap();drop(c)}
  let original=fs::read(&source).unwrap();let before=fs::read(&current).unwrap();let expected=hash(&source).unwrap();let destination=restore_copy(&source,&expected,&current,&config,&dir).unwrap();assert_eq!(fs::read(&source).unwrap(),original);assert_eq!(fs::read(&current).unwrap(),before);let metadata:Value=serde_json::from_slice(&fs::read(&config).unwrap()).unwrap();assert_eq!(metadata["previousDatabase"],current.to_str().unwrap());let backup=PathBuf::from(metadata["preRestoreBackup"].as_str().unwrap());assert_eq!(inspect(&backup).unwrap()["checksum"],"verified");let c=Connection::open(&destination).unwrap();assert_eq!(c.pragma_query_value(None,"user_version",|r|r.get::<_,i64>(0)).unwrap(),4);assert_eq!(c.query_row("SELECT value FROM settings WHERE key='theme'",[],|r|r.get::<_,String>(0)).unwrap(),"dark");assert_eq!(c.query_row("SELECT value FROM settings WHERE key='workspace.generation'",[],|r|r.get::<_,String>(0)).unwrap(),"5");assert!(c.query_row("SELECT value FROM settings WHERE key='backup.lastCompletedAt'",[],|r|r.get::<_,String>(0)).is_err());assert!(c.query_row("SELECT value FROM settings WHERE key='history.errors'",[],|r|r.get::<_,String>(0)).is_err());drop(c);fs::remove_dir_all(dir).unwrap();
 }
 #[test] fn failed_restore_keeps_current_and_config(){let dir=std::env::temp_dir().join(format!("nexus-restore-{}",uuid::Uuid::new_v4()));fs::create_dir(&dir).unwrap();let source=dir.join("backup.sqlite3");let current=dir.join("current.sqlite3");let config=dir.join("location.json");fs::write(&source,b"corrupt").unwrap();fs::write(&current,b"existing-data").unwrap();fs::write(&config,b"existing-config").unwrap();assert!(restore_copy(&source,&hash(&source).unwrap(),&current,&config,&dir).is_err());assert_eq!(fs::read(&current).unwrap(),b"existing-data");assert_eq!(fs::read(&config).unwrap(),b"existing-config");fs::remove_dir_all(dir).unwrap();}
 #[test] fn restore_rescues_corrupt_current_before_switching(){
  let dir=std::env::temp_dir().join(format!("nexus-restore-rescue-{}",uuid::Uuid::new_v4()));fs::create_dir(&dir).unwrap();let source=dir.join("source.sqlite3");let current=dir.join("current.sqlite3");let config=dir.join("storage-location.json");v4_source(&source);fs::write(&current,b"broken-current").unwrap();
  restore_copy(&source,&hash(&source).unwrap(),&current,&config,&dir).unwrap();let metadata:Value=serde_json::from_slice(&fs::read(&config).unwrap()).unwrap();let backup=PathBuf::from(metadata["preRestoreBackup"].as_str().unwrap());assert_eq!(fs::read(backup.join("nexus.sqlite3")).unwrap(),b"broken-current");assert_eq!(metadata["previousDatabase"],current.to_str().unwrap());fs::remove_dir_all(dir).unwrap();
 }
 #[test] fn previous_database_can_be_reviewed_and_restored_as_a_copy(){
  let dir=std::env::temp_dir().join(format!("nexus-previous-{}",uuid::Uuid::new_v4()));fs::create_dir(&dir).unwrap();let previous=dir.join("previous.sqlite3");let source=dir.join("snapshot.sqlite3");let config=dir.join("storage-location.json");let (id,_)=v4_source(&previous);v4_source(&source);
  let current=restore_copy(&source,&hash(&source).unwrap(),&previous,&config,&dir).unwrap();assert_eq!(previous_source(&config,&current).unwrap(),previous);let info=inspect(&previous).unwrap();
  let restored=restore_copy(&previous,info["fileHash"].as_str().unwrap(),&current,&config,&dir).unwrap();assert_ne!(restored,previous);let c=Connection::open_with_flags(&restored,OpenFlags::SQLITE_OPEN_READ_ONLY).unwrap();assert!(crate::read_doc(&c,&id).unwrap().is_some());drop(c);assert_eq!(previous_source(&config,&restored).unwrap(),current);
  fs::remove_dir_all(dir).unwrap();
 }
 #[test] fn missing_current_database_can_still_be_resolved_for_restore_commands(){
  let dir=std::env::temp_dir().join(format!("nexus-missing-current-{}",uuid::Uuid::new_v4()));fs::create_dir(&dir).unwrap();let missing=dir.join("missing.sqlite3");let config=dir.join("storage-location.json");fs::write(&config,serde_json::to_vec(&json!({"databasePath":missing})).unwrap()).unwrap();
  assert_eq!(configured_source_allow_missing(&config,&dir).unwrap(),missing);
  let previous=dir.join("previous.sqlite3");let (id,_)=v4_source(&previous);fs::write(&config,serde_json::to_vec(&json!({"databasePath":missing,"previousDatabase":previous})).unwrap()).unwrap();
  assert_eq!(previous_source(&config,&missing).unwrap(),previous);let restored=restore_copy(&previous,&hash(&previous).unwrap(),&missing,&config,&dir).unwrap();let c=Connection::open_with_flags(&restored,OpenFlags::SQLITE_OPEN_READ_ONLY).unwrap();assert!(crate::read_doc(&c,&id).unwrap().is_some());drop(c);assert!(!missing.exists());assert_eq!(serde_json::from_slice::<Value>(&fs::read(&config).unwrap()).unwrap()["previousDatabase"],json!(missing.to_string_lossy()));
  fs::remove_dir_all(dir).unwrap();
 }
 #[test] fn restores_version_one_without_literature_table(){let dir=std::env::temp_dir().join(format!("nexus-old-{}",uuid::Uuid::new_v4()));fs::create_dir(&dir).unwrap();let source=dir.join("old.sqlite3");let c=Connection::open(&source).unwrap();c.execute_batch("PRAGMA user_version=1; CREATE TABLE documents(id TEXT PRIMARY KEY,data TEXT NOT NULL);CREATE TABLE settings(key TEXT PRIMARY KEY,value TEXT NOT NULL); INSERT INTO settings VALUES('initialized','1');").unwrap();drop(c);assert_eq!(inspect(&source).unwrap()["literature"],0);let result=restore_copy(&source,&hash(&source).unwrap(),&dir.join("missing.sqlite3"),&dir.join("config.json"),&dir).unwrap();let c=Connection::open(&result).unwrap();assert_eq!(c.pragma_query_value(None,"user_version",|r|r.get::<_,i64>(0)).unwrap(),4);assert_eq!(c.query_row("SELECT count(*) FROM literature",[],|r|r.get::<_,i64>(0)).unwrap(),0);drop(c);fs::remove_dir_all(dir).unwrap();}
 #[test] fn failed_config_switch_preserves_current(){let dir=std::env::temp_dir().join(format!("nexus-switch-{}",uuid::Uuid::new_v4()));fs::create_dir(&dir).unwrap();let source=dir.join("source.sqlite3");let current=dir.join("current.sqlite3");let config=dir.join("config-directory");fs::create_dir(&config).unwrap();let c=Connection::open(&source).unwrap();c.execute_batch("PRAGMA user_version=3; CREATE TABLE documents(id TEXT PRIMARY KEY,data TEXT NOT NULL);CREATE TABLE literature(id TEXT PRIMARY KEY,data TEXT NOT NULL);CREATE TABLE settings(key TEXT PRIMARY KEY,value TEXT NOT NULL);INSERT INTO settings VALUES('initialized','1');INSERT INTO settings VALUES('literature_initialized','1');").unwrap();drop(c);fs::write(&current,b"preserve").unwrap();assert!(restore_copy(&source,&hash(&source).unwrap(),&current,&config,&dir).is_err());assert_eq!(fs::read(&current).unwrap(),b"preserve");assert!(config.is_dir());assert!(!fs::read_dir(&dir).unwrap().any(|e|e.unwrap().file_name().to_string_lossy().starts_with("nexus-restored-")));fs::remove_dir_all(dir).unwrap();}
 #[test] fn raw_rescue_preserves_corrupt_bytes_and_sidecars(){let dir=std::env::temp_dir().join(format!("nexus-raw-{}",uuid::Uuid::new_v4()));fs::create_dir(&dir).unwrap();let source=dir.join("source.sqlite3");fs::write(&source,b"broken-db").unwrap();fs::write(sidecar(&source,"-wal"),b"wal-bytes").unwrap();fs::write(sidecar(&source,"-shm"),b"shm-bytes").unwrap();let dest=raw_copy(&source,&dir).unwrap();assert_eq!(fs::read(dest.join("nexus.sqlite3")).unwrap(),b"broken-db");assert_eq!(fs::read(dest.join("nexus.sqlite3-wal")).unwrap(),b"wal-bytes");assert_eq!(fs::read(dest.join("nexus.sqlite3-shm")).unwrap(),b"shm-bytes");assert_eq!(fs::read(&source).unwrap(),b"broken-db");fs::remove_dir_all(dir).unwrap();}
 #[test] fn config_referenced_paths_covers_both_configs_and_last_location(){
  let dir=std::env::temp_dir().join(format!("nexus-config-refs-{}",uuid::Uuid::new_v4()));let app=dir.join("app");let exe=dir.join("bin");std::fs::create_dir_all(&app).unwrap();std::fs::create_dir_all(&exe).unwrap();
  let current=dir.join("nexus-restored-current.sqlite3");let previous=dir.join("nexus-restored-previous.sqlite3");let backup=dir.join("nexus-before-restore-old.nexus");let portable=dir.join("portable.sqlite3");
  std::fs::write(exe.join("storage-location.json"),serde_json::to_vec(&json!({"databasePath":portable})).unwrap()).unwrap();
  std::fs::write(app.join("storage-location.json"),serde_json::to_vec(&json!({"databasePath":current,"previousDatabase":previous,"preRestoreBackup":backup})).unwrap()).unwrap();
  std::fs::write(app.join(".nexus-last-location.json"),serde_json::to_vec(&json!({"databasePath":current})).unwrap()).unwrap();
  let paths=config_referenced_paths(&app,&exe);for path in [&current,&previous,&backup,&portable]{assert!(paths.iter().any(|item|item==path),"missing {}",path.display())}
  std::fs::remove_dir_all(dir).unwrap();
 }
 #[test] fn restore_wal_mode_source_carries_all_staged_changes(){let dir=std::env::temp_dir().join(format!("nexus-wal-{}",uuid::Uuid::new_v4()));fs::create_dir(&dir).unwrap();let source=dir.join("wal.sqlite3");let c=Connection::open(&source).unwrap();c.execute_batch("PRAGMA journal_mode=WAL;PRAGMA user_version=3;CREATE TABLE documents(id TEXT PRIMARY KEY,data TEXT NOT NULL);CREATE TABLE literature(id TEXT PRIMARY KEY,data TEXT NOT NULL);CREATE TABLE settings(key TEXT PRIMARY KEY,value TEXT NOT NULL);INSERT INTO settings VALUES('initialized','1');INSERT INTO settings VALUES('literature_initialized','1');INSERT INTO settings VALUES('workspace.generation','2');").unwrap();drop(c);let out=restore_copy(&source,&hash(&source).unwrap(),&dir.join("missing.sqlite3"),&dir.join("config.json"),&dir).unwrap();let c=Connection::open_with_flags(&out,OpenFlags::SQLITE_OPEN_READ_ONLY).unwrap();assert_eq!(c.query_row("SELECT value FROM settings WHERE key='workspace.generation'",[],|r|r.get::<_,String>(0)).unwrap(),"3");drop(c);assert!(!sidecar(&out,"-wal").exists());fs::remove_dir_all(dir).unwrap();}
 #[test] fn snapshot_over_fifty_mebibytes_roundtrips(){let dir=std::env::temp_dir().join(format!("nexus-large-{}",uuid::Uuid::new_v4()));fs::create_dir(&dir).unwrap();let source=dir.join("large.sqlite3");let out=dir.join("large.nexus");let c=Connection::open(&source).unwrap();c.execute_batch("PRAGMA user_version=3;CREATE TABLE documents(id TEXT PRIMARY KEY,data TEXT NOT NULL);CREATE TABLE literature(id TEXT PRIMARY KEY,data TEXT NOT NULL);CREATE TABLE settings(key TEXT PRIMARY KEY,value TEXT NOT NULL);CREATE TABLE payload(content BLOB);INSERT INTO settings VALUES('initialized','1');INSERT INTO settings VALUES('literature_initialized','1');INSERT INTO payload VALUES(zeroblob(53477376));").unwrap();drop(c);assert!(save(&source,&out).is_ok());assert!(fs::metadata(&out).unwrap().len()>50*1024*1024);assert_eq!(inspect(&out).unwrap()["checksum"],"verified");let restored=restore_copy(&out,&hash(&out).unwrap(),&dir.join("missing.sqlite3"),&dir.join("config.json"),&dir).unwrap();let c=Connection::open_with_flags(&restored,OpenFlags::SQLITE_OPEN_READ_ONLY).unwrap();assert_eq!(c.query_row("SELECT length(content) FROM payload",[],|r|r.get::<_,i64>(0)).unwrap(),53477376);drop(c);fs::remove_dir_all(dir).unwrap();}
 #[test] fn restore_rejects_current_database_in_use(){use std::os::windows::fs::OpenOptionsExt;let dir=std::env::temp_dir().join(format!("nexus-busy-{}",uuid::Uuid::new_v4()));fs::create_dir(&dir).unwrap();let source=dir.join("backup.sqlite3");let current=dir.join("current.sqlite3");let config=dir.join("config.json");let c=Connection::open(&source).unwrap();c.execute_batch("PRAGMA user_version=3;CREATE TABLE documents(id TEXT PRIMARY KEY,data TEXT NOT NULL);CREATE TABLE literature(id TEXT PRIMARY KEY,data TEXT NOT NULL);CREATE TABLE settings(key TEXT PRIMARY KEY,value TEXT NOT NULL);INSERT INTO settings VALUES('initialized','1');INSERT INTO settings VALUES('literature_initialized','1');").unwrap();drop(c);fs::write(&current,b"current").unwrap();fs::write(&config,b"original").unwrap();let _held=OpenOptions::new().read(true).share_mode(0).open(&current).unwrap();assert!(restore_copy(&source,&hash(&source).unwrap(),&current,&config,&dir).is_err());assert_eq!(fs::read(&config).unwrap(),b"original");drop(_held);assert_eq!(fs::read(&current).unwrap(),b"current");fs::remove_dir_all(dir).unwrap();}
 #[test] fn inspection_refuses_file_open_elsewhere(){use std::os::windows::fs::OpenOptionsExt;let dir=std::env::temp_dir().join(format!("nexus-lock-{}",uuid::Uuid::new_v4()));fs::create_dir(&dir).unwrap();let source=dir.join("snapshot.sqlite3");let c=Connection::open(&source).unwrap();c.execute_batch("PRAGMA user_version=3;CREATE TABLE documents(id TEXT PRIMARY KEY,data TEXT NOT NULL);CREATE TABLE literature(id TEXT PRIMARY KEY,data TEXT NOT NULL);CREATE TABLE settings(key TEXT PRIMARY KEY,value TEXT NOT NULL);").unwrap();drop(c);let held=OpenOptions::new().read(true).share_mode(0).open(&source).unwrap();assert!(inspect(&source).is_err());drop(held);assert!(inspect(&source).is_ok());fs::remove_dir_all(dir).unwrap();}
 #[test] fn concurrent_write_aborts_snapshot_without_output(){let dir=std::env::temp_dir().join(format!("nexus-race-{}",uuid::Uuid::new_v4()));fs::create_dir(&dir).unwrap();let source=dir.join("source.sqlite3");let out=dir.join("backup.nexus");let c=Connection::open(&source).unwrap();c.execute_batch("PRAGMA journal_mode=WAL;PRAGMA user_version=3;CREATE TABLE documents(id TEXT PRIMARY KEY,data TEXT NOT NULL);CREATE TABLE literature(id TEXT PRIMARY KEY,data TEXT NOT NULL);CREATE TABLE settings(key TEXT PRIMARY KEY,value TEXT NOT NULL);INSERT INTO settings VALUES('initialized','1');INSERT INTO settings VALUES('literature_initialized','1');").unwrap();drop(c);let r=save_with_hook(&source,&out,||{let other=Connection::open(&source).unwrap();other.execute("INSERT INTO settings VALUES('other','change')",[]).unwrap();Ok(())});assert!(r.is_err());assert!(!out.exists());let c=Connection::open(&source).unwrap();assert_eq!(c.query_row("SELECT value FROM settings WHERE key='other'",[],|r|r.get::<_,String>(0)).unwrap(),"change");drop(c);fs::remove_dir_all(dir).unwrap();}
 #[test] fn rejects_future_version(){let dir=std::env::temp_dir().join(format!("nexus-future-{}",uuid::Uuid::new_v4()));fs::create_dir(&dir).unwrap();let source=dir.join("future.sqlite3");let c=Connection::open(&source).unwrap();c.execute_batch("PRAGMA user_version=999; CREATE TABLE documents(id TEXT,data TEXT);CREATE TABLE literature(id TEXT,data TEXT);CREATE TABLE settings(key TEXT,value TEXT);").unwrap();drop(c);assert!(inspect(&source).is_err());fs::remove_dir_all(dir).unwrap();}
 #[test] fn ordinary_database_has_no_manifest(){let dir=std::env::temp_dir().join(format!("nexus-snapshot-{}",uuid::Uuid::new_v4()));fs::create_dir(&dir).unwrap();let source=dir.join("source.sqlite3");let c=Connection::open(&source).unwrap();c.execute_batch("PRAGMA user_version=3; CREATE TABLE documents(id TEXT PRIMARY KEY,data TEXT NOT NULL); CREATE TABLE literature(id TEXT PRIMARY KEY,data TEXT NOT NULL); CREATE TABLE settings(key TEXT PRIMARY KEY,value TEXT NOT NULL);").unwrap();drop(c);assert_eq!(inspect(&source).unwrap()["checksum"],"unavailable");fs::remove_dir_all(dir).unwrap();}
}
