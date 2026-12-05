use rusqlite::{params, Connection, OpenFlags, OptionalExtension, TransactionBehavior};
use serde_json::{json, Value};
use std::{collections::{HashMap,HashSet,BTreeSet}, io::Write, time::Duration};
mod storage_move;
mod tree_export;
mod pdf_link;
mod snapshot;
mod history;
mod artifact_registry;
#[cfg_attr(not(feature="test-isolation"),allow(dead_code))]
mod isolation;
static STORAGE_LOCK:std::sync::Mutex<()>=std::sync::Mutex::new(());

fn str_field<'a>(v: &'a Value, key: &str) -> Result<&'a str, String> {
    v.get(key).and_then(Value::as_str).ok_or_else(|| format!("missing {key}"))
}
fn read_doc(conn: &Connection, id: &str) -> Result<Option<Value>, String> {
    let raw: Option<String> = conn.query_row("SELECT data FROM documents WHERE id=?1", [id], |r| r.get(0)).optional().map_err(|e| e.to_string())?;
    raw.map(|s| {let value:Value=serde_json::from_str(&s).map_err(|e|e.to_string())?;if value["id"].as_str()!=Some(id){return Err("数据库记录 ID 不一致".into())}Ok(value)}).transpose()
}
fn all_docs(conn:&Connection)->Result<Vec<Value>,String>{
 let mut stmt=conn.prepare("SELECT id,data FROM documents").map_err(|e|e.to_string())?;
 let rows=stmt.query_map([],|r|Ok((r.get::<_,String>(0)?,r.get::<_,String>(1)?))).map_err(|e|e.to_string())?;
 rows.map(|r|{let (id,raw)=r.map_err(|e|e.to_string())?;let value:Value=serde_json::from_str(&raw).map_err(|e|e.to_string())?;if value["id"].as_str()!=Some(id.as_str()){return Err("数据库记录 ID 不一致".into())}Ok(value)}).collect()
}
fn all_docs_meta(conn:&Connection)->Result<Vec<Value>,String>{
 let mut stmt=conn.prepare("SELECT id,data FROM documents").map_err(|e|e.to_string())?;
 let rows=stmt.query_map([],|r|Ok((r.get::<_,String>(0)?,r.get::<_,String>(1)?))).map_err(|e|e.to_string())?;
 let mut result=Vec::new();
 for row in rows{let (id,raw)=row.map_err(|e|e.to_string())?;let mut value:Value=serde_json::from_str(&raw).map_err(|e|e.to_string())?;if value["id"].as_str()!=Some(id.as_str()){return Err("数据库记录 ID 不一致".into())}value["links"]=json!(references(&value["body"]));value["body"]=json!([]);result.push(value)}
 Ok(result)
}

pub(crate) fn write_doc(conn:&Connection, doc:&Value, insert:bool)->Result<(),String>{
    let id=str_field(doc,"id")?; uuid::Uuid::parse_str(id).map_err(|e|e.to_string())?;
    let data=serde_json::to_string(doc).map_err(|e|e.to_string())?;
    let sql=if insert {"INSERT INTO documents(id,data) VALUES (?1,?2)"} else {"UPDATE documents SET data=?2 WHERE id=?1"};
    if conn.execute(sql,params![id,data]).map_err(|e|e.to_string())? != 1 {return Err("文档不存在".into())} Ok(())
}
fn extract_references(value:&Value,ids:&mut BTreeSet<String>){match value{Value::Array(items)=>for item in items{extract_references(item,ids)},Value::Object(map)=>{if map.get("type").and_then(Value::as_str)==Some("docRef"){if let Some(id)=map.get("props").and_then(|p|p.get("targetId")).and_then(Value::as_str){ids.insert(id.to_owned());}}for v in map.values(){extract_references(v,ids)}},_=>{}}}
fn references(body:&Value)->Vec<String>{let mut ids=BTreeSet::new();extract_references(body,&mut ids);ids.into_iter().collect()}
fn sanitize_missing_references(value:&mut Value,valid_ids:&HashSet<String>){
    match value{
        Value::Array(items)=>for item in items.iter_mut(){
            let missing=item.get("type").and_then(Value::as_str)==Some("docRef")&&item.get("props").and_then(|p|p.get("targetId")).and_then(Value::as_str).is_none_or(|id|!valid_ids.contains(id));
            if missing{let label=item.get("props").and_then(|p|p.get("label")).and_then(Value::as_str).unwrap_or("未命名引用");*item=json!({"type":"text","text":format!("[[{label}]]（引用目标不可用）"),"styles":{}})}else{sanitize_missing_references(item,valid_ids)}
        },
        Value::Object(map)=>for item in map.values_mut(){sanitize_missing_references(item,valid_ids)},
        _=>{}
    }
}
fn validate_custom_nodes(value:&Value)->Result<(),String>{
 let mut stack=vec![(value,0usize)];while let Some((node,depth))=stack.pop(){if depth>150{return Err("正文嵌套过深".into())}match node{Value::Array(items)=>for item in items{stack.push((item,depth+1))},Value::Object(map)=>{match map.get("type").and_then(Value::as_str){Some("docRef")=>{let props=map.get("props").ok_or("文档引用格式无效")?;uuid::Uuid::parse_str(str_field(props,"targetId")?).map_err(|e|e.to_string())?;str_field(props,"label")?;},Some("formula")|Some("inlineMath")=>{let props=map.get("props").ok_or("公式格式无效")?;str_field(props,"latex")?;},_=>{}}for v in map.values(){stack.push((v,depth+1))}},_=>{}}}Ok(())
}
fn validate_inline(value:&Value)->Result<(),String>{
 if value.is_string(){return Ok(())}let items=value.as_array().ok_or("正文行内内容无效")?;for item in items{if item.is_string(){continue}let kind=str_field(item,"type")?;match kind{"text"=>{str_field(item,"text")?;if let Some(styles)=item.get("styles"){if !styles.is_object(){return Err("文字样式无效".into())}}},"link"=>{str_field(item,"href")?;validate_inline(item.get("content").ok_or("链接内容无效")?)?},"docRef"|"inlineMath"=>{},_=>return Err("行内类型无效".into())}}Ok(())
}
fn validate_blocks(value:&Value,depth:usize)->Result<(),String>{
 if depth>100{return Err("正文嵌套过深".into())}let blocks=value.as_array().ok_or("正文块无效")?;for block in blocks{let kind=str_field(block,"type")?;if !["paragraph","heading","bulletListItem","numberedListItem","checkListItem","toggleListItem","quote","codeBlock","divider","table","image","file","audio","video","formula"].contains(&kind){return Err("正文块类型无效".into())}if let Some(props)=block.get("props"){if !props.is_object(){return Err("正文块属性无效".into())}}if let Some(id)=block.get("id"){if id.as_str().is_none_or(str::is_empty){return Err("正文块 ID 无效".into())}}
 if kind=="table"{let table=block.get("content").ok_or("表格无效")?;if table["type"]!="tableContent"{return Err("表格格式无效".into())}let rows=table["rows"].as_array().filter(|x|!x.is_empty()).ok_or("表格行无效")?;for row in rows{let cells=row["cells"].as_array().filter(|x|!x.is_empty()).ok_or("表格单元格无效")?;for cell in cells{if cell.get("type").and_then(Value::as_str)==Some("tableCell"){if let Some(content)=cell.get("content"){validate_inline(content)?}}else{validate_inline(cell)?}}}}else if ["paragraph","heading","bulletListItem","numberedListItem","checkListItem","toggleListItem","quote","codeBlock"].contains(&kind){if let Some(content)=block.get("content"){validate_inline(content)?}}
 if let Some(children)=block.get("children"){validate_blocks(children,depth+1)?}}
 Ok(())
}
fn is_folder(doc:&Value)->bool{doc.get("kind").and_then(Value::as_str)==Some("folder")}
pub(crate) fn repair_document_relations(docs:&mut [Value])->Vec<String>{
    let deleted:HashMap<String,bool>=docs.iter().filter_map(|d|d.get("id").and_then(Value::as_str).map(|id|(id.to_owned(),!d["deletedAt"].is_null()))).collect();
    let mut repairs=Vec::new();
    for doc in docs.iter_mut(){
        let title=doc.get("title").and_then(Value::as_str).unwrap_or("未命名").to_owned();
        if !doc["deletedAt"].is_null(){
            if let Some(parent)=doc.get("parentId").and_then(Value::as_str).map(str::to_owned){
                if !deleted.contains_key(&parent){
                    if doc.get("orphanedParentId").is_none_or(|value|value.is_null()){doc["orphanedParentId"]=json!(parent)}
                    doc["parentId"]=Value::Null;
                    repairs.push(format!("已清除回收站文档“{title}”的缺失父节点"));
                }
            }
            continue
        }
        if doc.get("orphanedParentId").is_some_and(|value|!value.is_null()){
            doc["orphanedParentId"]=Value::Null;
            repairs.push(format!("已清除活跃文档“{title}”的旧父节点标记"));
        }
        if let Some(parent)=doc.get("parentId").and_then(Value::as_str).map(str::to_owned){
            match deleted.get(&parent){
                None=>{doc["parentId"]=Value::Null;doc["orphanedParentId"]=Value::Null;repairs.push(format!("已将“{title}”提升到顶层：父节点不存在"));}
                Some(true)=>{doc["parentId"]=Value::Null;doc["orphanedParentId"]=Value::Null;repairs.push(format!("已将“{title}”提升到顶层：父节点已在回收站"));}
                Some(false)=>{}
            }
        }
    }
    repairs
}
pub(crate) fn write_repair_report(conn:&Connection,repairs:&[String])->Result<(),String>{
    if repairs.is_empty(){return Ok(())}
    let details:Vec<&str>=repairs.iter().take(20).map(String::as_str).collect();
    let value=json!({"count":repairs.len(),"at":timestamp(),"details":details});
    let encoded=serde_json::to_string(&value).map_err(|e|e.to_string())?;
    conn.execute("INSERT INTO settings(key,value) VALUES('data.repairReport',?1) ON CONFLICT(key) DO UPDATE SET value=excluded.value",[encoded]).map_err(|e|e.to_string())?;
    Ok(())
}
pub(crate) fn ensure_relation_repair_marker(conn:&Connection)->Result<(),String>{
    conn.execute("INSERT INTO settings(key,value) VALUES('data.relationRepairVersion','1') ON CONFLICT(key) DO NOTHING",[]).map_err(|e|e.to_string())?;Ok(())
}
fn repair_stored_relations(conn:&Connection)->Result<(),String>{
    let done:bool=conn.query_row("SELECT EXISTS(SELECT 1 FROM settings WHERE key='data.relationRepairVersion')",[],|r|r.get(0)).map_err(|e|e.to_string())?;
    if done{return Ok(())}
    let mut docs=all_docs(conn)?;
    let repairs=repair_document_relations(&mut docs);
    if !repairs.is_empty(){for doc in &docs{write_doc(conn,doc,false)?}write_repair_report(conn,&repairs)?;}
    ensure_relation_repair_marker(conn)
}
fn workspace_generation(conn:&Connection)->Result<u64,String>{
    let value:Option<String>=conn.query_row("SELECT value FROM settings WHERE key='workspace.generation'",[],|r|r.get(0)).optional().map_err(|e|e.to_string())?;
    Ok(value.and_then(|v|v.parse::<u64>().ok()).filter(|v|*v>0).unwrap_or(1))
}
fn check_generation(conn:&Connection,payload:&Value)->Result<(),String>{
    let initialized:bool=conn.query_row("SELECT EXISTS(SELECT 1 FROM settings WHERE key='initialized')",[],|r|r.get(0)).map_err(|e|e.to_string())?;
    if !initialized{return Err("工作区尚未完成初始化，禁止写入".into())}
    if let Some(generation)=payload.get("generation").and_then(Value::as_u64){if generation!=workspace_generation(conn)?{return Err("工作区已在另一标签页恢复，请重新加载".into())}}
    Ok(())
}
pub(crate) fn ensure_workspace_generation(conn:&Connection)->Result<(),String>{
    conn.execute("INSERT INTO settings(key,value) VALUES('workspace.generation','1') ON CONFLICT(key) DO NOTHING",[]).map_err(|e|e.to_string())?;Ok(())
}
fn validate_documents(docs:&[Value])->Result<(),String>{
    let mut ids=HashSet::new();
    for d in docs {if d.get("kind").is_some_and(|v|!matches!(v.as_str(),Some("document"|"folder"))){return Err("节点类型无效".into())}if let Some(orphan)=d.get("orphanedParentId").filter(|v|!v.is_null()){let id=orphan.as_str().ok_or("原父节点字段无效")?;uuid::Uuid::parse_str(id).map_err(|e|e.to_string())?;if !d["parentId"].is_null()||d["deletedAt"].is_null(){return Err("原父节点字段无效".into())}}if is_folder(d)&&(!d["body"].as_array().is_some_and(|v|v.is_empty())||d["text"].as_str()!=Some("")){return Err("目录不能包含正文".into())}let id=str_field(d,"id")?;uuid::Uuid::parse_str(id).map_err(|e|e.to_string())?;if !ids.insert(id.to_owned()) {return Err("文档 ID 重复".into())}if !d["title"].is_string()||!d["body"].is_array()||!d["text"].is_string()||!d["favorite"].is_boolean()||!d["revision"].is_u64()||!d["order"].is_number(){return Err("文档字段无效".into())}for key in ["createdAt","updatedAt"]{chrono::DateTime::parse_from_rfc3339(str_field(d,key)?).map_err(|e|e.to_string())?;}for key in ["parentId","deletedAt","deletionBatch"]{if d.get(key).is_none()||(!d[key].is_null()&&!d[key].is_string()){return Err("文档关系字段无效".into())}}if d["deletedAt"].is_null()!=d["deletionBatch"].is_null(){return Err("删除批次无效".into())}if let Some(batch)=d["deletionBatch"].as_str(){uuid::Uuid::parse_str(batch).map_err(|e|e.to_string())?;}if let Some(deleted)=d["deletedAt"].as_str(){chrono::DateTime::parse_from_rfc3339(deleted).map_err(|e|e.to_string())?;}validate_blocks(&d["body"],0)?;}
    for d in docs {validate_custom_nodes(&d["body"])?;for target in references(&d["body"]){if !ids.contains(&target)||docs.iter().any(|d|d["id"]==target&&is_folder(d)){return Err("文档引用目标不存在".into())}}}
    for d in docs {if d["deletedAt"].is_null() && d["parentId"].as_str().is_some_and(|id|docs.iter().any(|p|p["id"]==id&&!p["deletedAt"].is_null())){return Err("活跃文档的父节点已删除".into())}let mut seen=HashSet::from([str_field(d,"id")?.to_owned()]);let mut parent=d["parentId"].as_str();while let Some(id)=parent{if !seen.insert(id.to_owned()){return Err("文档树存在循环".into())}let p=docs.iter().find(|x|x["id"]==id).ok_or("父文档不存在")?;parent=p["parentId"].as_str();}}
    Ok(())
}
fn validate_literature(items:&[Value],docs:&[Value])->Result<(),String>{
    let mut ids=HashSet::new();
    for item in items {
      let id=str_field(item,"id")?;uuid::Uuid::parse_str(id).map_err(|e|e.to_string())?;if !ids.insert(id.to_owned()){return Err("文献 ID 重复".into())}
      if str_field(item,"title")?.trim().is_empty(){return Err("文献标题为空".into())}str_field(item,"authors")?;
      for key in ["createdAt","updatedAt"]{chrono::DateTime::parse_from_rfc3339(str_field(item,key)?).map_err(|e|e.to_string())?;}
      if item.get("year").is_none()||item.get("noteId").is_none(){return Err("文献字段缺失".into())}if !item["year"].is_null() && !item["year"].as_u64().is_some_and(|y|y<=9999){return Err("文献年份无效".into())}
      if !["未读","阅读中","已完成"].contains(&str_field(item,"status")?)||!["论文","报告","教材","其他"].contains(&str_field(item,"kind")?){return Err("文献状态或类型无效".into())}
      if !item["noteId"].is_null(){let note=str_field(item,"noteId")?;if !docs.iter().any(|d|d["id"]==note&&!is_folder(d)){return Err("关联笔记不存在".into())}}
    }Ok(())
}
fn all_literature(conn:&Connection)->Result<Vec<Value>,String>{let mut stmt=conn.prepare("SELECT id,data FROM literature").map_err(|e|e.to_string())?;let rows=stmt.query_map([],|r|Ok((r.get::<_,String>(0)?,r.get::<_,String>(1)?))).map_err(|e|e.to_string())?;rows.map(|r|{let (id,raw)=r.map_err(|e|e.to_string())?;let value:Value=serde_json::from_str(&raw).map_err(|e|e.to_string())?;if value["id"].as_str()!=Some(id.as_str()){return Err("数据库记录 ID 不一致".into())}Ok(value)}).collect()}

fn write_literature(conn:&Connection,item:&Value)->Result<(),String>{let id=str_field(item,"id")?;let data=serde_json::to_string(item).map_err(|e|e.to_string())?;conn.execute("INSERT INTO literature(id,data) VALUES(?1,?2) ON CONFLICT(id) DO UPDATE SET data=excluded.data",params![id,data]).map_err(|e|e.to_string())?;Ok(())}
fn timestamp()->String{chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis,true)}
fn normalized_path(path:&std::path::Path)->std::path::PathBuf{
    if let Ok(value)=std::fs::canonicalize(path){return value}
    let parent=path.parent().filter(|p|!p.as_os_str().is_empty()).unwrap_or_else(||std::path::Path::new("."));
    match std::fs::canonicalize(parent){Ok(value)=>value.join(path.file_name().unwrap_or_default()),Err(_)=>path.to_path_buf()}
}
fn path_key(path:&std::path::Path)->String{normalized_path(path).to_string_lossy().to_lowercase()}
fn protected_export_paths(app:&tauri::AppHandle)->Result<Vec<std::path::PathBuf>,String>{
    let dir=isolation::app_data_dir(app)?;
    let exe_dir=isolation::exe_dir(app)?;
    let (database,_)=db_path(app)?;
    let mut paths=vec![database.clone(),dir.join("nexus.sqlite3"),dir.join(".nexus-database-initialized"),dir.join(".nexus-last-location.json"),dir.join("storage-location.json"),exe_dir.join("storage-location.json")];
    for suffix in ["-wal","-journal","-shm"]{let mut database_sidecar=database.as_os_str().to_os_string();database_sidecar.push(suffix);paths.push(std::path::PathBuf::from(database_sidecar));}
    Ok(paths)
}
fn ensure_export_target(path:&std::path::Path,expected_extension:&str,protected:&[std::path::PathBuf])->Result<(),String>{
    let actual=path.extension().and_then(std::ffi::OsStr::to_str).unwrap_or("").to_ascii_lowercase();
    if actual!=expected_extension{return Err(format!("导出文件必须使用 .{expected_extension} 扩展名"))}
    let target=path_key(path);
    for item in protected{if path_key(item)==target{return Err(format!("不能覆盖 Nexus 正在使用的文件：{}",item.display()))}}
    Ok(())
}
// A configured database must already exist. Never silently create a new empty
// workspace when a relocated drive or file is unavailable.
fn read_database_location(config:&std::path::Path)->Result<Option<std::path::PathBuf>,String>{
 let exists=config.try_exists().map_err(|e|format!("无法检查数据位置配置 {}：{e}",config.display()))?;
 if !exists{return Ok(None)}
 let bytes=isolation::read_config(config,"storage-location config")?;
 let value:Value=serde_json::from_slice(&bytes).map_err(|e|format!("数据位置配置无效：{e}"))?;
 let path=value.get("databasePath").and_then(Value::as_str).filter(|s|!s.trim().is_empty()).ok_or("数据位置配置缺少数据库路径")?;
 let path=std::path::PathBuf::from(path);
 if !path.is_absolute(){return Err("数据位置必须为绝对路径".into())}
 let path=isolation::confine_file(&path,"configured database")?;
 match std::fs::metadata(&path){Ok(info) if info.is_file()=>{},Ok(_)=>return Err("配置的数据位置不是文件".into()),Err(e)=>return Err(format!("无法访问配置的数据库 {}：{e}",path.display()))}
 Ok(Some(path))
}
fn last_location_file(dir:&std::path::Path)->std::path::PathBuf{dir.join(".nexus-last-location.json")}
fn read_last_location(dir:&std::path::Path)->Result<Option<std::path::PathBuf>,String>{
 let file=last_location_file(dir);
 let exists=file.try_exists().map_err(|e|format!("无法检查最近数据位置记录 {}：{e}",file.display()))?;
 if !exists{return Ok(None)}
 let bytes=isolation::read_config(&file,"last database location")?;
 let value:Value=serde_json::from_slice(&bytes).map_err(|e|format!("最近数据位置记录无效：{e}"))?;
 let path=value.get("databasePath").and_then(Value::as_str).filter(|s|!s.trim().is_empty()).ok_or("最近数据位置记录缺少数据库路径")?;
 let path=std::path::PathBuf::from(path);
 if !path.is_absolute(){return Err("最近数据位置必须为绝对路径".into())}
 Ok(Some(isolation::confine_write_target(&path,"last database location")?))
}
pub(crate) fn record_last_location(dir:&std::path::Path,path:&std::path::Path)->Result<(),String>{
 let dir=isolation::ensure_dir_all(dir,"application data for last location")?;
 let target=isolation::confine_write_target(&last_location_file(&dir),"last location record")?;
 let content=serde_json::to_vec(&json!({"databasePath":path.to_string_lossy()})).map_err(|e|e.to_string())?;
 let temp=isolation::confine_write_target(&dir.join(format!(".nexus-last-location-{}",uuid::Uuid::new_v4())),"last location temporary file")?;
 let mut file=std::fs::OpenOptions::new().write(true).create_new(true).open(&temp).map_err(|e|format!("无法记录最近数据位置：{e}"))?;
 file.write_all(&content).and_then(|_|file.sync_all()).map_err(|e|format!("无法记录最近数据位置：{e}"))?;drop(file);
 if let Err(e)=storage_move::replace_config(&temp,&target){let _=std::fs::remove_file(&temp);return Err(e)}Ok(())
}
fn database_location(dir:&std::path::Path,exe_dir:&std::path::Path)->Result<(std::path::PathBuf,bool),String>{
 // An explicit configuration next to the executable makes a portable install
 // independent of Windows application-data redirection.
 for config in [exe_dir.join("storage-location.json"),dir.join("storage-location.json")]{if let Some(path)=read_database_location(&config)?{let previous=read_last_location(dir).ok().flatten();if previous.as_ref().is_none_or(|item|path_key(item)!=path_key(&path)){if let Err(e)=record_last_location(dir,&path){eprintln!("无法记录最近数据位置：{e}")}}return Ok((path,true))}}
 let dir=isolation::ensure_dir_all(dir,"application data directory")?;
 let previous=read_last_location(&dir)?;
 let path=isolation::confine_write_target(&dir.join("nexus.sqlite3"),"default database")?;
 let marker=isolation::confine_write_target(&dir.join(".nexus-database-initialized"),"database initialized marker")?;
 if let Some(ref previous)=previous{if path_key(previous)!=path_key(&path){return Err(format!("数据位置配置已丢失。上次使用的数据库位于 {}。为避免创建新的空工作区，应用已停止启动；请恢复 storage-location.json，或从快照恢复。",previous.display()))}}
 if path.try_exists().map_err(|e|e.to_string())? {if !marker.try_exists().map_err(|e|e.to_string())?{let file=std::fs::OpenOptions::new().write(true).create_new(true).open(&marker).map_err(|e|format!("无法保存数据库存在标记：{e}"))?;file.sync_all().map_err(|e|e.to_string())?}}else if marker.try_exists().map_err(|e|e.to_string())?{return Err("默认数据库文件不存在，已停止初始化，请检查数据位置或从备份恢复".into())}
 if previous.is_none(){if let Err(e)=record_last_location(&dir,&path){eprintln!("无法记录最近数据位置：{e}")}}Ok((path,false))
}
fn open_database(path:&std::path::Path,configured:bool)->Result<Connection,String>{
 let (path,guard)=isolation::guard_database(path,!configured,"database open")?;
 let connection=if configured {Connection::open_with_flags(&path,OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NO_MUTEX)} else {Connection::open(&path)}.map_err(|e|format!("无法打开数据库 {}：{e}",path.display()))?;
 drop(guard);
 Ok(connection)
}
fn db_path(app:&tauri::AppHandle)->Result<(std::path::PathBuf,bool),String>{
    let (dir,exe_dir)=storage_move::app_dirs(app)?;
    let (path,configured)=database_location(&dir,&exe_dir)?;
    if configured {isolation::confine_file(&path,"configured database")?;}
    Ok((path,configured))
}
fn validate_initialization_state(conn:&Connection,docs:&[Value],literature:&[Value])->Result<(),String>{
 let initialized:bool=conn.query_row("SELECT EXISTS(SELECT 1 FROM settings WHERE key='initialized')",[],|r|r.get(0)).map_err(|e|e.to_string())?;let literature_initialized:bool=conn.query_row("SELECT EXISTS(SELECT 1 FROM settings WHERE key='literature_initialized')",[],|r|r.get(0)).map_err(|e|e.to_string())?;let settings_count:i64=conn.query_row("SELECT COUNT(*) FROM settings WHERE key NOT IN ('data.relationRepairVersion','workspace.generation','data.repairReport')",[],|r|r.get(0)).map_err(|e|e.to_string())?;if !initialized&&(!docs.is_empty()||!literature.is_empty()||settings_count>0)||!literature_initialized&&!literature.is_empty(){return Err("工作区初始化状态不完整，现有数据已保留".into())}Ok(())
}
fn initialize_database(conn:&mut Connection)->Result<(),String>{
 let version:u32=conn.query_row("PRAGMA user_version",[],|r|r.get(0)).map_err(|e|e.to_string())?;if version>4{return Err("不支持的数据库版本".into())}
 if version==4{history::verify_schema(conn)?;return Ok(())}
 if version==3{return history::migrate_to_v4(conn)}
 let integrity:String=conn.query_row("PRAGMA quick_check",[],|r|r.get(0)).map_err(|e|e.to_string())?;if integrity!="ok"{return Err(format!("数据库完整性检查失败：{integrity}"))}
 let tx=conn.transaction_with_behavior(TransactionBehavior::Immediate).map_err(|e|e.to_string())?;tx.execute_batch("CREATE TABLE IF NOT EXISTS documents(id TEXT PRIMARY KEY,data TEXT NOT NULL); CREATE TABLE IF NOT EXISTS settings(key TEXT PRIMARY KEY,value TEXT NOT NULL); CREATE TABLE IF NOT EXISTS literature(id TEXT PRIMARY KEY,data TEXT NOT NULL);").map_err(|e|e.to_string())?;
 let mut docs=all_docs(&tx)?;let repairs=repair_document_relations(&mut docs);if !repairs.is_empty(){for doc in &docs{write_doc(&tx,doc,false)?}write_repair_report(&tx,&repairs)?;}ensure_relation_repair_marker(&tx)?;let literature=all_literature(&tx)?;validate_documents(&docs)?;validate_literature(&literature,&docs)?;validate_initialization_state(&tx,&docs,&literature)?;ensure_workspace_generation(&tx)?;history::create_schema_checked(&tx)?;tx.pragma_update(None,"user_version",4).map_err(|e|e.to_string())?;tx.commit().map_err(|e|e.to_string())?;Ok(())
}
#[tauri::command]
fn repository(app:tauri::AppHandle,operation:String,payload:Value)->Result<Value,String>{
    if matches!(operation.as_str(),"replace_documents"|"initialize_existing"){return Err("此操作已移除，请使用数据库快照恢复".into())}
    let _guard=STORAGE_LOCK.lock().map_err(|_|"数据库操作锁不可用")?;
    let (path,configured)=db_path(&app)?;if operation=="location" {return Ok(json!(path.to_string_lossy()))}
    let mut conn=open_database(&path,configured)?;
    conn.busy_timeout(Duration::from_secs(5)).map_err(|e|e.to_string())?;
    conn.execute_batch("PRAGMA foreign_keys=ON; PRAGMA trusted_schema=OFF;").map_err(|e|e.to_string())?;
    if operation=="initialize_existing"{let version:u32=conn.query_row("PRAGMA user_version",[],|r|r.get(0)).map_err(|e|e.to_string())?;if version>4{return Err("不支持的数据库版本".into())}return execute(&mut conn,&operation,&payload)}
    initialize_database(&mut conn)?;
    execute(&mut conn,&operation,&payload)
}
fn execute(conn:&mut Connection,operation:&str,payload:&Value)->Result<Value,String>{
    let tx=conn.transaction_with_behavior(TransactionBehavior::Immediate).map_err(|e|e.to_string())?;
    let result=match operation {
      "list"=>json!(all_docs_meta(&tx)?),
      "get"=>json!(read_doc(&tx,str_field(&payload,"id")?)?),
      "workspace_generation"=>json!(workspace_generation(&tx)?),
      "get_setting"=>{let v:Option<String>=tx.query_row("SELECT value FROM settings WHERE key=?1",[str_field(&payload,"key")?],|r|r.get(0)).optional().map_err(|e|e.to_string())?;json!(v)},
      "set_setting"=>{payload.get("generation").and_then(Value::as_u64).ok_or("缺少工作区版本")?;check_generation(&tx,payload)?;tx.execute("INSERT INTO settings(key,value) VALUES(?1,?2) ON CONFLICT(key) DO UPDATE SET value=excluded.value",params![str_field(&payload,"key")?,str_field(&payload,"value")?]).map_err(|e|e.to_string())?;Value::Null},
      "delete_setting"=>{payload.get("generation").and_then(Value::as_u64).ok_or("缺少工作区版本")?;check_generation(&tx,payload)?;tx.execute("DELETE FROM settings WHERE key=?1",[str_field(&payload,"key")?]).map_err(|e|e.to_string())?;Value::Null},
      "init"=>{let exists:bool=tx.query_row("SELECT EXISTS(SELECT 1 FROM settings WHERE key='initialized')",[],|r|r.get(0)).map_err(|e|e.to_string())?;if !exists {if !all_docs(&tx)?.is_empty()||!all_literature(&tx)?.is_empty()||tx.query_row("SELECT COUNT(*) FROM settings WHERE key NOT IN ('data.relationRepairVersion','workspace.generation','data.repairReport')",[],|r|r.get::<_,i64>(0)).map_err(|e|e.to_string())?>0{return Err("工作区初始化状态不完整，现有数据已保留".into())}for d in payload["documents"].as_array().ok_or("缺少示例文档")? {write_doc(&tx,d,true)?} tx.execute("INSERT INTO settings VALUES('initialized','1')",[]).map_err(|e|e.to_string())?;}ensure_relation_repair_marker(&tx)?;ensure_workspace_generation(&tx)?;Value::Null},
      "init_literature"=>{let exists:bool=tx.query_row("SELECT EXISTS(SELECT 1 FROM settings WHERE key='literature_initialized')",[],|r|r.get(0)).map_err(|e|e.to_string())?;if !exists{if !all_literature(&tx)?.is_empty(){return Err("工作区初始化状态不完整，现有数据已保留".into())}let items=payload["items"].as_array().ok_or("无效文献")?;validate_literature(items,&all_docs(&tx)?)?;for item in items{write_literature(&tx,item)?}tx.execute("INSERT INTO settings VALUES('literature_initialized','1')",[]).map_err(|e|e.to_string())?;}Value::Null},
      "initialize_existing"=>{let initialized:bool=tx.query_row("SELECT EXISTS(SELECT 1 FROM settings WHERE key='initialized')",[],|r|r.get(0)).map_err(|e|e.to_string())?;if initialized{return Ok(Value::Null)}let mut docs=all_docs(&tx)?;let literature=all_literature(&tx)?;if docs.is_empty()&&literature.is_empty(){return Err("当前工作区为空，没有可初始化的现有数据".into())}let repairs=repair_document_relations(&mut docs);if !repairs.is_empty(){for doc in &docs{write_doc(&tx,doc,false)?}write_repair_report(&tx,&repairs)?;}validate_documents(&docs)?;validate_literature(&literature,&docs)?;for key in ["initialized","literature_initialized"]{tx.execute("INSERT INTO settings(key,value) VALUES(?1,'1') ON CONFLICT(key) DO UPDATE SET value='1'",[key]).map_err(|e|e.to_string())?;}ensure_relation_repair_marker(&tx)?;ensure_workspace_generation(&tx)?;let version:u32=tx.pragma_query_value(None,"user_version",|r|r.get(0)).map_err(|e|e.to_string())?;if version<4{history::create_schema_checked(&tx)?;tx.pragma_update(None,"user_version",4).map_err(|e|e.to_string())?}else{history::verify_schema(&tx)?}Value::Null},
      "history_list"=>{check_generation(&tx,payload)?;json!(history::list(&tx,str_field(payload,"documentId")?)?)},
      "history_preview"=>{check_generation(&tx,payload)?;json!(history::preview(&tx,str_field(payload,"documentId")?,str_field(payload,"id")?)?)},
      "history_record"=>{check_generation(&tx,payload)?;json!(history::record(&tx,str_field(payload,"documentId")?,str_field(payload,"reason")?,history::Policy::default())?)},
      "history_restore"=>{check_generation(&tx,payload)?;let id=str_field(payload,"documentId")?;let version=str_field(payload,"id")?;let revision=payload["revision"].as_u64().ok_or("无效版本")?;let title=str_field(payload,"title")?;tx.execute_batch("SAVEPOINT history_before_restore").map_err(|e|e.to_string())?;let warning=match history::record_with_protected(&tx,id,"before_restore",history::Policy::default(),Some(version)){Ok(_)=>{tx.execute_batch("RELEASE history_before_restore").map_err(|e|e.to_string())?;None},Err(e)=>{tx.execute_batch("ROLLBACK TO history_before_restore; RELEASE history_before_restore").map_err(|e|e.to_string())?;Some(e)}};let doc=history::restore_in(&tx,id,version,revision,title)?;json!({"document":doc,"historyWarning":warning})},
      "list_literature"=>json!(all_literature(&tx)?),
      "upsert_literature"=>{check_generation(&tx,payload)?;let item=&payload["item"];if let Some(path)=item.get("pdfPath").filter(|v|!v.is_null()){if !path.as_str().is_some_and(pdf_link::valid_pdf_path){return Err("PDF 路径无效".into())}}validate_literature(std::slice::from_ref(item),&all_docs(&tx)?)?;write_literature(&tx,item)?;Value::Null},
      "delete_literature"=>{check_generation(&tx,payload)?;tx.execute("DELETE FROM literature WHERE id=?1",[str_field(&payload,"id")?]).map_err(|e|e.to_string())?;Value::Null},
      "export_data"=>json!({"documents":all_docs(&tx)?,"literature":all_literature(&tx)?}),
      "replace_documents"=>{check_generation(&tx,payload)?;let docs=payload["documents"].as_array().ok_or("无效文档")?;let items=payload["literature"].as_array().ok_or("无效文献")?;validate_documents(docs)?;validate_literature(items,docs)?;tx.execute("DELETE FROM document_versions",[]).map_err(|e|e.to_string())?;tx.execute("DELETE FROM documents",[]).map_err(|e|e.to_string())?;tx.execute("DELETE FROM literature",[]).map_err(|e|e.to_string())?;for d in docs{let mut copy=d.clone();copy["links"]=json!(references(&copy["body"]));write_doc(&tx,&copy,true)?}for item in items{write_literature(&tx,item)?}tx.execute("DELETE FROM settings WHERE key IN ('current','recent','backup.lastCompletedAt','backup.reminderSince','data.repairReport','history.errors')",[]).map_err(|e|e.to_string())?;for key in ["initialized","literature_initialized"]{tx.execute("INSERT INTO settings(key,value) VALUES(?1,'1') ON CONFLICT(key) DO UPDATE SET value='1'",[key]).map_err(|e|e.to_string())?;}let next_generation=workspace_generation(&tx)?.saturating_add(1);tx.execute("INSERT INTO settings(key,value) VALUES('workspace.generation',?1) ON CONFLICT(key) DO UPDATE SET value=excluded.value",[next_generation.to_string()]).map_err(|e|e.to_string())?;ensure_relation_repair_marker(&tx)?;json!(next_generation)},
      "add"=>{check_generation(&tx,payload)?;let mut doc=payload["doc"].clone();if let Some(parent)=doc["parentId"].as_str(){if read_doc(&tx,parent)?.is_none_or(|d|!d["deletedAt"].is_null()){return Err("父文档不存在或已删除".into())}}validate_blocks(&doc["body"],0)?;validate_custom_nodes(&doc["body"])?;let links=references(&doc["body"]);for target in &links{if read_doc(&tx,target)?.is_none_or(|d|is_folder(&d)){return Err("引用目标不存在".into())}}doc["links"]=json!(links);doc["order"]=json!(chrono::Utc::now().timestamp_millis()*1000+(uuid::Uuid::new_v4().as_u128()%1000) as i64);write_doc(&tx,&doc,true)?;Value::Null},
      "add_recovery"=>{check_generation(&tx,payload)?;let mut doc=payload["doc"].clone();if let Some(parent)=doc["parentId"].as_str(){if read_doc(&tx,parent)?.is_none_or(|d|!d["deletedAt"].is_null()){return Err("父文档不存在或已删除".into())}}let valid_ids:HashSet<String>=all_docs_meta(&tx)?.into_iter().filter(|d|!is_folder(d)).filter_map(|d|d.get("id").and_then(Value::as_str).map(str::to_owned)).collect();sanitize_missing_references(&mut doc["body"],&valid_ids);doc["links"]=json!(references(&doc["body"]));validate_blocks(&doc["body"],0)?;validate_custom_nodes(&doc["body"])?;doc["order"]=json!(chrono::Utc::now().timestamp_millis()*1000+(uuid::Uuid::new_v4().as_u128()%1000) as i64);write_doc(&tx,&doc,true)?;Value::Null},
      "update"=>{check_generation(&tx,payload)?;let id=str_field(&payload,"id")?;let mut d=read_doc(&tx,id)?.ok_or("文档不存在")?;if let Some(expected)=payload.get("expectedTitle").and_then(Value::as_str){if d["title"].as_str()!=Some(expected){return Err("标题版本冲突，请另存为副本".into())}}let changes=payload["changes"].as_object().ok_or("无效变更")?;if changes.contains_key("kind"){return Err("不支持变更节点类型".into())}for key in ["title","favorite","updatedAt"] {if let Some(v)=changes.get(key){d[key]=v.clone()}}write_doc(&tx,&d,false)?;Value::Null},
      "save"=>{check_generation(&tx,payload)?;let id=str_field(&payload,"id")?;let mut d=read_doc(&tx,id)?.ok_or("文档不存在")?;if is_folder(&d){return Err("目录不能编辑正文".into())}if !d["deletedAt"].is_null(){return Err("文档已删除".into())}let revision=payload["revision"].as_u64().ok_or("无效版本")?;if d["revision"].as_u64()!=Some(revision){return Err("版本冲突".into())}if !payload["body"].is_array(){return Err("无效正文".into())}validate_blocks(&payload["body"],0)?;validate_custom_nodes(&payload["body"])?;let links=references(&payload["body"]);for target in &links{if read_doc(&tx,target)?.is_none_or(|d|is_folder(&d)){return Err("引用目标不存在".into())}}d["body"]=payload["body"].clone();d["links"]=json!(links);d["text"]=json!(str_field(&payload,"text")?);d["revision"]=json!(revision+1);d["updatedAt"]=json!(timestamp());write_doc(&tx,&d,false)?;d},
      "move"=>{check_generation(&tx,payload)?;let id=str_field(&payload,"id")?;let mut d=read_doc(&tx,id)?.ok_or("文档不存在")?;let mut p=payload["parentId"].as_str().map(str::to_owned);let mut seen=HashSet::new();while let Some(ref x)=p{if x==id || !seen.insert(x.clone()){return Err("不能移动到自身或后代".into())}let parent=read_doc(&tx,x)?.ok_or("父文档不存在")?;if !parent["deletedAt"].is_null(){return Err("父文档已删除".into())}p=parent["parentId"].as_str().map(str::to_owned)}let parent_id=payload["parentId"].as_str().map(str::to_owned);let order=all_docs_meta(&tx)?.iter().filter(|item|item["deletedAt"].is_null()&&item["parentId"].as_str().map(str::to_owned)==parent_id&&item["id"].as_str()!=Some(id)).map(|item|item["order"].as_i64().unwrap_or(0)).max().unwrap_or(-1)+1;d["parentId"]=payload["parentId"].clone();d["orphanedParentId"]=Value::Null;d["order"]=json!(order);d["updatedAt"]=json!(timestamp());write_doc(&tx,&d,false)?;Value::Null},
      "relocate"=>{check_generation(&tx,payload)?;let id=str_field(&payload,"id")?;let target_id=str_field(&payload,"targetId")?;let placement=str_field(&payload,"placement")?;if !["before","after","inside"].contains(&placement){return Err("无效移动位置".into())}let docs=all_docs_meta(&tx)?;let source=docs.iter().find(|d|d["id"]==id&&d["deletedAt"].is_null()).ok_or("文档不存在或已删除")?.clone();let target=docs.iter().find(|d|d["id"]==target_id&&d["deletedAt"].is_null()).ok_or("文档不存在或已删除")?.clone();if id==target_id{return Err("不能移动到自身或后代".into())}let parent_id=if placement=="inside"{Some(target_id.to_owned())}else{target["parentId"].as_str().map(str::to_owned)};let mut parent=parent_id.clone();let mut seen=HashSet::new();while let Some(ref p)=parent{if p==id||!seen.insert(p.clone()){return Err("不能移动到自身或后代".into())}let item=docs.iter().find(|d|d["id"]==*p&&d["deletedAt"].is_null()).ok_or("父文档不存在或已删除")?;parent=item["parentId"].as_str().map(str::to_owned)}let mut siblings:Vec<Value>=docs.iter().filter(|d|d["deletedAt"].is_null()&&d["parentId"].as_str()==parent_id.as_deref()&&d["id"]!=id).cloned().collect();siblings.sort_by(|a,b|a["order"].as_f64().unwrap_or(0.0).total_cmp(&b["order"].as_f64().unwrap_or(0.0)).then_with(||a["id"].as_str().cmp(&b["id"].as_str())));let index=if placement=="inside"{siblings.len()}else{siblings.iter().position(|d|d["id"]==target_id).ok_or("目标文档不存在")?+usize::from(placement=="after")};siblings.insert(index,source);for (order,d) in siblings.iter().enumerate(){let key=str_field(d,"id")?;let mut full=read_doc(&tx,key)?.ok_or("文档不存在")?;full["order"]=json!(order);if key==id{full["parentId"]=json!(parent_id.clone());full["orphanedParentId"]=Value::Null;full["updatedAt"]=json!(timestamp());}write_doc(&tx,&full,false)?}Value::Null},
      "move_many"|"trash_many"=>{
       check_generation(&tx,payload)?;
       let requested=payload["ids"].as_array().filter(|v|!v.is_empty()).ok_or("未选择文档")?;
       let docs=all_docs_meta(&tx)?;
       let mut ids=Vec::new();let mut selected=HashSet::new();
       for value in requested{let id=value.as_str().ok_or("文档 ID 无效")?;if !docs.iter().any(|d|d["id"]==id&&d["deletedAt"].is_null()){return Err("文档不存在或已删除".into())}if selected.insert(id.to_owned()){ids.push(id.to_owned())}}
       let roots:Vec<String>=ids.into_iter().filter(|id|{let mut parent=docs.iter().find(|d|d["id"]==*id).and_then(|d|d["parentId"].as_str());let mut seen=HashSet::new();while let Some(p)=parent{if selected.contains(p){return false}if !seen.insert(p){return false}parent=docs.iter().find(|d|d["id"]==p).and_then(|d|d["parentId"].as_str())}true}).collect();
       if roots.is_empty(){return Err("文档树无效".into())}
       if operation=="move_many"{
        let target=match payload.get("parentId"){Some(Value::Null)=>None,Some(Value::String(id))=>Some(id.as_str()),_=>return Err("目标位置无效".into())};
        let mut parent=target;let mut seen=HashSet::new();while let Some(id)=parent{if roots.iter().any(|root|root==id)||!seen.insert(id){return Err("不能移动到自身或后代".into())}let d=docs.iter().find(|d|d["id"]==id&&d["deletedAt"].is_null()).ok_or("目标不存在或已删除")?;parent=d["parentId"].as_str()}
        let mut siblings:Vec<&Value>=docs.iter().filter(|d|d["deletedAt"].is_null()&&d["parentId"].as_str()==target&&!roots.iter().any(|id|d["id"]==*id)).collect();siblings.sort_by(|a,b|a["order"].as_f64().unwrap_or(0.0).total_cmp(&b["order"].as_f64().unwrap_or(0.0)).then_with(||a["id"].as_str().cmp(&b["id"].as_str())));
        let start=siblings.len();for (order,d) in siblings.iter().enumerate(){let key=str_field(d,"id")?;if d["order"].as_f64()!=Some(order as f64){let mut full=read_doc(&tx,key)?.ok_or("文档不存在")?;full["order"]=json!(order);write_doc(&tx,&full,false)?}}
        for (i,id) in roots.iter().enumerate(){let mut d=read_doc(&tx,id)?.ok_or("文档不存在")?;d["parentId"]=json!(target);d["orphanedParentId"]=Value::Null;d["order"]=json!(start+i);d["updatedAt"]=json!(timestamp());write_doc(&tx,&d,false)?}
       }else{
        let now=timestamp();for root in roots{let mut group=HashSet::from([root]);loop{let old=group.len();for d in &docs{if d["deletedAt"].is_null()&&d["parentId"].as_str().is_some_and(|p|group.contains(p)){group.insert(str_field(d,"id")?.to_owned());}}if group.len()==old{break}}let batch=uuid::Uuid::new_v4().to_string();for id in group{let mut d=read_doc(&tx,&id)?.ok_or("文档不存在")?;d["deletedAt"]=json!(now);d["deletionBatch"]=json!(batch);write_doc(&tx,&d,false)?}}
       }Value::Null
      },
      "trash"=>{check_generation(&tx,payload)?;let id=str_field(&payload,"id")?;let docs=all_docs_meta(&tx)?;if !docs.iter().any(|d|d["id"]==id && d["deletedAt"].is_null()){return Err("文档不存在".into())}let mut ids=HashSet::from([id.to_owned()]);loop{let old=ids.len();for d in &docs{if d["deletedAt"].is_null() && d["parentId"].as_str().is_some_and(|p|ids.contains(p)){ids.insert(str_field(d,"id")?.to_owned());}}if old==ids.len(){break}}let batch=uuid::Uuid::new_v4().to_string();let now=timestamp();for key in ids{let mut d=read_doc(&tx,&key)?.ok_or("文档不存在")?;d["deletedAt"]=json!(now);d["deletionBatch"]=json!(batch);write_doc(&tx,&d,false)?}Value::Null},
      "purge_documents"=>{check_generation(&tx,payload)?;let requested=payload["ids"].as_array().filter(|v|!v.is_empty()).ok_or("未选择文档")?;let docs=all_docs_meta(&tx)?;let mut batches=HashSet::new();for id in requested{let id=id.as_str().ok_or("文档 ID 无效")?;let root=docs.iter().find(|d|d["id"]==id).ok_or("文档不存在")?;if root["deletedAt"].is_null(){return Err("只能彻底删除回收站中的文档".into())}batches.insert(str_field(root,"deletionBatch")?.to_owned());}let ids:HashSet<String>=docs.iter().filter(|d|!d["deletedAt"].is_null()&&d["deletionBatch"].as_str().is_some_and(|b|batches.contains(b))).map(|d|str_field(d,"id").map(str::to_owned)).collect::<Result<_,_>>()?;for d in &docs{if !ids.contains(str_field(d,"id")?)&&d["links"].as_array().is_some_and(|links|links.iter().filter_map(Value::as_str).any(|id|ids.contains(id))){return Err(format!("文档“{}”仍引用待删除的文档，请先移除引用",d["title"].as_str().unwrap_or("未命名")))}}for item in all_literature(&tx)?{if item["noteId"].as_str().is_some_and(|id|ids.contains(id)){return Err(format!("文献“{}”仍关联待删除的文档，请先解除关联",item["title"].as_str().unwrap_or("未命名")))}}for d in &docs{if !ids.contains(str_field(d,"id")?)&&d["parentId"].as_str().is_some_and(|p|ids.contains(p)){let key=str_field(d,"id")?;let mut item=read_doc(&tx,key)?.ok_or("文档不存在")?;item["orphanedParentId"]=item["parentId"].clone();item["parentId"]=Value::Null;write_doc(&tx,&item,false)?}}for id in ids{tx.execute("DELETE FROM document_versions WHERE documentId=?1",[&id]).map_err(|e|e.to_string())?;tx.execute("DELETE FROM documents WHERE id=?1",[id]).map_err(|e|e.to_string())?;}Value::Null},
      "restore_documents"=>{check_generation(&tx,payload)?;let requested=payload["ids"].as_array().filter(|v|!v.is_empty()).ok_or("未选择文档")?;let docs=all_docs_meta(&tx)?;let mut ids=HashSet::new();for id in requested{let id=id.as_str().ok_or("文档 ID 无效")?;let root=docs.iter().find(|d|d["id"]==id).ok_or("文档不存在")?;if root["deletedAt"].is_null(){return Err("只能恢复回收站中的文档".into())}let batch=str_field(root,"deletionBatch")?.to_owned();let mut group=HashSet::from([id.to_owned()]);loop{let old=group.len();for d in &docs{if !d["deletedAt"].is_null()&&d["deletionBatch"]==batch&&d["parentId"].as_str().is_some_and(|p|group.contains(p)){group.insert(str_field(d,"id")?.to_owned());}}if group.len()==old{break}}ids.extend(group)}let available:HashSet<String>=docs.iter().filter(|d|d["deletedAt"].is_null()||d["id"].as_str().is_some_and(|id|ids.contains(id))).map(|d|str_field(d,"id").map(str::to_owned)).collect::<Result<_,_>>()?;for key in ids{let mut d=read_doc(&tx,&key)?.ok_or("文档不存在")?;if d["parentId"].as_str().is_some_and(|id|!available.contains(id)){d["parentId"]=Value::Null}d["deletedAt"]=Value::Null;d["deletionBatch"]=Value::Null;d["orphanedParentId"]=Value::Null;write_doc(&tx,&d,false)?}Value::Null},
      "restore"=>{check_generation(&tx,payload)?;let id=str_field(&payload,"id")?;let root=read_doc(&tx,id)?.ok_or("文档不存在")?;if root["deletedAt"].is_null(){return Err("只能恢复回收站中的文档".into())}let batch=str_field(&root,"deletionBatch")?.to_owned();let docs=all_docs_meta(&tx)?;let parent_ok=root["parentId"].as_str().is_none_or(|p|docs.iter().any(|d|d["id"]==p && d["deletedAt"].is_null()));let mut ids=HashSet::from([id.to_owned()]);loop{let old=ids.len();for d in &docs{if !d["deletedAt"].is_null()&&d["deletionBatch"]==batch&&d["parentId"].as_str().is_some_and(|p|ids.contains(p)){ids.insert(str_field(d,"id")?.to_owned());}}if old==ids.len(){break}}for key in ids{let mut d=read_doc(&tx,&key)?.ok_or("文档不存在")?;if key==id && !parent_ok {d["parentId"]=Value::Null}d["deletedAt"]=Value::Null;d["deletionBatch"]=Value::Null;d["orphanedParentId"]=Value::Null;write_doc(&tx,&d,false)?}Value::Null},
      _=>return Err("未知操作".into())
    };tx.commit().map_err(|e|e.to_string())?;Ok(result)
}
struct InstanceGuard(windows_sys::Win32::Foundation::HANDLE);
impl Drop for InstanceGuard{fn drop(&mut self){unsafe{windows_sys::Win32::Foundation::CloseHandle(self.0);}}}
fn acquire_instance(name:&str)->Result<Option<InstanceGuard>,String>{
 use windows_sys::Win32::{Foundation::{GetLastError,CloseHandle,ERROR_ALREADY_EXISTS},System::Threading::CreateMutexW};
 let name:Vec<u16>=name.encode_utf16().chain(std::iter::once(0)).collect();
 let handle=unsafe{CreateMutexW(std::ptr::null(),0,name.as_ptr())};if handle.is_null(){return Err(std::io::Error::last_os_error().to_string())}
 if unsafe{GetLastError()}==ERROR_ALREADY_EXISTS{unsafe{CloseHandle(handle)};return Ok(None)}Ok(Some(InstanceGuard(handle)))
}
fn show_message(title:&str,message:&str){
    let title:Vec<u16>=title.encode_utf16().chain(std::iter::once(0)).collect();
    let message:Vec<u16>=message.encode_utf16().chain(std::iter::once(0)).collect();
    unsafe{windows_sys::Win32::UI::WindowsAndMessaging::MessageBoxW(std::ptr::null_mut(),message.as_ptr(),title.as_ptr(),0)};
}
#[cfg(feature="test-isolation")]
fn setup_isolated_window<R:tauri::Runtime>(app:&mut tauri::App<R>)->Result<(),Box<dyn std::error::Error>>{
    let config=app.config().app.windows.iter().find(|window|window.label=="main").cloned().ok_or_else(||std::io::Error::new(std::io::ErrorKind::Other,"测试配置缺少 main 窗口"))?;
    let data_directory=isolation::webview_data_dir().map_err(|error|std::io::Error::new(std::io::ErrorKind::Other,error))?;
    tauri::WebviewWindowBuilder::from_config(app.handle(),&config)?.data_directory(data_directory).build()?;
    Ok(())
}
#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run(){
 let context=tauri::generate_context!();
 #[cfg(feature="test-isolation")]
 {
  // The isolated test build never falls back to production data. It also
  // refuses a production identifier or auto-created window before Tauri opens
  // any WebView data directory.
  if let Err(error)=isolation::initialize(context.config()){eprintln!("Nexus 隔离测试启动失败：{error}");show_message("Nexus 隔离测试启动失败",&error);return}
 }
 #[cfg(not(feature="test-isolation"))]
 {
  // Debug builds currently share the release data locations. Do not allow a
  // developer build to open a real workspace. Localized desktop tests must use
  // the separate `test-isolation` build and an explicit NEXUS_TEST_ROOT.
  if cfg!(debug_assertions){eprintln!("Nexus debug startup disabled: use the isolated test build with NEXUS_TEST_ROOT");return}
 }
 let _instance=match acquire_instance(&isolation::instance_mutex_name()){Ok(Some(g))=>g,Ok(None)=>{show_message("Nexus","Nexus 已经在运行。");return},Err(e)=>{eprintln!("无法创建单实例锁：{e}");return}};
 #[allow(unused_mut)]
 let mut builder=tauri::Builder::default();
 #[cfg(feature="test-isolation")]
 {
  builder=builder.setup(|app|setup_isolated_window(app));
  builder=builder.invoke_handler(tauri::generate_handler![repository,save_export,tree_export::export_tree,pdf_link::choose_literature_pdf,pdf_link::open_literature_pdf,snapshot::inspect_snapshot,snapshot::choose_snapshot_file,snapshot::restore_snapshot,snapshot::inspect_previous_database,snapshot::restore_previous_database,snapshot::save_snapshot,snapshot::save_snapshot_without_history,snapshot::save_raw_database,snapshot::list_restore_artifacts,storage_move::choose_data_directory,storage_move::move_data_directory,storage_move::finish_data_migration,isolation::isolation_status]);
 }
 #[cfg(not(feature="test-isolation"))]
 {
  builder=builder.invoke_handler(tauri::generate_handler![repository,save_export,tree_export::export_tree,pdf_link::choose_literature_pdf,pdf_link::open_literature_pdf,snapshot::inspect_snapshot,snapshot::choose_snapshot_file,snapshot::restore_snapshot,snapshot::inspect_previous_database,snapshot::restore_previous_database,snapshot::save_snapshot,snapshot::save_snapshot_without_history,snapshot::save_raw_database,snapshot::list_restore_artifacts,storage_move::choose_data_directory,storage_move::move_data_directory,storage_move::finish_data_migration]);
 }
 builder.run(context).expect("error running Nexus");
}

#[tauri::command]
fn save_export(app:tauri::AppHandle,name:String,content:String)->Result<bool,String>{
    use windows_sys::Win32::UI::Controls::Dialogs::{GetSaveFileNameW,CommDlgExtendedError,OPENFILENAMEW,OFN_OVERWRITEPROMPT,OFN_PATHMUSTEXIST,OFN_NOCHANGEDIR};
    if content.len()>50*1024*1024 {return Err("导出文件超过 50 MiB".into())}
    let clean:String=name.chars().map(|c|if "\\/:*?\"<>|".contains(c){'_'}else{c}).collect();
    let expected_extension=std::path::Path::new(&clean).extension().and_then(std::ffi::OsStr::to_str).map(str::to_ascii_lowercase).filter(|value|value=="json"||value=="md").ok_or("不支持的导出文件类型")?;
    let protected=protected_export_paths(&app)?;
    let mut filename=vec![0u16;32768];
    for (i,c) in clean.encode_utf16().take(32767).enumerate(){filename[i]=c;}
    let default_extension:Vec<u16>=expected_extension.encode_utf16().chain(std::iter::once(0)).collect();
    let filter:Vec<u16>=format!("{0} 文件\0*.{0}\0所有文件\0*.*\0\0",expected_extension.to_ascii_uppercase()).encode_utf16().collect();
    let initial:Vec<u16>=isolation::dialog_start_dir().map(|path|{use std::os::windows::ffi::OsStrExt;path.as_os_str().encode_wide().chain(std::iter::once(0)).collect()}).unwrap_or_default();
    let mut dialog=OPENFILENAMEW::default();dialog.lStructSize=std::mem::size_of::<OPENFILENAMEW>() as u32;dialog.lpstrFile=filename.as_mut_ptr();dialog.nMaxFile=filename.len() as u32;dialog.lpstrDefExt=default_extension.as_ptr();dialog.lpstrFilter=filter.as_ptr();if !initial.is_empty(){dialog.lpstrInitialDir=initial.as_ptr();}dialog.Flags=OFN_OVERWRITEPROMPT|OFN_PATHMUSTEXIST|OFN_NOCHANGEDIR;
    let selected=unsafe{GetSaveFileNameW(&mut dialog)};
    if selected==0 {let error=unsafe{CommDlgExtendedError()};if error==0{return Ok(false)}return Err(format!("保存对话框错误: {error}"))}
    let len=filename.iter().position(|&c|c==0).unwrap_or(filename.len());let path=String::from_utf16(&filename[..len]).map_err(|e|e.to_string())?;
    let path=isolation::confine_write_target(std::path::Path::new(&path),"export target")?;
    ensure_export_target(&path,&expected_extension,&protected)?;
    storage_move::atomic_export(&path,&content)?;Ok(true)
}

#[cfg(test)]
mod tests {
 use super::*;
 #[test] fn export_target_guard_rejects_protected_files_and_wrong_extensions(){
  let dir=std::env::temp_dir().join(format!("nexus-export-guard-{}",uuid::Uuid::new_v4()));std::fs::create_dir(&dir).unwrap();
  let database=dir.join("nexus.sqlite3");let config=dir.join("storage-location.json");let allowed=dir.join("backup.json");
  std::fs::write(&database,b"database").unwrap();std::fs::write(&config,b"{}").unwrap();
  let protected=vec![database.clone(),config.clone(),dir.join(".nexus-last-location.json")];
  assert!(ensure_export_target(&allowed,"json",&protected).is_ok());
  assert!(ensure_export_target(&database,"json",&protected).is_err());
  assert!(ensure_export_target(&config,"json",&protected).is_err());
  assert!(ensure_export_target(&dir.join("STORAGE-LOCATION.JSON"),"json",&protected).is_err());
  assert!(ensure_export_target(&allowed,"md",&protected).is_err());
  assert_eq!(std::fs::read(&database).unwrap(),b"database");
  std::fs::remove_dir_all(dir).unwrap();
 }
 #[test] fn atomic_export_preserves_existing_file_on_failure(){let dir=std::env::temp_dir().join(format!("nexus-export-test-{}",uuid::Uuid::new_v4()));std::fs::create_dir(&dir).unwrap();let file=dir.join("backup.json");std::fs::write(&file,b"old").unwrap();storage_move::atomic_export(&file,"new").unwrap();assert_eq!(std::fs::read(&file).unwrap(),b"new");assert!(storage_move::atomic_export(&dir.join("missing").join("backup.json"),"fail").is_err());assert!(storage_move::atomic_export(&dir,"fail").is_err());assert_eq!(std::fs::read(&file).unwrap(),b"new");std::fs::remove_dir_all(dir).unwrap();}
 #[test] fn read_doc_rejects_mismatched_row_id(){let c=db();let id=uuid::Uuid::new_v4().to_string();let other=uuid::Uuid::new_v4().to_string();c.execute("INSERT INTO documents(id,data) VALUES(?1,?2)",params![id,doc(&other,None).to_string()]).unwrap();assert!(read_doc(&c,&id).is_err());}
 #[test] fn default_database_marker_detects_missing_database(){let dir=std::env::temp_dir().join(format!("nexus-marker-test-{}",uuid::Uuid::new_v4()));std::fs::create_dir(&dir).unwrap();let path=dir.join("nexus.sqlite3");assert!(database_location(&dir,&dir).is_ok());std::fs::write(&path,b"test").unwrap();assert!(database_location(&dir,&dir).is_ok());std::fs::remove_file(&path).unwrap();assert!(database_location(&dir,&dir).is_err());assert!(!path.exists());std::fs::remove_dir_all(dir).unwrap();}

 #[test] fn configured_database_requires_existing_file_and_never_creates_it(){
  let dir=std::env::temp_dir().join(format!("nexus-path-test-{}",uuid::Uuid::new_v4()));std::fs::create_dir(&dir).unwrap();
  let default=database_location(&dir,&dir).unwrap();assert_eq!(default,(dir.join("nexus.sqlite3"),false));
  let target=dir.join("relocated.sqlite3");let config=dir.join("storage-location.json");std::fs::write(&config,serde_json::to_vec(&json!({"databasePath":target})).unwrap()).unwrap();
  assert!(database_location(&dir,&dir).is_err());assert!(!target.exists());assert!(open_database(&target,true).is_err());assert!(!target.exists());
  let c=Connection::open(&target).unwrap();c.execute("CREATE TABLE test(value TEXT)",[]).unwrap();c.execute("INSERT INTO test VALUES('preserved')",[]).unwrap();drop(c);
  let (resolved,configured)=database_location(&dir,&dir).unwrap();assert!(configured);assert_eq!(resolved,target);let c=open_database(&resolved,configured).unwrap();assert_eq!(c.query_row("SELECT value FROM test",[],|r|r.get::<_,String>(0)).unwrap(),"preserved");drop(c);
  std::fs::write(&config,b"{bad json").unwrap();assert!(database_location(&dir,&dir).is_err());std::fs::write(&config,b"{\"databasePath\":\"relative.sqlite3\"}").unwrap();assert!(database_location(&dir,&dir).is_err());
  std::fs::remove_file(&config).unwrap();std::fs::remove_file(&target).unwrap();std::fs::remove_dir_all(&dir).unwrap();
 }
 #[test] fn lost_custom_location_record_blocks_a_new_default_workspace(){
  let root=std::env::temp_dir().join(format!("nexus-last-location-{}",uuid::Uuid::new_v4()));let app=root.join("app");let bin=root.join("bin");let custom=root.join("custom");std::fs::create_dir_all(&app).unwrap();std::fs::create_dir_all(&bin).unwrap();std::fs::create_dir_all(&custom).unwrap();
  let database=custom.join("nexus.sqlite3");drop(Connection::open(&database).unwrap());let config=app.join("storage-location.json");std::fs::write(&config,serde_json::to_vec(&json!({"databasePath":database})).unwrap()).unwrap();
  let resolved=database_location(&app,&bin).unwrap();assert!(resolved.1);assert_eq!(resolved.0,database);
  std::fs::remove_file(&config).unwrap();let error=database_location(&app,&bin).unwrap_err();assert!(error.contains("数据位置配置已丢失"));assert!(!app.join("nexus.sqlite3").exists());
  std::fs::remove_dir_all(root).unwrap();
 }
 #[test] fn executable_config_takes_precedence_and_missing_target_is_error(){
  let root=std::env::temp_dir().join(format!("nexus-location-test-{}",uuid::Uuid::new_v4()));let app=root.join("app");let bin=root.join("bin");std::fs::create_dir_all(&app).unwrap();std::fs::create_dir_all(&bin).unwrap();
  let a=root.join("app.sqlite3");let b=root.join("portable.sqlite3");drop(Connection::open(&a).unwrap());drop(Connection::open(&b).unwrap());
  let app_config=app.join("storage-location.json");let bin_config=bin.join("storage-location.json");std::fs::write(&app_config,serde_json::to_vec(&json!({"databasePath":a})).unwrap()).unwrap();std::fs::write(&bin_config,serde_json::to_vec(&json!({"databasePath":b})).unwrap()).unwrap();
  assert_eq!(database_location(&app,&bin).unwrap(),(b.clone(),true));std::fs::remove_file(&b).unwrap();assert!(database_location(&app,&bin).is_err());assert!(!b.exists());
  std::fs::remove_file(&bin_config).unwrap();assert_eq!(database_location(&app,&bin).unwrap(),(a.clone(),true));
  std::fs::remove_file(&app_config).unwrap();std::fs::remove_file(&a).unwrap();std::fs::remove_dir_all(&root).unwrap();
 }
 fn uninitialized_db()->Connection{let c=Connection::open_in_memory().unwrap();c.execute_batch("CREATE TABLE documents(id TEXT PRIMARY KEY,data TEXT NOT NULL); CREATE TABLE settings(key TEXT PRIMARY KEY,value TEXT NOT NULL); CREATE TABLE literature(id TEXT PRIMARY KEY,data TEXT NOT NULL);").unwrap();c}
 fn db()->Connection{let c=uninitialized_db();c.execute_batch("INSERT INTO settings VALUES('initialized','1'); INSERT INTO settings VALUES('literature_initialized','1');").unwrap();c.execute_batch(history::CREATE_SCHEMA).unwrap();c}
 fn doc(id:&str,parent:Option<&str>)->Value{json!({"id":id,"parentId":parent,"title":"A","body":[],"text":"","favorite":false,"order":0,"createdAt":"2026-01-01T00:00:00Z","updatedAt":"2026-01-01T00:00:00Z","deletedAt":null,"deletionBatch":null,"revision":0})}
 #[test] fn batch_move_and_trash_are_atomic_and_preserve_subtrees(){
  let mut c=db();let a=uuid::Uuid::new_v4().to_string();let child=uuid::Uuid::new_v4().to_string();let b=uuid::Uuid::new_v4().to_string();let dest=uuid::Uuid::new_v4().to_string();
  for d in [doc(&a,None),doc(&child,Some(&a)),doc(&b,None),doc(&dest,None)]{execute(&mut c,"add",&json!({"doc":d})).unwrap();}
  let body=json!([{"type":"paragraph","content":[{"type":"docRef","props":{"targetId":b,"label":"B"}}]}]);execute(&mut c,"save",&json!({"id":child,"revision":0,"body":body,"text":"B"})).unwrap();
  let before=all_docs(&c).unwrap();assert!(execute(&mut c,"move_many",&json!({"ids":[a,b],"parentId":child})).is_err());assert_eq!(all_docs(&c).unwrap(),before);
  assert!(execute(&mut c,"trash_many",&json!({"ids":[a,"missing"]})).is_err());assert_eq!(all_docs(&c).unwrap(),before);
  execute(&mut c,"move_many",&json!({"ids":[a,child,b],"parentId":dest})).unwrap();
  assert_eq!(read_doc(&c,&a).unwrap().unwrap()["parentId"],dest);assert_eq!(read_doc(&c,&b).unwrap().unwrap()["parentId"],dest);assert_eq!(read_doc(&c,&child).unwrap().unwrap()["parentId"],a);
  assert!(references(&read_doc(&c,&child).unwrap().unwrap()["body"]).contains(&b));
  assert!(read_doc(&c,&a).unwrap().unwrap()["order"].as_i64().unwrap()<read_doc(&c,&b).unwrap().unwrap()["order"].as_i64().unwrap());
  execute(&mut c,"trash_many",&json!({"ids":[a,child,b]})).unwrap();let da=read_doc(&c,&a).unwrap().unwrap();let dc=read_doc(&c,&child).unwrap().unwrap();let db=read_doc(&c,&b).unwrap().unwrap();assert_eq!(da["deletionBatch"],dc["deletionBatch"]);assert_ne!(da["deletionBatch"],db["deletionBatch"]);
  execute(&mut c,"restore",&json!({"id":a})).unwrap();assert!(read_doc(&c,&a).unwrap().unwrap()["deletedAt"].is_null());assert!(read_doc(&c,&child).unwrap().unwrap()["deletedAt"].is_null());assert!(!read_doc(&c,&b).unwrap().unwrap()["deletedAt"].is_null());validate_documents(&all_docs(&c).unwrap()).unwrap();
 }
 #[test] fn empty_database_initializes_and_seeds_on_version_zero(){
  let mut c=uninitialized_db();initialize_database(&mut c).unwrap();let seed=doc(&uuid::Uuid::new_v4().to_string(),None);execute(&mut c,"init",&json!({"documents":[seed]})).unwrap();
  assert_eq!(c.pragma_query_value(None,"user_version",|r|r.get::<_,u32>(0)).unwrap(),4);assert_eq!(c.query_row("SELECT COUNT(*) FROM documents",[],|r|r.get::<_,i64>(0)).unwrap(),1);assert_eq!(c.query_row("SELECT value FROM settings WHERE key='initialized'",[],|r|r.get::<_,String>(0)).unwrap(),"1");assert!(c.query_row("SELECT value FROM settings WHERE key='workspace.generation'",[],|r|r.get::<_,String>(0)).is_ok());
 }
 #[test] fn empty_version_three_database_initializes_and_seeds(){
  let mut c=uninitialized_db();c.pragma_update(None,"user_version",3).unwrap();initialize_database(&mut c).unwrap();let seed=doc(&uuid::Uuid::new_v4().to_string(),None);execute(&mut c,"init",&json!({"documents":[seed]})).unwrap();
  assert_eq!(c.query_row("SELECT COUNT(*) FROM documents",[],|r|r.get::<_,i64>(0)).unwrap(),1);assert_eq!(c.query_row("SELECT value FROM settings WHERE key='initialized'",[],|r|r.get::<_,String>(0)).unwrap(),"1");
 }
 #[test] fn uninitialized_database_rejects_mutations_until_init_runs(){
  let mut c=uninitialized_db();let id=uuid::Uuid::new_v4().to_string();assert!(execute(&mut c,"add",&json!({"doc":doc(&id,None)})).is_err());assert!(execute(&mut c,"upsert_literature",&json!({"item":{"id":uuid::Uuid::new_v4().to_string(),"title":"Paper","authors":"","year":null,"status":"未读","kind":"论文","noteId":null,"createdAt":"2026-01-01T00:00:00Z","updatedAt":"2026-01-01T00:00:00Z"}})).is_err());assert!(read_doc(&c,&id).unwrap().is_none());
  execute(&mut c,"init",&json!({"documents":[doc(&id,None)]})).unwrap();execute(&mut c,"add",&json!({"doc":doc(&uuid::Uuid::new_v4().to_string(),None)})).unwrap();
 }
 #[test] fn explicit_initialization_marks_existing_unmarked_data(){
  let mut c=uninitialized_db();let id=uuid::Uuid::new_v4().to_string();write_doc(&c,&doc(&id,None),true).unwrap();execute(&mut c,"initialize_existing",&json!({})).unwrap();
  assert_eq!(c.query_row("SELECT value FROM settings WHERE key='initialized'",[],|r|r.get::<_,String>(0)).unwrap(),"1");assert_eq!(c.pragma_query_value(None,"user_version",|r|r.get::<_,u32>(0)).unwrap(),4);assert!(read_doc(&c,&id).unwrap().is_some());execute(&mut c,"save",&json!({"id":id,"revision":0,"body":[],"text":"after"})).unwrap();
 }
 #[test] fn initialization_refuses_nonempty_unmarked_data(){let mut c=uninitialized_db();let id=uuid::Uuid::new_v4().to_string();let existing=doc(&id,None);write_doc(&c,&existing,true).unwrap();let seed=doc(&uuid::Uuid::new_v4().to_string(),None);assert!(execute(&mut c,"init",&json!({"documents":[seed]})).is_err());assert_eq!(all_docs(&c).unwrap(),vec![existing]);let marker:bool=c.query_row("SELECT EXISTS(SELECT 1 FROM settings WHERE key='initialized')",[],|r|r.get(0)).unwrap();assert!(!marker)}
 #[test] fn migration_rejects_missing_marker_before_version_change(){let mut c=uninitialized_db();let id=uuid::Uuid::new_v4().to_string();let original=doc(&id,None);write_doc(&c,&original,true).unwrap();c.pragma_update(None,"user_version",2).unwrap();assert!(initialize_database(&mut c).is_err());assert_eq!(c.pragma_query_value(None,"user_version",|r|r.get::<_,u32>(0)).unwrap(),2);assert_eq!(read_doc(&c,&id).unwrap().unwrap(),original)}
 #[test] fn migration_rejects_mismatched_database_record_ids(){let mut c=db();let key=uuid::Uuid::new_v4().to_string();let other=uuid::Uuid::new_v4().to_string();c.execute("INSERT INTO documents(id,data) VALUES(?1,?2)",params![key,doc(&other,None).to_string()]).unwrap();c.pragma_update(None,"user_version",2).unwrap();assert!(initialize_database(&mut c).is_err());assert_eq!(c.pragma_query_value(None,"user_version",|r|r.get::<_,u32>(0)).unwrap(),2);assert_eq!(c.query_row("SELECT count(*) FROM documents",[],|r|r.get::<_,u32>(0)).unwrap(),1)}
 #[test] fn isolated_sqlite_file_migrates_and_preserves_mixed_subtree_and_references(){
  let path=std::env::temp_dir().join(format!("nexus-folder-migration-{}.sqlite3",uuid::Uuid::new_v4()));let mut c=Connection::open(&path).unwrap();c.execute_batch("CREATE TABLE documents(id TEXT PRIMARY KEY,data TEXT NOT NULL); CREATE TABLE settings(key TEXT PRIMARY KEY,value TEXT NOT NULL); CREATE TABLE literature(id TEXT PRIMARY KEY,data TEXT NOT NULL); INSERT INTO settings VALUES('initialized','1'); INSERT INTO settings VALUES('literature_initialized','1'); PRAGMA user_version=2;").unwrap();
  let old_id=uuid::Uuid::new_v4().to_string();let mut legacy=doc(&old_id,None);legacy["title"]=json!("legacy");legacy["body"]=json!([{"type":"paragraph","content":"original text"}]);legacy["text"]=json!("original text");write_doc(&c,&legacy,true).unwrap();initialize_database(&mut c).unwrap();assert_eq!(read_doc(&c,&old_id).unwrap().unwrap(),legacy);
  let folder_id=uuid::Uuid::new_v4().to_string();let child_id=uuid::Uuid::new_v4().to_string();let mut folder=doc(&folder_id,Some(&old_id));folder["kind"]=json!("folder");execute(&mut c,"add",&json!({"doc":folder})).unwrap();let child=doc(&child_id,Some(&folder_id));execute(&mut c,"add",&json!({"doc":child})).unwrap();let body=json!([{"type":"paragraph","content":[{"type":"docRef","props":{"targetId":child_id,"label":"child"}}]}]);execute(&mut c,"save",&json!({"id":old_id,"revision":0,"body":body,"text":"child"})).unwrap();let destination=uuid::Uuid::new_v4().to_string();execute(&mut c,"add",&json!({"doc":doc(&destination,None)})).unwrap();execute(&mut c,"relocate",&json!({"id":folder_id,"targetId":destination,"placement":"inside"})).unwrap();assert_eq!(read_doc(&c,&folder_id).unwrap().unwrap()["parentId"],destination);assert_eq!(read_doc(&c,&child_id).unwrap().unwrap()["parentId"],folder_id);assert!(references(&read_doc(&c,&old_id).unwrap().unwrap()["body"]).contains(&child_id));execute(&mut c,"trash",&json!({"id":folder_id})).unwrap();assert!(execute(&mut c,"purge_documents",&json!({"ids":[folder_id]})).is_err());assert!(read_doc(&c,&child_id).unwrap().is_some());execute(&mut c,"restore",&json!({"id":folder_id})).unwrap();assert_eq!(read_doc(&c,&child_id).unwrap().unwrap()["parentId"],folder_id);assert_eq!(c.pragma_query_value(None,"user_version",|r|r.get::<_,u32>(0)).unwrap(),4);assert_eq!(c.query_row("PRAGMA quick_check",[],|r|r.get::<_,String>(0)).unwrap(),"ok");drop(c);std::fs::remove_file(path).unwrap();
 }
 #[test] fn migration_is_atomic_and_legacy_rejects_new_version(){let mut c=db();c.execute_batch("DROP TABLE document_versions").unwrap();let id=uuid::Uuid::new_v4().to_string();let legacy=doc(&id,None);write_doc(&c,&legacy,true).unwrap();c.pragma_update(None,"user_version",2).unwrap();initialize_database(&mut c).unwrap();assert_eq!(c.pragma_query_value(None,"user_version",|r|r.get::<_,u32>(0)).unwrap(),4);assert_eq!(read_doc(&c,&id).unwrap().unwrap(),legacy);let old_version=c.pragma_query_value(None,"user_version",|r|r.get::<_,u32>(0)).unwrap();assert!(old_version>2);let mut bad=db();bad.execute_batch("DROP TABLE document_versions").unwrap();let mut corrupt=doc(&id,None);corrupt["body"]=json!([{"type":"unknownBlock"}]);write_doc(&bad,&corrupt,true).unwrap();bad.pragma_update(None,"user_version",2).unwrap();assert!(initialize_database(&mut bad).is_err());assert_eq!(bad.pragma_query_value(None,"user_version",|r|r.get::<_,u32>(0)).unwrap(),2);assert_eq!(read_doc(&bad,&id).unwrap().unwrap(),corrupt)}
 #[test] fn folders_cannot_be_edited_or_referenced_and_cycles_are_rejected(){let mut c=db();let a=uuid::Uuid::new_v4().to_string();let b=uuid::Uuid::new_v4().to_string();let mut folder=doc(&a,None);folder["kind"]=json!("folder");execute(&mut c,"add",&json!({"doc":folder})).unwrap();let child=doc(&b,Some(&a));execute(&mut c,"add",&json!({"doc":child})).unwrap();assert!(execute(&mut c,"move",&json!({"id":a,"parentId":b})).is_err());assert!(execute(&mut c,"save",&json!({"id":a,"revision":0,"body":[],"text":""})).is_err());let body=json!([{"type":"paragraph","content":[{"type":"docRef","props":{"targetId":a,"label":"folder"}}]}]);assert!(execute(&mut c,"save",&json!({"id":b,"revision":0,"body":body,"text":""})).is_err());assert!(execute(&mut c,"update",&json!({"id":a,"changes":{"kind":"document"}})).is_err());}
 #[test] fn version_conflict_preserves_newer_content(){let mut c=db();let id=uuid::Uuid::new_v4().to_string();execute(&mut c,"add",&json!({"doc":doc(&id,None)})).unwrap();execute(&mut c,"save",&json!({"id":id,"revision":0,"body":[],"text":"new"})).unwrap();assert!(execute(&mut c,"save",&json!({"id":id,"revision":0,"body":[],"text":"old"})).is_err());assert_eq!(read_doc(&c,&id).unwrap().unwrap()["text"],"new");}
 #[test] fn purge_batches_is_atomic_and_preserves_other_children(){let mut c=db();let a=uuid::Uuid::new_v4().to_string();let b=uuid::Uuid::new_v4().to_string();let child=uuid::Uuid::new_v4().to_string();let source=uuid::Uuid::new_v4().to_string();for v in [doc(&a,None),doc(&b,Some(&a)),doc(&child,Some(&b)),doc(&source,None)]{execute(&mut c,"add",&json!({"doc":v})).unwrap();}execute(&mut c,"trash",&json!({"id":child})).unwrap();execute(&mut c,"trash",&json!({"id":a})).unwrap();let body=json!([{"type":"paragraph","content":[{"type":"docRef","props":{"targetId":b,"label":"B"}}]}]);execute(&mut c,"save",&json!({"id":source,"revision":0,"body":body,"text":"B"})).unwrap();assert!(execute(&mut c,"purge_documents",&json!({"ids":[a]})).is_err());assert!(read_doc(&c,&a).unwrap().is_some());execute(&mut c,"save",&json!({"id":source,"revision":1,"body":[],"text":""})).unwrap();let paper=uuid::Uuid::new_v4().to_string();let item=json!({"id":paper,"title":"Paper","authors":"","year":null,"status":"未读","kind":"论文","noteId":a,"createdAt":"2026-01-01T00:00:00Z","updatedAt":"2026-01-01T00:00:00Z"});execute(&mut c,"upsert_literature",&json!({"item":item})).unwrap();assert!(execute(&mut c,"purge_documents",&json!({"ids":[a]})).is_err());execute(&mut c,"delete_literature",&json!({"id":paper})).unwrap();assert!(execute(&mut c,"purge_documents",&json!({"ids":[a,source]})).is_err());execute(&mut c,"purge_documents",&json!({"ids":[a]})).unwrap();assert!(read_doc(&c,&a).unwrap().is_none());assert!(read_doc(&c,&b).unwrap().is_none());assert!(read_doc(&c,&child).unwrap().unwrap()["parentId"].is_null());assert_eq!(read_doc(&c,&child).unwrap().unwrap()["orphanedParentId"],b);execute(&mut c,"restore",&json!({"id":child})).unwrap();assert!(read_doc(&c,&child).unwrap().unwrap()["deletedAt"].is_null());assert!(read_doc(&c,&child).unwrap().unwrap()["orphanedParentId"].is_null());}
 #[test] fn relocate_reorders_and_rejects_cycles(){let mut c=db();let a=uuid::Uuid::new_v4().to_string();let b=uuid::Uuid::new_v4().to_string();let d=uuid::Uuid::new_v4().to_string();let mut one=doc(&a,None);one["order"]=json!(0);let mut two=doc(&b,None);two["order"]=json!(1);let mut three=doc(&d,None);three["order"]=json!(2);for v in [one,two,three]{execute(&mut c,"add",&json!({"doc":v})).unwrap();}for (id,order) in [(&a,0),(&b,1),(&d,2)]{let mut stored=read_doc(&c,id).unwrap().unwrap();stored["order"]=json!(order);write_doc(&c,&stored,false).unwrap();}execute(&mut c,"relocate",&json!({"id":d,"targetId":a,"placement":"before"})).unwrap();assert_eq!(read_doc(&c,&d).unwrap().unwrap()["order"],0);execute(&mut c,"relocate",&json!({"id":b,"targetId":a,"placement":"inside"})).unwrap();assert_eq!(read_doc(&c,&b).unwrap().unwrap()["parentId"],a);assert!(execute(&mut c,"relocate",&json!({"id":a,"targetId":b,"placement":"inside"})).is_err());assert!(read_doc(&c,&a).unwrap().unwrap()["parentId"].is_null());execute(&mut c,"relocate",&json!({"id":b,"targetId":d,"placement":"after"})).unwrap();assert!(read_doc(&c,&b).unwrap().unwrap()["parentId"].is_null());assert_eq!(read_doc(&c,&b).unwrap().unwrap()["order"],1);}
 #[test] fn bulk_restore_is_atomic_and_preserves_selected_parents(){let mut c=db();let a=uuid::Uuid::new_v4().to_string();let b=uuid::Uuid::new_v4().to_string();let g=uuid::Uuid::new_v4().to_string();let other=uuid::Uuid::new_v4().to_string();for v in [doc(&a,None),doc(&b,Some(&a)),doc(&g,Some(&b)),doc(&other,None)]{execute(&mut c,"add",&json!({"doc":v})).unwrap();}execute(&mut c,"trash",&json!({"id":b})).unwrap();execute(&mut c,"trash",&json!({"id":a})).unwrap();execute(&mut c,"trash",&json!({"id":other})).unwrap();assert!(execute(&mut c,"restore_documents",&json!({"ids":[a,other,"missing"]})).is_err());assert!(!read_doc(&c,&a).unwrap().unwrap()["deletedAt"].is_null());assert!(!read_doc(&c,&other).unwrap().unwrap()["deletedAt"].is_null());execute(&mut c,"restore_documents",&json!({"ids":[b,a]})).unwrap();assert_eq!(read_doc(&c,&b).unwrap().unwrap()["parentId"],a);assert_eq!(read_doc(&c,&g).unwrap().unwrap()["parentId"],b);assert!(read_doc(&c,&g).unwrap().unwrap()["deletedAt"].is_null());assert!(!read_doc(&c,&other).unwrap().unwrap()["deletedAt"].is_null());}
 #[test] fn restore_child_subtree_independently(){let mut c=db();let a=uuid::Uuid::new_v4().to_string();let b=uuid::Uuid::new_v4().to_string();let d=uuid::Uuid::new_v4().to_string();let sibling=uuid::Uuid::new_v4().to_string();for v in [doc(&a,None),doc(&b,Some(&a)),doc(&d,Some(&b)),doc(&sibling,Some(&a))]{execute(&mut c,"add",&json!({"doc":v})).unwrap();}execute(&mut c,"trash",&json!({"id":a})).unwrap();execute(&mut c,"restore",&json!({"id":b})).unwrap();assert!(read_doc(&c,&b).unwrap().unwrap()["parentId"].is_null());assert!(read_doc(&c,&d).unwrap().unwrap()["deletedAt"].is_null());assert!(!read_doc(&c,&a).unwrap().unwrap()["deletedAt"].is_null());assert!(!read_doc(&c,&sibling).unwrap().unwrap()["deletedAt"].is_null());execute(&mut c,"purge_documents",&json!({"ids":[a]})).unwrap();assert!(read_doc(&c,&b).unwrap().is_some());assert!(read_doc(&c,&d).unwrap().is_some());assert!(read_doc(&c,&sibling).unwrap().is_none());}
 #[test] fn rejects_cycles_and_restores_only_same_batch(){let mut c=db();let a=uuid::Uuid::new_v4().to_string();let b=uuid::Uuid::new_v4().to_string();let d=uuid::Uuid::new_v4().to_string();for v in [doc(&a,None),doc(&b,Some(&a)),doc(&d,Some(&b))]{execute(&mut c,"add",&json!({"doc":v})).unwrap();}assert!(execute(&mut c,"move",&json!({"id":a,"parentId":d})).is_err());execute(&mut c,"trash",&json!({"id":d})).unwrap();execute(&mut c,"trash",&json!({"id":a})).unwrap();execute(&mut c,"restore",&json!({"id":a})).unwrap();assert!(read_doc(&c,&b).unwrap().unwrap()["deletedAt"].is_null());assert!(!read_doc(&c,&d).unwrap().unwrap()["deletedAt"].is_null());}
 #[test] fn pdf_link_validation_preserves_legacy_and_rejects_unsafe_updates(){
  let mut c=db();let id=uuid::Uuid::new_v4().to_string();let mut item=json!({"id":id,"title":"Paper","authors":"","year":null,"status":"未读","kind":"论文","noteId":null,"createdAt":"2026-01-01T00:00:00Z","updatedAt":"2026-01-01T00:00:00Z"});
  execute(&mut c,"upsert_literature",&json!({"item":item})).unwrap();item["pdfPath"]=json!("https://example.org/file.pdf");assert!(execute(&mut c,"upsert_literature",&json!({"item":item})).is_err());assert!(all_literature(&c).unwrap()[0].get("pdfPath").is_none());
  item["pdfPath"]=json!("C:\\Papers\\paper.pdf");execute(&mut c,"upsert_literature",&json!({"item":item})).unwrap();assert_eq!(all_literature(&c).unwrap()[0]["pdfPath"],item["pdfPath"]);
  item["pdfPath"]=json!({"legacy":"unknown"});assert!(validate_literature(&[item],&[]).is_ok());
 }
 #[test] fn literature_backup_rejects_bad_reference_without_replacing_data(){let mut c=db();let id=uuid::Uuid::new_v4().to_string();let paper=uuid::Uuid::new_v4().to_string();let d=doc(&id,None);execute(&mut c,"add",&json!({"doc":d})).unwrap();let item=json!({"id":paper,"title":"论文","authors":"作者","year":2024,"status":"未读","kind":"论文","noteId":id,"createdAt":"2026-01-01T00:00:00Z","updatedAt":"2026-01-01T00:00:00Z"});execute(&mut c,"upsert_literature",&json!({"item":item})).unwrap();let before=execute(&mut c,"export_data",&json!({})).unwrap();let mut bad=item.clone();bad["noteId"]=json!(uuid::Uuid::new_v4().to_string());assert!(execute(&mut c,"replace_documents",&json!({"documents":[d],"literature":[bad]})).is_err());assert_eq!(execute(&mut c,"export_data",&json!({})).unwrap(),before);}

 #[test] fn version_three_startup_repairs_active_relations_and_records_report(){
  let mut c=db();c.execute_batch("DROP TABLE document_versions").unwrap();let parent=uuid::Uuid::new_v4().to_string();let child=uuid::Uuid::new_v4().to_string();let orphan=uuid::Uuid::new_v4().to_string();
  let mut deleted=doc(&parent,None);deleted["deletedAt"]=json!("2026-01-01T00:00:00Z");deleted["deletionBatch"]=json!(uuid::Uuid::new_v4().to_string());
  let active_child=doc(&child,Some(&parent));let mut active_orphan=doc(&orphan,None);active_orphan["orphanedParentId"]=json!(uuid::Uuid::new_v4().to_string());
  for item in [deleted,active_child,active_orphan]{write_doc(&c,&item,true).unwrap();}
  c.pragma_update(None,"user_version",3).unwrap();initialize_database(&mut c).unwrap();
  assert!(read_doc(&c,&child).unwrap().unwrap()["parentId"].is_null());assert!(read_doc(&c,&child).unwrap().unwrap()["orphanedParentId"].is_null());assert!(read_doc(&c,&orphan).unwrap().unwrap()["orphanedParentId"].is_null());
  let report:Option<String>=c.query_row("SELECT value FROM settings WHERE key='data.repairReport'",[],|r|r.get(0)).optional().unwrap();assert!(report.unwrap().contains("\"count\":2"));
 }
 #[test] fn restore_generation_rejects_stale_saves(){
  let mut c=db();let id=uuid::Uuid::new_v4().to_string();execute(&mut c,"add",&json!({"doc":doc(&id,None)})).unwrap();execute(&mut c,"save",&json!({"id":id,"revision":0,"body":[],"text":"first","generation":1})).unwrap();
  c.execute("INSERT INTO settings VALUES('data.repairReport','stale')",[]).unwrap();let current=read_doc(&c,&id).unwrap().unwrap();let next=execute(&mut c,"replace_documents",&json!({"documents":[current],"literature":[]})).unwrap();assert_eq!(next,json!(2));assert!(c.query_row("SELECT value FROM settings WHERE key='data.repairReport'",[],|r|r.get::<_,String>(0)).optional().unwrap().is_none());
  assert!(execute(&mut c,"save",&json!({"id":id,"revision":1,"body":[],"text":"stale","generation":1})).is_err());
  assert!(execute(&mut c,"move",&json!({"id":id,"parentId":null,"generation":1})).is_err());
  assert!(execute(&mut c,"trash",&json!({"id":id,"generation":1})).is_err());
  assert!(execute(&mut c,"set_setting",&json!({"key":"theme","value":"dark","generation":1})).is_err());
  assert!(execute(&mut c,"set_setting",&json!({"key":"theme","value":"dark"})).is_err());
  assert!(execute(&mut c,"set_setting",&json!({"key":"theme","value":"dark","generation":2})).is_ok());
  assert!(execute(&mut c,"delete_setting",&json!({"key":"theme","generation":1})).is_err());
  let stale_doc=read_doc(&c,&id).unwrap().unwrap();assert!(execute(&mut c,"replace_documents",&json!({"documents":[stale_doc],"literature":[],"generation":1})).is_err());
  assert!(execute(&mut c,"save",&json!({"id":id,"revision":1,"body":[],"text":"fresh","generation":2})).is_ok());
 }
 #[test] fn recovery_add_does_not_depend_on_unrelated_invalid_rows(){
  let mut c=db();let bad_id=uuid::Uuid::new_v4().to_string();let mut bad=doc(&bad_id,None);bad["body"]=json!([null]);write_doc(&c,&bad,true).unwrap();
  let normal_id=uuid::Uuid::new_v4().to_string();execute(&mut c,"add",&json!({"doc":doc(&normal_id,None)})).unwrap();assert!(read_doc(&c,&normal_id).unwrap().is_some());
  let copy_id=uuid::Uuid::new_v4().to_string();let mut copy=doc(&copy_id,None);copy["body"]=json!([{"type":"paragraph","content":[{"type":"docRef","props":{"targetId":uuid::Uuid::new_v4().to_string(),"label":"missing"}}]}]);
  execute(&mut c,"add_recovery",&json!({"doc":copy})).unwrap();let stored=read_doc(&c,&copy_id).unwrap().unwrap();assert!(stored["body"].to_string().contains("引用目标不可用"));assert!(references(&stored["body"]).is_empty());
 }
 #[test] fn list_returns_metadata_while_get_returns_the_body(){
  let mut c=db();let id=uuid::Uuid::new_v4().to_string();let mut item=doc(&id,None);item["body"]=json!([{"type":"paragraph","content":"body"}]);item["text"]=json!("body");execute(&mut c,"add",&json!({"doc":item})).unwrap();
  let list=execute(&mut c,"list",&json!({})).unwrap();assert!(list[0]["body"].as_array().unwrap().is_empty());
  let full=execute(&mut c,"get",&json!({"id":id})).unwrap();assert_eq!(full["body"].as_array().unwrap().len(),1);
 }
 #[test] fn add_computes_links_and_purge_uses_fresh_relations(){
  let mut c=db();let target=uuid::Uuid::new_v4().to_string();execute(&mut c,"add",&json!({"doc":doc(&target,None)})).unwrap();
  let source=uuid::Uuid::new_v4().to_string();let mut item=doc(&source,None);item["body"]=json!([{"type":"paragraph","content":[{"type":"docRef","props":{"targetId":target.clone(),"label":"target"}}]}]);item["links"]=json!([]);execute(&mut c,"add",&json!({"doc":item})).unwrap();assert_eq!(read_doc(&c,&source).unwrap().unwrap()["links"],json!([target]));
  let stale=uuid::Uuid::new_v4().to_string();let mut legacy=doc(&stale,None);legacy["body"]=json!([{"type":"paragraph","content":[{"type":"docRef","props":{"targetId":target.clone(),"label":"target"}}]}]);legacy["links"]=json!([]);write_doc(&c,&legacy,true).unwrap();
  execute(&mut c,"trash",&json!({"id":target})).unwrap();assert!(execute(&mut c,"purge_documents",&json!({"ids":[target]})).is_err());
 }
 #[test] fn save_extracts_and_removes_reference_edges(){let mut c=db();let a=uuid::Uuid::new_v4().to_string();let b=uuid::Uuid::new_v4().to_string();for v in [doc(&a,None),doc(&b,None)]{execute(&mut c,"add",&json!({"doc":v})).unwrap();}let link=json!({"type":"docRef","props":{"targetId":b,"label":"B"}});let body=json!([{"type":"paragraph","content":[link,link]}]);let saved=execute(&mut c,"save",&json!({"id":a,"revision":0,"body":body,"text":"B"})).unwrap();assert_eq!(saved["links"],json!([b]));let saved=execute(&mut c,"save",&json!({"id":a,"revision":1,"body":[],"text":""})).unwrap();assert_eq!(saved["links"],json!([]));}

 #[test] fn malformed_reference_cannot_replace_content(){let mut c=db();let a=uuid::Uuid::new_v4().to_string();execute(&mut c,"add",&json!({"doc":doc(&a,None)})).unwrap();let body=json!([{"type":"paragraph","content":[{"type":"docRef","props":{"targetId":"bad","label":"x"}}]}]);assert!(execute(&mut c,"save",&json!({"id":a,"revision":0,"body":body,"text":"x"})).is_err());assert_eq!(read_doc(&c,&a).unwrap().unwrap()["revision"],0);}

 #[test] fn inline_formula_is_saved_and_invalid_formula_rejected(){let mut c=db();let id=uuid::Uuid::new_v4().to_string();execute(&mut c,"add",&json!({"doc":doc(&id,None)})).unwrap();let body=json!([{"type":"paragraph","content":[{"type":"inlineMath","props":{"latex":"q_{m}"}}]}]);execute(&mut c,"save",&json!({"id":id,"revision":0,"body":body,"text":"q_{m}"})).unwrap();assert_eq!(read_doc(&c,&id).unwrap().unwrap()["body"],body);let bad=json!([{"type":"paragraph","content":[{"type":"inlineMath","props":{"latex":42}}]}]);assert!(execute(&mut c,"save",&json!({"id":id,"revision":1,"body":bad,"text":"bad"})).is_err());assert_eq!(read_doc(&c,&id).unwrap().unwrap()["body"],body);}

 #[test] fn single_instance_lock_excludes_a_second_writer(){let name=format!("Local\\Nexus.Test.{}",uuid::Uuid::new_v4());let guard=acquire_instance(&name).unwrap().unwrap();assert!(acquire_instance(&name).unwrap().is_none());drop(guard);assert!(acquire_instance(&name).unwrap().is_some());}
 #[test] fn version_four_requires_history_schema_and_rejects_future_versions(){let mut c=db();c.execute_batch("DROP TABLE document_versions").unwrap();c.pragma_update(None,"user_version",4).unwrap();assert!(initialize_database(&mut c).is_err());let mut c=db();c.pragma_update(None,"user_version",5).unwrap();assert!(initialize_database(&mut c).is_err());}
 #[test] fn history_commands_roundtrip_and_detect_conflicts(){let mut c=db();let id=uuid::Uuid::new_v4().to_string();execute(&mut c,"add",&json!({"doc":doc(&id,None)})).unwrap();execute(&mut c,"save",&json!({"id":id,"revision":0,"body":[{"type":"paragraph","content":"第一版"}],"text":"第一版"})).unwrap();assert_eq!(execute(&mut c,"history_record",&json!({"documentId":id,"reason":"manual","generation":1})).unwrap(),json!(true));let versions=execute(&mut c,"history_list",&json!({"documentId":id,"generation":1})).unwrap();assert_eq!(versions.as_array().unwrap().len(),1);let version=versions[0]["id"].as_str().unwrap().to_string();let preview=execute(&mut c,"history_preview",&json!({"documentId":id,"id":version,"generation":1})).unwrap();assert_eq!(preview["text"],"第一版");execute(&mut c,"save",&json!({"id":id,"revision":1,"body":[{"type":"paragraph","content":"第二版"}],"text":"第二版","generation":1})).unwrap();let restored=execute(&mut c,"history_restore",&json!({"documentId":id,"id":version,"revision":2,"title":"A","generation":1})).unwrap();assert_eq!(restored["document"]["text"],"第一版");assert!(restored["historyWarning"].is_null());assert_eq!(read_doc(&c,&id).unwrap().unwrap()["revision"],3);let list=execute(&mut c,"history_list",&json!({"documentId":id,"generation":1})).unwrap();assert_eq!(list.as_array().unwrap().len(),2);assert!(execute(&mut c,"history_restore",&json!({"documentId":id,"id":version,"revision":2,"title":"A","generation":1})).is_err());assert_eq!(read_doc(&c,&id).unwrap().unwrap()["text"],"第一版");}
 #[test] fn restore_keeps_selected_version_during_pre_restore_retention(){
  let mut c=db();let id=uuid::Uuid::new_v4().to_string();execute(&mut c,"add",&json!({"doc":doc(&id,None)})).unwrap();
  execute(&mut c,"history_record",&json!({"documentId":id,"reason":"manual","generation":1})).unwrap();
  let version=execute(&mut c,"history_list",&json!({"documentId":id,"generation":1})).unwrap()[0]["id"].as_str().unwrap().to_owned();
  c.execute("UPDATE document_versions SET createdAt='2020-01-01T00:00:00.000Z' WHERE id=?1",[&version]).unwrap();
  execute(&mut c,"update",&json!({"id":id,"changes":{"title":"changed"},"generation":1})).unwrap();
  let restored=execute(&mut c,"history_restore",&json!({"documentId":id,"id":version,"revision":0,"title":"changed","generation":1})).unwrap();
  assert_eq!(restored["document"]["title"],"A");assert!(history::preview(&c,&id,&version).unwrap().is_some());
 }

}
