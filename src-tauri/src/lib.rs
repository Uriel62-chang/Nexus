use rusqlite::{params, Connection, OpenFlags, OptionalExtension, TransactionBehavior};
use serde_json::{json, Value};
use tauri::Manager;
use std::{collections::{HashSet,BTreeSet}, time::Duration};
mod storage_move;
static STORAGE_LOCK:std::sync::Mutex<()>=std::sync::Mutex::new(());

fn str_field<'a>(v: &'a Value, key: &str) -> Result<&'a str, String> {
    v.get(key).and_then(Value::as_str).ok_or_else(|| format!("missing {key}"))
}
fn read_doc(conn: &Connection, id: &str) -> Result<Option<Value>, String> {
    let raw: Option<String> = conn.query_row("SELECT data FROM documents WHERE id=?1", [id], |r| r.get(0)).optional().map_err(|e| e.to_string())?;
    raw.map(|s| serde_json::from_str(&s).map_err(|e| e.to_string())).transpose()
}
fn all_docs(conn: &Connection) -> Result<Vec<Value>, String> {
    let mut stmt=conn.prepare("SELECT data FROM documents").map_err(|e|e.to_string())?;
    let rows=stmt.query_map([],|r|r.get::<_,String>(0)).map_err(|e|e.to_string())?;
    rows.map(|r|serde_json::from_str(&r.map_err(|e|e.to_string())?).map_err(|e|e.to_string())).collect()
}
fn write_doc(conn:&Connection, doc:&Value, insert:bool)->Result<(),String>{
    let id=str_field(doc,"id")?; uuid::Uuid::parse_str(id).map_err(|e|e.to_string())?;
    let data=serde_json::to_string(doc).map_err(|e|e.to_string())?;
    let sql=if insert {"INSERT INTO documents(id,data) VALUES (?1,?2)"} else {"UPDATE documents SET data=?2 WHERE id=?1"};
    if conn.execute(sql,params![id,data]).map_err(|e|e.to_string())? != 1 {return Err("文档不存在".into())} Ok(())
}
fn extract_references(value:&Value,ids:&mut BTreeSet<String>){match value{Value::Array(items)=>for item in items{extract_references(item,ids)},Value::Object(map)=>{if map.get("type").and_then(Value::as_str)==Some("docRef"){if let Some(id)=map.get("props").and_then(|p|p.get("targetId")).and_then(Value::as_str){ids.insert(id.to_owned());}}for v in map.values(){extract_references(v,ids)}},_=>{}}}
fn references(body:&Value)->Vec<String>{let mut ids=BTreeSet::new();extract_references(body,&mut ids);ids.into_iter().collect()}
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
fn validate_documents(docs:&[Value])->Result<(),String>{
    let mut ids=HashSet::new();
    for d in docs {let id=str_field(d,"id")?;uuid::Uuid::parse_str(id).map_err(|e|e.to_string())?;if !ids.insert(id.to_owned()) {return Err("文档 ID 重复".into())}if !d["title"].is_string()||!d["body"].is_array()||!d["text"].is_string()||!d["favorite"].is_boolean()||!d["revision"].is_u64()||!d["order"].is_number(){return Err("文档字段无效".into())}for key in ["createdAt","updatedAt"]{chrono::DateTime::parse_from_rfc3339(str_field(d,key)?).map_err(|e|e.to_string())?;}for key in ["parentId","deletedAt","deletionBatch"]{if d.get(key).is_none()||(!d[key].is_null()&&!d[key].is_string()){return Err("文档关系字段无效".into())}}if d["deletedAt"].is_null()!=d["deletionBatch"].is_null(){return Err("删除批次无效".into())}if let Some(batch)=d["deletionBatch"].as_str(){uuid::Uuid::parse_str(batch).map_err(|e|e.to_string())?;}if let Some(deleted)=d["deletedAt"].as_str(){chrono::DateTime::parse_from_rfc3339(deleted).map_err(|e|e.to_string())?;}validate_blocks(&d["body"],0)?;}
    for d in docs {validate_custom_nodes(&d["body"])?;for target in references(&d["body"]){if !ids.contains(&target){return Err("文档引用目标不存在".into())}}}
    for d in docs {let mut seen=HashSet::from([str_field(d,"id")?.to_owned()]);let mut parent=d["parentId"].as_str();while let Some(id)=parent{if !seen.insert(id.to_owned()){return Err("文档树存在循环".into())}let p=docs.iter().find(|x|x["id"]==id).ok_or("父文档不存在")?;parent=p["parentId"].as_str();}}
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
      if !item["noteId"].is_null(){let note=str_field(item,"noteId")?;if !docs.iter().any(|d|d["id"]==note){return Err("关联笔记不存在".into())}}
    }Ok(())
}
fn all_literature(conn:&Connection)->Result<Vec<Value>,String>{let mut stmt=conn.prepare("SELECT data FROM literature").map_err(|e|e.to_string())?;let rows=stmt.query_map([],|r|r.get::<_,String>(0)).map_err(|e|e.to_string())?;rows.map(|r|serde_json::from_str(&r.map_err(|e|e.to_string())?).map_err(|e|e.to_string())).collect()}
fn write_literature(conn:&Connection,item:&Value)->Result<(),String>{let id=str_field(item,"id")?;let data=serde_json::to_string(item).map_err(|e|e.to_string())?;conn.execute("INSERT INTO literature(id,data) VALUES(?1,?2) ON CONFLICT(id) DO UPDATE SET data=excluded.data",params![id,data]).map_err(|e|e.to_string())?;Ok(())}
fn timestamp()->String{chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis,true)}
// A configured database must already exist. Never silently create a new empty
// workspace when a relocated drive or file is unavailable.
fn read_database_location(config:&std::path::Path)->Result<Option<std::path::PathBuf>,String>{
 let bytes=match std::fs::read(config){Ok(bytes)=>bytes,Err(e) if e.kind()==std::io::ErrorKind::NotFound=>return Ok(None),Err(e)=>return Err(format!("无法读取数据位置配置 {}：{e}",config.display()))};
 let value:Value=serde_json::from_slice(&bytes).map_err(|e|format!("数据位置配置无效：{e}"))?;
 let path=value.get("databasePath").and_then(Value::as_str).filter(|s|!s.trim().is_empty()).ok_or("数据位置配置缺少数据库路径")?;
 let path=std::path::PathBuf::from(path);
 if !path.is_absolute(){return Err("数据位置必须为绝对路径".into())}
 match std::fs::metadata(&path){Ok(info) if info.is_file()=>Ok(Some(path)),Ok(_)=>Err("配置的数据位置不是文件".into()),Err(e)=>Err(format!("无法访问配置的数据库 {}：{e}",path.display()))}
}
fn database_location(dir:&std::path::Path,exe_dir:&std::path::Path)->Result<(std::path::PathBuf,bool),String>{
 // An explicit configuration next to the executable makes a portable install
 // independent of Windows application-data redirection.
 for config in [exe_dir.join("storage-location.json"),dir.join("storage-location.json")]{if let Some(path)=read_database_location(&config)?{return Ok((path,true))}}
 std::fs::create_dir_all(dir).map_err(|e|e.to_string())?;Ok((dir.join("nexus.sqlite3"),false))
}
fn open_database(path:&std::path::Path,configured:bool)->Result<Connection,String>{
 if configured {Connection::open_with_flags(path,OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NO_MUTEX)} else {Connection::open(path)}.map_err(|e|format!("无法打开数据库 {}：{e}",path.display()))
}
fn db_path(app:&tauri::AppHandle)->Result<(std::path::PathBuf,bool),String>{let dir=app.path().app_data_dir().map_err(|e|e.to_string())?;let exe=std::env::current_exe().map_err(|e|format!("无法确定程序位置：{e}"))?;let exe_dir=exe.parent().ok_or("无法确定程序目录")?;database_location(&dir,exe_dir)}
#[tauri::command]
fn repository(app:tauri::AppHandle,operation:String,payload:Value)->Result<Value,String>{
    let _guard=STORAGE_LOCK.lock().map_err(|_|"数据库操作锁不可用")?;
    let (path,configured)=db_path(&app)?;if operation=="location" {return Ok(json!(path.to_string_lossy()))}
    let mut conn=open_database(&path,configured)?;
    conn.busy_timeout(Duration::from_secs(5)).map_err(|e|e.to_string())?;
    let version:u32=conn.query_row("PRAGMA user_version",[],|r|r.get(0)).map_err(|e|e.to_string())?;if version>2{return Err("不支持的数据库版本".into())}
    conn.execute_batch("PRAGMA foreign_keys=ON; CREATE TABLE IF NOT EXISTS documents(id TEXT PRIMARY KEY, data TEXT NOT NULL); CREATE TABLE IF NOT EXISTS settings(key TEXT PRIMARY KEY,value TEXT NOT NULL); CREATE TABLE IF NOT EXISTS literature(id TEXT PRIMARY KEY,data TEXT NOT NULL); PRAGMA user_version=2;").map_err(|e|e.to_string())?;
    execute(&mut conn,&operation,&payload)
}
fn execute(conn:&mut Connection,operation:&str,payload:&Value)->Result<Value,String>{
    let tx=conn.transaction_with_behavior(TransactionBehavior::Immediate).map_err(|e|e.to_string())?;
    let result=match operation {
      "list"=>json!(all_docs(&tx)?),
      "get"=>json!(read_doc(&tx,str_field(&payload,"id")?)?),
      "get_setting"=>{let v:Option<String>=tx.query_row("SELECT value FROM settings WHERE key=?1",[str_field(&payload,"key")?],|r|r.get(0)).optional().map_err(|e|e.to_string())?;json!(v)},
      "set_setting"=>{tx.execute("INSERT INTO settings(key,value) VALUES(?1,?2) ON CONFLICT(key) DO UPDATE SET value=excluded.value",params![str_field(&payload,"key")?,str_field(&payload,"value")?]).map_err(|e|e.to_string())?;Value::Null},
      "delete_setting"=>{tx.execute("DELETE FROM settings WHERE key=?1",[str_field(&payload,"key")?]).map_err(|e|e.to_string())?;Value::Null},
      "init"=>{let exists:bool=tx.query_row("SELECT EXISTS(SELECT 1 FROM settings WHERE key='initialized')",[],|r|r.get(0)).map_err(|e|e.to_string())?;if !exists {for d in payload["documents"].as_array().ok_or("缺少示例文档")? {write_doc(&tx,d,true)?} tx.execute("INSERT INTO settings VALUES('initialized','1')",[]).map_err(|e|e.to_string())?;}Value::Null},
      "init_literature"=>{let exists:bool=tx.query_row("SELECT EXISTS(SELECT 1 FROM settings WHERE key='literature_initialized')",[],|r|r.get(0)).map_err(|e|e.to_string())?;if !exists{let items=payload["items"].as_array().ok_or("无效文献")?;validate_literature(items,&all_docs(&tx)?)?;for item in items{write_literature(&tx,item)?}tx.execute("INSERT INTO settings VALUES('literature_initialized','1')",[]).map_err(|e|e.to_string())?;}Value::Null},
      "list_literature"=>json!(all_literature(&tx)?),
      "upsert_literature"=>{let item=&payload["item"];validate_literature(std::slice::from_ref(item),&all_docs(&tx)?)?;write_literature(&tx,item)?;Value::Null},
      "delete_literature"=>{tx.execute("DELETE FROM literature WHERE id=?1",[str_field(&payload,"id")?]).map_err(|e|e.to_string())?;Value::Null},
      "export_data"=>json!({"documents":all_docs(&tx)?,"literature":all_literature(&tx)?}),
      "replace_documents"=>{let docs=payload["documents"].as_array().ok_or("无效文档")?;let items=payload["literature"].as_array().ok_or("无效文献")?;validate_documents(docs)?;validate_literature(items,docs)?;tx.execute("DELETE FROM documents",[]).map_err(|e|e.to_string())?;tx.execute("DELETE FROM literature",[]).map_err(|e|e.to_string())?;for d in docs{let mut copy=d.clone();copy["links"]=json!(references(&copy["body"]));write_doc(&tx,&copy,true)?}for item in items{write_literature(&tx,item)?}tx.execute("DELETE FROM settings WHERE key IN ('current','recent')",[]).map_err(|e|e.to_string())?;for key in ["initialized","literature_initialized"]{tx.execute("INSERT INTO settings(key,value) VALUES(?1,'1') ON CONFLICT(key) DO UPDATE SET value='1'",[key]).map_err(|e|e.to_string())?;}Value::Null},
      "add"=>{write_doc(&tx,&payload["doc"],true)?;Value::Null},
      "update"=>{let id=str_field(&payload,"id")?;let mut d=read_doc(&tx,id)?.ok_or("文档不存在")?;let changes=payload["changes"].as_object().ok_or("无效变更")?;for key in ["title","favorite","updatedAt"] {if let Some(v)=changes.get(key){d[key]=v.clone()}}write_doc(&tx,&d,false)?;Value::Null},
      "save"=>{let id=str_field(&payload,"id")?;let mut d=read_doc(&tx,id)?.ok_or("文档不存在")?;if !d["deletedAt"].is_null(){return Err("文档已删除".into())}let revision=payload["revision"].as_u64().ok_or("无效版本")?;if d["revision"].as_u64()!=Some(revision){return Err("版本冲突".into())}if !payload["body"].is_array(){return Err("无效正文".into())}validate_blocks(&payload["body"],0)?;validate_custom_nodes(&payload["body"])?;let links=references(&payload["body"]);for target in &links{if read_doc(&tx,target)?.is_none(){return Err("引用目标不存在".into())}}d["body"]=payload["body"].clone();d["links"]=json!(links);d["text"]=json!(str_field(&payload,"text")?);d["revision"]=json!(revision+1);d["updatedAt"]=json!(timestamp());write_doc(&tx,&d,false)?;d},
      "move"=>{let id=str_field(&payload,"id")?;let mut d=read_doc(&tx,id)?.ok_or("文档不存在")?;let mut p=payload["parentId"].as_str().map(str::to_owned);let mut seen=HashSet::new();while let Some(ref x)=p{if x==id || !seen.insert(x.clone()){return Err("不能移动到自身或后代".into())}let parent=read_doc(&tx,x)?.ok_or("父文档不存在")?;if !parent["deletedAt"].is_null(){return Err("父文档已删除".into())}p=parent["parentId"].as_str().map(str::to_owned)}d["parentId"]=payload["parentId"].clone();d["updatedAt"]=json!(timestamp());write_doc(&tx,&d,false)?;Value::Null},
      "relocate"=>{let id=str_field(&payload,"id")?;let target_id=str_field(&payload,"targetId")?;let placement=str_field(&payload,"placement")?;if !["before","after","inside"].contains(&placement){return Err("无效移动位置".into())}let mut docs=all_docs(&tx)?;let source=docs.iter().find(|d|d["id"]==id&&d["deletedAt"].is_null()).ok_or("文档不存在或已删除")?.clone();let target=docs.iter().find(|d|d["id"]==target_id&&d["deletedAt"].is_null()).ok_or("文档不存在或已删除")?.clone();if id==target_id{return Err("不能移动到自身或后代".into())}let parent_id=if placement=="inside"{Some(target_id.to_owned())}else{target["parentId"].as_str().map(str::to_owned)};let mut parent=parent_id.clone();let mut seen=HashSet::new();while let Some(ref p)=parent{if p==id||!seen.insert(p.clone()){return Err("不能移动到自身或后代".into())}let item=docs.iter().find(|d|d["id"]==*p&&d["deletedAt"].is_null()).ok_or("父文档不存在或已删除")?;parent=item["parentId"].as_str().map(str::to_owned)}let mut siblings:Vec<Value>=docs.drain(..).filter(|d|d["deletedAt"].is_null()&&d["parentId"].as_str()==parent_id.as_deref()&&d["id"]!=id).collect();siblings.sort_by(|a,b|a["order"].as_f64().unwrap_or(0.0).total_cmp(&b["order"].as_f64().unwrap_or(0.0)).then_with(||a["id"].as_str().cmp(&b["id"].as_str())));let index=if placement=="inside"{siblings.len()}else{siblings.iter().position(|d|d["id"]==target_id).ok_or("目标文档不存在")?+usize::from(placement=="after")};let mut moved=source;moved["parentId"]=json!(parent_id);moved["updatedAt"]=json!(timestamp());siblings.insert(index,moved);for (order,d) in siblings.iter_mut().enumerate(){d["order"]=json!(order);write_doc(&tx,d,false)?}Value::Null},
      "trash"=>{let id=str_field(&payload,"id")?;let mut docs=all_docs(&tx)?;if !docs.iter().any(|d|d["id"]==id && d["deletedAt"].is_null()){return Err("文档不存在".into())}let mut ids=HashSet::from([id.to_owned()]);loop{let old=ids.len();for d in &docs{if d["deletedAt"].is_null() && d["parentId"].as_str().is_some_and(|p|ids.contains(p)){ids.insert(str_field(d,"id")?.to_owned());}}if old==ids.len(){break}}let batch=uuid::Uuid::new_v4().to_string();let now=timestamp();for d in &mut docs{if ids.contains(str_field(d,"id")?){d["deletedAt"]=json!(now);d["deletionBatch"]=json!(batch);write_doc(&tx,d,false)?}}Value::Null},
      "purge_documents"=>{let requested=payload["ids"].as_array().filter(|v|!v.is_empty()).ok_or("未选择文档")?;let mut docs=all_docs(&tx)?;let mut batches=HashSet::new();for id in requested{let id=id.as_str().ok_or("文档 ID 无效")?;let root=docs.iter().find(|d|d["id"]==id).ok_or("文档不存在")?;if root["deletedAt"].is_null(){return Err("只能彻底删除回收站中的文档".into())}batches.insert(str_field(root,"deletionBatch")?.to_owned());}let ids:HashSet<String>=docs.iter().filter(|d|!d["deletedAt"].is_null()&&d["deletionBatch"].as_str().is_some_and(|b|batches.contains(b))).map(|d|str_field(d,"id").map(str::to_owned)).collect::<Result<_,_>>()?;for d in &docs{if !ids.contains(str_field(d,"id")?)&&references(&d["body"]).iter().any(|id|ids.contains(id)){return Err(format!("文档“{}”仍引用待删除的文档，请先移除引用",d["title"].as_str().unwrap_or("未命名")))}}for item in all_literature(&tx)?{if item["noteId"].as_str().is_some_and(|id|ids.contains(id)){return Err(format!("文献“{}”仍关联待删除的文档，请先解除关联",item["title"].as_str().unwrap_or("未命名")))}}for d in &mut docs{if !ids.contains(str_field(d,"id")?)&&d["parentId"].as_str().is_some_and(|p|ids.contains(p)){d["parentId"]=Value::Null;write_doc(&tx,d,false)?}}for id in ids{tx.execute("DELETE FROM documents WHERE id=?1",[id]).map_err(|e|e.to_string())?;}Value::Null},
      "restore_documents"=>{let requested=payload["ids"].as_array().filter(|v|!v.is_empty()).ok_or("未选择文档")?;let mut docs=all_docs(&tx)?;let mut ids=HashSet::new();for id in requested{let id=id.as_str().ok_or("文档 ID 无效")?;let root=docs.iter().find(|d|d["id"]==id).ok_or("文档不存在")?;if root["deletedAt"].is_null(){return Err("只能恢复回收站中的文档".into())}let batch=str_field(root,"deletionBatch")?.to_owned();let mut group=HashSet::from([id.to_owned()]);loop{let old=group.len();for d in &docs{if !d["deletedAt"].is_null()&&d["deletionBatch"]==batch&&d["parentId"].as_str().is_some_and(|p|group.contains(p)){group.insert(str_field(d,"id")?.to_owned());}}if group.len()==old{break}}ids.extend(group)}let available:HashSet<String>=docs.iter().filter(|d|d["deletedAt"].is_null()||d["id"].as_str().is_some_and(|id|ids.contains(id))).map(|d|str_field(d,"id").map(str::to_owned)).collect::<Result<_,_>>()?;for d in &mut docs{if ids.contains(str_field(d,"id")?){if d["parentId"].as_str().is_some_and(|id|!available.contains(id)){d["parentId"]=Value::Null}d["deletedAt"]=Value::Null;d["deletionBatch"]=Value::Null;write_doc(&tx,d,false)?}}Value::Null},
      "restore"=>{let id=str_field(&payload,"id")?;let root=read_doc(&tx,id)?.ok_or("文档不存在")?;if root["deletedAt"].is_null(){return Err("只能恢复回收站中的文档".into())}let batch=str_field(&root,"deletionBatch")?.to_owned();let mut docs=all_docs(&tx)?;let parent_ok=root["parentId"].as_str().is_none_or(|p|docs.iter().any(|d|d["id"]==p && d["deletedAt"].is_null()));let mut ids=HashSet::from([id.to_owned()]);loop{let old=ids.len();for d in &docs{if !d["deletedAt"].is_null()&&d["deletionBatch"]==batch&&d["parentId"].as_str().is_some_and(|p|ids.contains(p)){ids.insert(str_field(d,"id")?.to_owned());}}if old==ids.len(){break}}for d in &mut docs{if ids.contains(str_field(d,"id")?) {if d["id"]==id && !parent_ok {d["parentId"]=Value::Null}d["deletedAt"]=Value::Null;d["deletionBatch"]=Value::Null;write_doc(&tx,d,false)?}}Value::Null},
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
#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run(){
 let _instance=match acquire_instance("Local\\Nexus.App.Workspace.v1"){Ok(Some(g))=>g,Ok(None)=>{let title:Vec<u16>="Nexus".encode_utf16().chain(std::iter::once(0)).collect();let msg:Vec<u16>="Nexus 已经在运行。".encode_utf16().chain(std::iter::once(0)).collect();unsafe{windows_sys::Win32::UI::WindowsAndMessaging::MessageBoxW(std::ptr::null_mut(),msg.as_ptr(),title.as_ptr(),0)};return},Err(e)=>{eprintln!("无法创建单实例锁：{e}");return}};
 tauri::Builder::default().invoke_handler(tauri::generate_handler![repository,save_export,storage_move::choose_data_directory,storage_move::choose_database_file,storage_move::move_data_directory,storage_move::finish_data_migration,storage_move::connect_existing_database]).run(tauri::generate_context!()).expect("error running Nexus");
}

#[tauri::command]
fn save_export(name:String,content:String)->Result<bool,String>{
    use windows_sys::Win32::UI::Controls::Dialogs::{GetSaveFileNameW,CommDlgExtendedError,OPENFILENAMEW,OFN_OVERWRITEPROMPT,OFN_PATHMUSTEXIST,OFN_NOCHANGEDIR};
    if content.len()>50*1024*1024 {return Err("导出文件超过 50 MiB".into())}
    let mut filename=vec![0u16;32768];
    let clean:String=name.chars().map(|c|if "\\/:*?\"<>|".contains(c){'_'}else{c}).collect();
    for (i,c) in clean.encode_utf16().take(32767).enumerate(){filename[i]=c;}
    let mut dialog=OPENFILENAMEW::default();dialog.lStructSize=std::mem::size_of::<OPENFILENAMEW>() as u32;dialog.lpstrFile=filename.as_mut_ptr();dialog.nMaxFile=filename.len() as u32;dialog.Flags=OFN_OVERWRITEPROMPT|OFN_PATHMUSTEXIST|OFN_NOCHANGEDIR;
    let selected=unsafe{GetSaveFileNameW(&mut dialog)};
    if selected==0 {let error=unsafe{CommDlgExtendedError()};if error==0{return Ok(false)}return Err(format!("保存对话框错误: {error}"))}
    let len=filename.iter().position(|&c|c==0).unwrap_or(filename.len());let path=String::from_utf16(&filename[..len]).map_err(|e|e.to_string())?;
    std::fs::write(path,content).map_err(|e|e.to_string())?;Ok(true)
}

#[cfg(test)]
mod tests {
 use super::*;
 #[test] fn configured_database_requires_existing_file_and_never_creates_it(){
  let dir=std::env::temp_dir().join(format!("nexus-path-test-{}",uuid::Uuid::new_v4()));std::fs::create_dir(&dir).unwrap();
  let default=database_location(&dir,&dir).unwrap();assert_eq!(default,(dir.join("nexus.sqlite3"),false));
  let target=dir.join("relocated.sqlite3");let config=dir.join("storage-location.json");std::fs::write(&config,serde_json::to_vec(&json!({"databasePath":target})).unwrap()).unwrap();
  assert!(database_location(&dir,&dir).is_err());assert!(!target.exists());assert!(open_database(&target,true).is_err());assert!(!target.exists());
  let c=Connection::open(&target).unwrap();c.execute("CREATE TABLE test(value TEXT)",[]).unwrap();c.execute("INSERT INTO test VALUES('preserved')",[]).unwrap();drop(c);
  let (resolved,configured)=database_location(&dir,&dir).unwrap();assert!(configured);assert_eq!(resolved,target);let c=open_database(&resolved,configured).unwrap();assert_eq!(c.query_row("SELECT value FROM test",[],|r|r.get::<_,String>(0)).unwrap(),"preserved");drop(c);
  std::fs::write(&config,b"{bad json").unwrap();assert!(database_location(&dir,&dir).is_err());std::fs::write(&config,b"{\"databasePath\":\"relative.sqlite3\"}").unwrap();assert!(database_location(&dir,&dir).is_err());
  std::fs::remove_file(&config).unwrap();std::fs::remove_file(&target).unwrap();std::fs::remove_dir(&dir).unwrap();
 }
 #[test] fn executable_config_takes_precedence_and_missing_target_is_error(){
  let root=std::env::temp_dir().join(format!("nexus-location-test-{}",uuid::Uuid::new_v4()));let app=root.join("app");let bin=root.join("bin");std::fs::create_dir_all(&app).unwrap();std::fs::create_dir_all(&bin).unwrap();
  let a=root.join("app.sqlite3");let b=root.join("portable.sqlite3");drop(Connection::open(&a).unwrap());drop(Connection::open(&b).unwrap());
  let app_config=app.join("storage-location.json");let bin_config=bin.join("storage-location.json");std::fs::write(&app_config,serde_json::to_vec(&json!({"databasePath":a})).unwrap()).unwrap();std::fs::write(&bin_config,serde_json::to_vec(&json!({"databasePath":b})).unwrap()).unwrap();
  assert_eq!(database_location(&app,&bin).unwrap(),(b.clone(),true));std::fs::remove_file(&b).unwrap();assert!(database_location(&app,&bin).is_err());assert!(!b.exists());
  std::fs::remove_file(&bin_config).unwrap();assert_eq!(database_location(&app,&bin).unwrap(),(a.clone(),true));
  std::fs::remove_file(&app_config).unwrap();std::fs::remove_file(&a).unwrap();std::fs::remove_dir(&app).unwrap();std::fs::remove_dir(&bin).unwrap();std::fs::remove_dir(&root).unwrap();
 }
 fn db()->Connection{let c=Connection::open_in_memory().unwrap();c.execute_batch("CREATE TABLE documents(id TEXT PRIMARY KEY,data TEXT NOT NULL); CREATE TABLE settings(key TEXT PRIMARY KEY,value TEXT NOT NULL); CREATE TABLE literature(id TEXT PRIMARY KEY,data TEXT NOT NULL);").unwrap();c}
 fn doc(id:&str,parent:Option<&str>)->Value{json!({"id":id,"parentId":parent,"title":"A","body":[],"text":"","favorite":false,"order":0,"createdAt":"2026-01-01T00:00:00Z","updatedAt":"2026-01-01T00:00:00Z","deletedAt":null,"deletionBatch":null,"revision":0})}
 #[test] fn version_conflict_preserves_newer_content(){let mut c=db();let id=uuid::Uuid::new_v4().to_string();execute(&mut c,"add",&json!({"doc":doc(&id,None)})).unwrap();execute(&mut c,"save",&json!({"id":id,"revision":0,"body":[],"text":"new"})).unwrap();assert!(execute(&mut c,"save",&json!({"id":id,"revision":0,"body":[],"text":"old"})).is_err());assert_eq!(read_doc(&c,&id).unwrap().unwrap()["text"],"new");}
 #[test] fn purge_batches_is_atomic_and_preserves_other_children(){let mut c=db();let a=uuid::Uuid::new_v4().to_string();let b=uuid::Uuid::new_v4().to_string();let child=uuid::Uuid::new_v4().to_string();let source=uuid::Uuid::new_v4().to_string();for v in [doc(&a,None),doc(&b,Some(&a)),doc(&child,Some(&b)),doc(&source,None)]{execute(&mut c,"add",&json!({"doc":v})).unwrap();}execute(&mut c,"trash",&json!({"id":child})).unwrap();execute(&mut c,"trash",&json!({"id":a})).unwrap();let body=json!([{"type":"paragraph","content":[{"type":"docRef","props":{"targetId":b,"label":"B"}}]}]);execute(&mut c,"save",&json!({"id":source,"revision":0,"body":body,"text":"B"})).unwrap();assert!(execute(&mut c,"purge_documents",&json!({"ids":[a]})).is_err());assert!(read_doc(&c,&a).unwrap().is_some());execute(&mut c,"save",&json!({"id":source,"revision":1,"body":[],"text":""})).unwrap();let paper=uuid::Uuid::new_v4().to_string();let item=json!({"id":paper,"title":"Paper","authors":"","year":null,"status":"未读","kind":"论文","noteId":a,"createdAt":"2026-01-01T00:00:00Z","updatedAt":"2026-01-01T00:00:00Z"});execute(&mut c,"upsert_literature",&json!({"item":item})).unwrap();assert!(execute(&mut c,"purge_documents",&json!({"ids":[a]})).is_err());execute(&mut c,"delete_literature",&json!({"id":paper})).unwrap();assert!(execute(&mut c,"purge_documents",&json!({"ids":[a,source]})).is_err());execute(&mut c,"purge_documents",&json!({"ids":[a]})).unwrap();assert!(read_doc(&c,&a).unwrap().is_none());assert!(read_doc(&c,&b).unwrap().is_none());assert!(read_doc(&c,&child).unwrap().unwrap()["parentId"].is_null());execute(&mut c,"restore",&json!({"id":child})).unwrap();assert!(read_doc(&c,&child).unwrap().unwrap()["deletedAt"].is_null());}
 #[test] fn relocate_reorders_and_rejects_cycles(){let mut c=db();let a=uuid::Uuid::new_v4().to_string();let b=uuid::Uuid::new_v4().to_string();let d=uuid::Uuid::new_v4().to_string();let mut one=doc(&a,None);one["order"]=json!(0);let mut two=doc(&b,None);two["order"]=json!(1);let mut three=doc(&d,None);three["order"]=json!(2);for v in [one,two,three]{execute(&mut c,"add",&json!({"doc":v})).unwrap();}execute(&mut c,"relocate",&json!({"id":d,"targetId":a,"placement":"before"})).unwrap();assert_eq!(read_doc(&c,&d).unwrap().unwrap()["order"],0);execute(&mut c,"relocate",&json!({"id":b,"targetId":a,"placement":"inside"})).unwrap();assert_eq!(read_doc(&c,&b).unwrap().unwrap()["parentId"],a);assert!(execute(&mut c,"relocate",&json!({"id":a,"targetId":b,"placement":"inside"})).is_err());assert!(read_doc(&c,&a).unwrap().unwrap()["parentId"].is_null());execute(&mut c,"relocate",&json!({"id":b,"targetId":d,"placement":"after"})).unwrap();assert!(read_doc(&c,&b).unwrap().unwrap()["parentId"].is_null());assert_eq!(read_doc(&c,&b).unwrap().unwrap()["order"],1);}
 #[test] fn bulk_restore_is_atomic_and_preserves_selected_parents(){let mut c=db();let a=uuid::Uuid::new_v4().to_string();let b=uuid::Uuid::new_v4().to_string();let g=uuid::Uuid::new_v4().to_string();let other=uuid::Uuid::new_v4().to_string();for v in [doc(&a,None),doc(&b,Some(&a)),doc(&g,Some(&b)),doc(&other,None)]{execute(&mut c,"add",&json!({"doc":v})).unwrap();}execute(&mut c,"trash",&json!({"id":b})).unwrap();execute(&mut c,"trash",&json!({"id":a})).unwrap();execute(&mut c,"trash",&json!({"id":other})).unwrap();assert!(execute(&mut c,"restore_documents",&json!({"ids":[a,other,"missing"]})).is_err());assert!(!read_doc(&c,&a).unwrap().unwrap()["deletedAt"].is_null());assert!(!read_doc(&c,&other).unwrap().unwrap()["deletedAt"].is_null());execute(&mut c,"restore_documents",&json!({"ids":[b,a]})).unwrap();assert_eq!(read_doc(&c,&b).unwrap().unwrap()["parentId"],a);assert_eq!(read_doc(&c,&g).unwrap().unwrap()["parentId"],b);assert!(read_doc(&c,&g).unwrap().unwrap()["deletedAt"].is_null());assert!(!read_doc(&c,&other).unwrap().unwrap()["deletedAt"].is_null());}
 #[test] fn restore_child_subtree_independently(){let mut c=db();let a=uuid::Uuid::new_v4().to_string();let b=uuid::Uuid::new_v4().to_string();let d=uuid::Uuid::new_v4().to_string();let sibling=uuid::Uuid::new_v4().to_string();for v in [doc(&a,None),doc(&b,Some(&a)),doc(&d,Some(&b)),doc(&sibling,Some(&a))]{execute(&mut c,"add",&json!({"doc":v})).unwrap();}execute(&mut c,"trash",&json!({"id":a})).unwrap();execute(&mut c,"restore",&json!({"id":b})).unwrap();assert!(read_doc(&c,&b).unwrap().unwrap()["parentId"].is_null());assert!(read_doc(&c,&d).unwrap().unwrap()["deletedAt"].is_null());assert!(!read_doc(&c,&a).unwrap().unwrap()["deletedAt"].is_null());assert!(!read_doc(&c,&sibling).unwrap().unwrap()["deletedAt"].is_null());execute(&mut c,"purge_documents",&json!({"ids":[a]})).unwrap();assert!(read_doc(&c,&b).unwrap().is_some());assert!(read_doc(&c,&d).unwrap().is_some());assert!(read_doc(&c,&sibling).unwrap().is_none());}
 #[test] fn rejects_cycles_and_restores_only_same_batch(){let mut c=db();let a=uuid::Uuid::new_v4().to_string();let b=uuid::Uuid::new_v4().to_string();let d=uuid::Uuid::new_v4().to_string();for v in [doc(&a,None),doc(&b,Some(&a)),doc(&d,Some(&b))]{execute(&mut c,"add",&json!({"doc":v})).unwrap();}assert!(execute(&mut c,"move",&json!({"id":a,"parentId":d})).is_err());execute(&mut c,"trash",&json!({"id":d})).unwrap();execute(&mut c,"trash",&json!({"id":a})).unwrap();execute(&mut c,"restore",&json!({"id":a})).unwrap();assert!(read_doc(&c,&b).unwrap().unwrap()["deletedAt"].is_null());assert!(!read_doc(&c,&d).unwrap().unwrap()["deletedAt"].is_null());}
 #[test] fn literature_backup_rejects_bad_reference_without_replacing_data(){let mut c=db();let id=uuid::Uuid::new_v4().to_string();let paper=uuid::Uuid::new_v4().to_string();let d=doc(&id,None);execute(&mut c,"add",&json!({"doc":d})).unwrap();let item=json!({"id":paper,"title":"论文","authors":"作者","year":2024,"status":"未读","kind":"论文","noteId":id,"createdAt":"2026-01-01T00:00:00Z","updatedAt":"2026-01-01T00:00:00Z"});execute(&mut c,"upsert_literature",&json!({"item":item})).unwrap();let before=execute(&mut c,"export_data",&json!({})).unwrap();let mut bad=item.clone();bad["noteId"]=json!(uuid::Uuid::new_v4().to_string());assert!(execute(&mut c,"replace_documents",&json!({"documents":[d],"literature":[bad]})).is_err());assert_eq!(execute(&mut c,"export_data",&json!({})).unwrap(),before);}

 #[test] fn save_extracts_and_removes_reference_edges(){let mut c=db();let a=uuid::Uuid::new_v4().to_string();let b=uuid::Uuid::new_v4().to_string();for v in [doc(&a,None),doc(&b,None)]{execute(&mut c,"add",&json!({"doc":v})).unwrap();}let link=json!({"type":"docRef","props":{"targetId":b,"label":"B"}});let body=json!([{"type":"paragraph","content":[link,link]}]);let saved=execute(&mut c,"save",&json!({"id":a,"revision":0,"body":body,"text":"B"})).unwrap();assert_eq!(saved["links"],json!([b]));let saved=execute(&mut c,"save",&json!({"id":a,"revision":1,"body":[],"text":""})).unwrap();assert_eq!(saved["links"],json!([]));}

 #[test] fn malformed_reference_cannot_replace_content(){let mut c=db();let a=uuid::Uuid::new_v4().to_string();execute(&mut c,"add",&json!({"doc":doc(&a,None)})).unwrap();let body=json!([{"type":"paragraph","content":[{"type":"docRef","props":{"targetId":"bad","label":"x"}}]}]);assert!(execute(&mut c,"save",&json!({"id":a,"revision":0,"body":body,"text":"x"})).is_err());assert_eq!(read_doc(&c,&a).unwrap().unwrap()["revision"],0);}

 #[test] fn inline_formula_is_saved_and_invalid_formula_rejected(){let mut c=db();let id=uuid::Uuid::new_v4().to_string();execute(&mut c,"add",&json!({"doc":doc(&id,None)})).unwrap();let body=json!([{"type":"paragraph","content":[{"type":"inlineMath","props":{"latex":"q_{m}"}}]}]);execute(&mut c,"save",&json!({"id":id,"revision":0,"body":body,"text":"q_{m}"})).unwrap();assert_eq!(read_doc(&c,&id).unwrap().unwrap()["body"],body);let bad=json!([{"type":"paragraph","content":[{"type":"inlineMath","props":{"latex":42}}]}]);assert!(execute(&mut c,"save",&json!({"id":id,"revision":1,"body":bad,"text":"bad"})).is_err());assert_eq!(read_doc(&c,&id).unwrap().unwrap()["body"],body);}

 #[test] fn single_instance_lock_excludes_a_second_writer(){let name=format!("Local\\Nexus.Test.{}",uuid::Uuid::new_v4());let guard=acquire_instance(&name).unwrap().unwrap();assert!(acquire_instance(&name).unwrap().is_none());drop(guard);assert!(acquire_instance(&name).unwrap().is_some());}

}
