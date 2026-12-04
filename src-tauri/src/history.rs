use rusqlite::{Connection,OptionalExtension,Transaction,TransactionBehavior,params};
use serde_json::{json,Value};
use sha2::{Digest,Sha256};
use crate::{is_folder,read_doc,references,str_field,timestamp,validate_blocks,validate_custom_nodes,write_doc};

pub(crate) const CREATE_SCHEMA:&str="CREATE TABLE IF NOT EXISTS document_versions(id TEXT PRIMARY KEY, documentId TEXT NOT NULL, revision INTEGER NOT NULL, title TEXT NOT NULL, body TEXT NOT NULL, text TEXT NOT NULL, createdAt TEXT NOT NULL, reason TEXT NOT NULL, contentHash TEXT NOT NULL, sizeBytes INTEGER NOT NULL); CREATE INDEX IF NOT EXISTS document_versions_document_created ON document_versions(documentId,createdAt DESC); CREATE INDEX IF NOT EXISTS document_versions_document_hash ON document_versions(documentId,contentHash);";
#[derive(Clone,Copy)]
pub(crate) struct Policy {pub per_document:u64,pub max_age_days:i64,pub total_bytes:u64}
impl Default for Policy{fn default()->Self{Self{per_document:100,max_age_days:90,total_bytes:256*1024*1024}}}
pub(crate) fn migrate_to_v4(conn:&mut Connection)->Result<(),String>{
 let version:u32=conn.query_row("PRAGMA user_version",[],|r|r.get(0)).map_err(|e|e.to_string())?;if version!=3{return Err("仅支持从版本 3 升级文档历史".into())}let check:String=conn.query_row("PRAGMA quick_check",[],|r|r.get(0)).map_err(|e|e.to_string())?;if check!="ok"{return Err(format!("数据库完整性检查失败：{check}"))}
 let tx=conn.transaction_with_behavior(TransactionBehavior::Immediate).map_err(|e|e.to_string())?;crate::repair_stored_relations(&tx)?;let docs=crate::all_docs(&tx)?;let literature=crate::all_literature(&tx)?;crate::validate_documents(&docs)?;crate::validate_literature(&literature,&docs)?;crate::validate_initialization_state(&tx,&docs,&literature)?;crate::ensure_workspace_generation(&tx)?;create_schema_checked(&tx)?;tx.pragma_update(None,"user_version",4).map_err(|e|e.to_string())?;tx.commit().map_err(|e|e.to_string())?;Ok(())
}
pub(crate) fn create_schema_checked(conn:&Connection)->Result<(),String>{let occupied:bool=conn.query_row("SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE name IN ('document_versions','document_versions_document_created','document_versions_document_hash'))",[],|r|r.get(0)).map_err(|e|e.to_string())?;if occupied{return Err("历史表名称已存在，未修改数据库".into())}conn.execute_batch(CREATE_SCHEMA).map_err(|e|e.to_string())?;Ok(())}
pub(crate) fn verify_schema(conn:&Connection)->Result<(),String>{conn.prepare("SELECT id,documentId,revision,title,body,text,createdAt,reason,contentHash,sizeBytes FROM document_versions LIMIT 0").map_err(|e|format!("历史表结构无效：{e}"))?;Ok(())}
// Read-only validation used before accepting a snapshot or an external database.
// It intentionally checks every stored body and digest so a valid SQLite header
// cannot make a tampered history row pass inspection.
pub(crate) fn validate_contents(conn:&Connection)->Result<u64,String>{
 verify_schema(conn)?;
 let mut stmt=conn.prepare("SELECT id,documentId,revision,title,body,text,createdAt,reason,contentHash,sizeBytes FROM document_versions ORDER BY rowid").map_err(|e|e.to_string())?;
 let rows=stmt.query_map([],|r|Ok((r.get::<_,String>(0)?,r.get::<_,String>(1)?,r.get::<_,i64>(2)?,r.get::<_,String>(3)?,r.get::<_,String>(4)?,r.get::<_,String>(5)?,r.get::<_,String>(6)?,r.get::<_,String>(7)?,r.get::<_,String>(8)?,r.get::<_,i64>(9)?))).map_err(|e|e.to_string())?;
 let mut count=0u64;
 for row in rows{
  let (id,document_id,revision,title,body,text,created_at,reason,expected_hash,size)=row.map_err(|e|e.to_string())?;
  if id.is_empty()||document_id.is_empty(){return Err("历史版本 ID 无效".into())}
  if revision<0{return Err("历史版本号无效".into())}if size<0{return Err("历史版本大小无效".into())}
  if !reason_ok(&reason){return Err("历史版本原因无效".into())}
  chrono::DateTime::parse_from_rfc3339(&created_at).map_err(|_|"历史版本时间无效")?;
  let document_exists:bool=conn.query_row("SELECT EXISTS(SELECT 1 FROM documents WHERE id=?1)",[&document_id],|r|r.get(0)).map_err(|e|e.to_string())?;
  if !document_exists{return Err("历史版本对应文档不存在".into())}
  let parsed:Value=serde_json::from_str(&body).map_err(|_|"历史版本正文无效")?;validate_blocks(&parsed,0)?;validate_custom_nodes(&parsed)?;
  if content_hash(&title,&parsed,&text)?!=expected_hash{return Err("历史版本校验失败".into())}
  if title.len().checked_add(body.len()).and_then(|n|n.checked_add(text.len())).and_then(|n|i64::try_from(n).ok())!=Some(size){return Err("历史版本大小不一致".into())}
  count=count.checked_add(1).ok_or("历史版本数量溢出")?;
 }
 Ok(count)
}

fn reason_ok(reason:&str)->bool{["manual","auto","switch","close","before_restore","restore"].contains(&reason)}
fn content_hash(title:&str,body:&Value,text:&str)->Result<String,String>{let bytes=serde_json::to_vec(&json!({"title":title,"body":body,"text":text})).map_err(|e|e.to_string())?;Ok(format!("{:x}",Sha256::digest(bytes)))}
fn trim(conn:&Connection,document_id:&str,inserted:&str,protected:Option<&str>,policy:Policy)->Result<(),String>{
 let protected=protected.unwrap_or("");
 let cutoff=(chrono::Utc::now()-chrono::Duration::days(policy.max_age_days)).to_rfc3339_opts(chrono::SecondsFormat::Millis,true);
 conn.execute("DELETE FROM document_versions WHERE createdAt<?1 AND id<>?2",params![cutoff,protected]).map_err(|e|e.to_string())?;
 loop{let count:i64=conn.query_row("SELECT COUNT(*) FROM document_versions WHERE documentId=?1",[document_id],|r|r.get(0)).map_err(|e|e.to_string())?;if count<=policy.per_document as i64{break}let victim:Option<String>=conn.query_row("SELECT id FROM document_versions WHERE documentId=?1 AND id<>?2 ORDER BY createdAt ASC,rowid ASC LIMIT 1",params![document_id,protected],|r|r.get(0)).optional().map_err(|e|e.to_string())?;let Some(id)=victim else{return Err("历史版本已达数量上限".into())};if id==inserted{return Err("历史版本数量已达上限，当前版本未记录".into())}conn.execute("DELETE FROM document_versions WHERE id=?1",[id]).map_err(|e|e.to_string())?;}
 loop{let total:i64=conn.query_row("SELECT COALESCE(SUM(sizeBytes),0) FROM document_versions",[],|r|r.get(0)).map_err(|e|e.to_string())?;if total<=policy.total_bytes as i64{break}let victim:Option<String>=conn.query_row("SELECT id FROM document_versions WHERE id<>?1 ORDER BY createdAt ASC,rowid ASC LIMIT 1",[protected],|r|r.get(0)).optional().map_err(|e|e.to_string())?;let Some(id)=victim else{return Err("历史版本已达容量上限".into())};if id==inserted{return Err("历史版本容量已达上限，当前版本未记录".into())}conn.execute("DELETE FROM document_versions WHERE id=?1",[id]).map_err(|e|e.to_string())?;}
 Ok(())
}
pub(crate) fn record(conn:&Transaction<'_>,document_id:&str,reason:&str,policy:Policy)->Result<bool,String>{record_with_protected(conn,document_id,reason,policy,None)}
pub(crate) fn record_with_protected(conn:&Transaction<'_>,document_id:&str,reason:&str,policy:Policy,protected:Option<&str>)->Result<bool,String>{
 if !reason_ok(reason){return Err("历史版本原因无效".into())}let doc=read_doc(conn,document_id)?.ok_or("文档不存在")?;if is_folder(&doc)||!doc["deletedAt"].is_null(){return Err("只能为活跃文档保存版本".into())}
 let title=str_field(&doc,"title")?;let body=&doc["body"];validate_blocks(body,0)?;validate_custom_nodes(body)?;let text=str_field(&doc,"text")?;let digest=content_hash(title,body,text)?;
 let last:Option<String>=conn.query_row("SELECT contentHash FROM document_versions WHERE documentId=?1 ORDER BY createdAt DESC,rowid DESC LIMIT 1",[document_id],|r|r.get(0)).optional().map_err(|e|e.to_string())?;
 if last.as_deref()==Some(digest.as_str()){return Ok(false)}
 if reason=="auto"{let cutoff=(chrono::Utc::now()-chrono::Duration::minutes(5)).to_rfc3339_opts(chrono::SecondsFormat::Millis,true);let recent:bool=conn.query_row("SELECT EXISTS(SELECT 1 FROM document_versions WHERE documentId=?1 AND reason='auto' AND createdAt>?2)",params![document_id,cutoff],|r|r.get(0)).map_err(|e|e.to_string())?;if recent{return Ok(false)}}
 let encoded=serde_json::to_string(body).map_err(|e|e.to_string())?;let size=title.len().checked_add(encoded.len()).and_then(|n|n.checked_add(text.len())).ok_or("历史版本过大")?;
 let id=uuid::Uuid::new_v4().to_string();let revision=i64::try_from(doc["revision"].as_u64().ok_or("文档版本无效")?).map_err(|_|"文档版本溢出")?;conn.execute("INSERT INTO document_versions(id,documentId,revision,title,body,text,createdAt,reason,contentHash,sizeBytes) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10)",params![id,document_id,revision,title,encoded,text,timestamp(),reason,digest,size as i64]).map_err(|e|e.to_string())?;trim(conn,document_id,&id,protected,policy)?;Ok(true)
}
pub(crate) fn list(conn:&Connection,document_id:&str)->Result<Vec<Value>,String>{let mut stmt=conn.prepare("SELECT id,documentId,revision,title,createdAt,reason,sizeBytes FROM document_versions WHERE documentId=?1 ORDER BY createdAt DESC,rowid DESC").map_err(|e|e.to_string())?;let rows=stmt.query_map([document_id],|r|Ok(json!({"id":r.get::<_,String>(0)?,"documentId":r.get::<_,String>(1)?,"revision":r.get::<_,i64>(2)?,"title":r.get::<_,String>(3)?,"createdAt":r.get::<_,String>(4)?,"reason":r.get::<_,String>(5)?,"sizeBytes":r.get::<_,i64>(6)?}))).map_err(|e|e.to_string())?;rows.collect::<Result<Vec<_>,_>>().map_err(|e|e.to_string())}
pub(crate) fn preview(conn:&Connection,document_id:&str,id:&str)->Result<Option<Value>,String>{let row:Option<(String,String,String,String)>=conn.query_row("SELECT title,body,text,contentHash FROM document_versions WHERE id=?1 AND documentId=?2",params![id,document_id],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?))).optional().map_err(|e|e.to_string())?;row.map(|(title,body,text,hash)|{let body:Value=serde_json::from_str(&body).map_err(|e|e.to_string())?;validate_blocks(&body,0)?;validate_custom_nodes(&body)?;if content_hash(&title,&body,&text)?!=hash{return Err("历史版本校验失败".into())}Ok(json!({"title":title,"body":body,"text":text}))}).transpose()}

pub(crate) fn restore_in(conn:&Connection,document_id:&str,id:&str,expected_revision:u64,expected_title:&str)->Result<Value,String>{
 let mut doc=read_doc(conn,document_id)?.ok_or("文档不存在")?;if is_folder(&doc)||!doc["deletedAt"].is_null(){return Err("只能恢复活跃文档".into())}if doc["revision"].as_u64()!=Some(expected_revision)||doc["title"].as_str()!=Some(expected_title){return Err("文档已发生变化，请重新打开历史版本".into())}let old=preview(conn,document_id,id)?.ok_or("历史版本不存在")?;for id in references(&old["body"]){if read_doc(conn,&id)?.is_none_or(|target|is_folder(&target)){return Err("历史版本引用的文档不存在，无法直接恢复".into())}}
 doc["title"]=old["title"].clone();doc["body"]=old["body"].clone();doc["text"]=old["text"].clone();doc["links"]=json!(references(&doc["body"]));doc["revision"]=json!(expected_revision.checked_add(1).ok_or("文档版本溢出")?);doc["updatedAt"]=json!(timestamp());write_doc(conn,&doc,false)?;Ok(doc)
}
#[cfg(test)]
fn restore(conn:&mut Connection,document_id:&str,id:&str,expected_revision:u64,expected_title:&str)->Result<Value,String>{let tx=conn.transaction_with_behavior(TransactionBehavior::Immediate).map_err(|e|e.to_string())?;let doc=restore_in(&tx,document_id,id,expected_revision,expected_title)?;tx.commit().map_err(|e|e.to_string())?;Ok(doc)}
#[cfg(test)]
mod tests{
 use super::*;
 fn fixture()->(Connection,Value){let c=Connection::open_in_memory().unwrap();c.execute_batch("CREATE TABLE documents(id TEXT PRIMARY KEY,data TEXT NOT NULL);").unwrap();c.execute_batch(CREATE_SCHEMA).unwrap();let id=uuid::Uuid::new_v4().to_string();let doc=json!({"id":id,"kind":"document","parentId":null,"title":"标题","body":[{"type":"paragraph","content":"旧正文"}],"text":"旧正文","favorite":false,"order":0,"createdAt":"2026-01-01T00:00:00Z","updatedAt":"2026-01-01T00:00:00Z","deletedAt":null,"deletionBatch":null,"revision":1});write_doc(&c,&doc,true).unwrap();(c,doc)}
 #[test] fn migration_to_four_is_atomic(){let mut c=Connection::open_in_memory().unwrap();c.execute_batch("CREATE TABLE documents(id TEXT PRIMARY KEY,data TEXT NOT NULL);CREATE TABLE settings(key TEXT PRIMARY KEY,value TEXT NOT NULL);CREATE TABLE literature(id TEXT PRIMARY KEY,data TEXT NOT NULL);INSERT INTO settings VALUES('initialized','1');INSERT INTO settings VALUES('literature_initialized','1');PRAGMA user_version=3;").unwrap();let id=uuid::Uuid::new_v4().to_string();let value=json!({"id":id,"parentId":null,"title":"A","body":[],"text":"","favorite":false,"order":0,"createdAt":"2026-01-01T00:00:00Z","updatedAt":"2026-01-01T00:00:00Z","deletedAt":null,"deletionBatch":null,"revision":0});c.execute("INSERT INTO documents VALUES(?1,?2)",params![id,value.to_string()]).unwrap();migrate_to_v4(&mut c).unwrap();assert_eq!(c.pragma_query_value(None,"user_version",|r|r.get::<_,u32>(0)).unwrap(),4);assert_eq!(serde_json::from_str::<Value>(&c.query_row("SELECT data FROM documents WHERE id=?1",[&id],|r|r.get::<_,String>(0)).unwrap()).unwrap()["id"],id);assert!(verify_schema(&c).is_ok());}
 #[test] fn migration_conflict_does_not_change_database(){let mut c=Connection::open_in_memory().unwrap();c.execute_batch("CREATE TABLE documents(id TEXT PRIMARY KEY,data TEXT NOT NULL);CREATE TABLE literature(id TEXT PRIMARY KEY,data TEXT NOT NULL);CREATE TABLE settings(key TEXT PRIMARY KEY,value TEXT NOT NULL);INSERT INTO settings VALUES('initialized','1');INSERT INTO settings VALUES('literature_initialized','1');CREATE TABLE document_versions(id TEXT);PRAGMA user_version=3;").unwrap();assert!(migrate_to_v4(&mut c).is_err());assert_eq!(c.pragma_query_value(None,"user_version",|r|r.get::<_,u32>(0)).unwrap(),3);assert_eq!(c.query_row("SELECT COUNT(*) FROM document_versions",[],|r|r.get::<_,i64>(0)).unwrap(),0);}
 #[test] fn invalid_legacy_data_rolls_back_history_migration(){let mut c=Connection::open_in_memory().unwrap();c.execute_batch("CREATE TABLE documents(id TEXT PRIMARY KEY,data TEXT NOT NULL);CREATE TABLE literature(id TEXT PRIMARY KEY,data TEXT NOT NULL);CREATE TABLE settings(key TEXT PRIMARY KEY,value TEXT NOT NULL);INSERT INTO settings VALUES('initialized','1');INSERT INTO settings VALUES('literature_initialized','1');PRAGMA user_version=3;").unwrap();let id=uuid::Uuid::new_v4().to_string();let doc=json!({"id":id,"parentId":null,"title":"A","body":[{"type":"unknown"}],"text":"","favorite":false,"order":0,"createdAt":"2026-01-01T00:00:00Z","updatedAt":"2026-01-01T00:00:00Z","deletedAt":null,"deletionBatch":null,"revision":0});c.execute("INSERT INTO documents VALUES(?1,?2)",params![id,doc.to_string()]).unwrap();assert!(migrate_to_v4(&mut c).is_err());assert_eq!(c.pragma_query_value(None,"user_version",|r|r.get::<_,u32>(0)).unwrap(),3);assert_eq!(c.query_row("SELECT data FROM documents WHERE id=?1",[id],|r|r.get::<_,String>(0)).unwrap(),doc.to_string());assert!(c.prepare("SELECT * FROM document_versions").is_err());assert!(c.query_row("SELECT value FROM settings WHERE key='data.relationRepairVersion'",[],|r|r.get::<_,String>(0)).is_err());}
 #[test] fn record_deduplicates_identical_content(){let (mut c,doc)=fixture();let id=doc["id"].as_str().unwrap();let tx=c.transaction().unwrap();assert!(record(&tx,id,"auto",Policy::default()).unwrap());assert!(!record(&tx,id,"auto",Policy::default()).unwrap());assert!(!record(&tx,id,"manual",Policy::default()).unwrap());tx.commit().unwrap();let versions=list(&c,id).unwrap();assert_eq!(versions.len(),1);assert!(versions[0].get("body").is_none());assert_eq!(versions[0]["reason"],"auto");}
 #[test] fn restore_creates_new_revision_and_preserves_history(){let (mut c,mut doc)=fixture();let id=doc["id"].as_str().unwrap().to_string();{let tx=c.transaction().unwrap();record(&tx,&id,"manual",Policy::default()).unwrap();tx.commit().unwrap()}let version=list(&c,&id).unwrap()[0]["id"].as_str().unwrap().to_string();doc["body"]=json!([{"type":"paragraph","content":"新正文"}]);doc["text"]=json!("新正文");doc["revision"]=json!(2);write_doc(&c,&doc,false).unwrap();assert!(restore(&mut c,&id,&version,1,"标题").is_err());assert!(restore(&mut c,&id,&version,2,"旧标题").is_err());let restored=restore(&mut c,&id,&version,2,"标题").unwrap();assert_eq!(restored["revision"],3);assert_eq!(restored["text"],"旧正文");assert_eq!(list(&c,&id).unwrap().len(),1);}
 #[test] fn automatic_versions_are_throttled_but_manual_versions_are_not(){let (mut c,mut doc)=fixture();let id=doc["id"].as_str().unwrap().to_string();{let tx=c.transaction().unwrap();assert!(record(&tx,&id,"auto",Policy::default()).unwrap());assert!(!record(&tx,&id,"manual",Policy::default()).unwrap());tx.commit().unwrap()}doc["title"]=json!("changed");write_doc(&c,&doc,false).unwrap();{let tx=c.transaction().unwrap();assert!(!record(&tx,&id,"auto",Policy::default()).unwrap());assert!(record(&tx,&id,"manual",Policy::default()).unwrap());tx.commit().unwrap()}assert_eq!(list(&c,&id).unwrap().len(),2);}
 #[test] fn corrupted_history_is_never_restored(){let (mut c,doc)=fixture();let id=doc["id"].as_str().unwrap().to_string();{let tx=c.transaction().unwrap();record(&tx,&id,"manual",Policy::default()).unwrap();tx.commit().unwrap()}let version=list(&c,&id).unwrap()[0]["id"].as_str().unwrap().to_string();c.execute("UPDATE document_versions SET text='corrupt' WHERE id=?1",[&version]).unwrap();assert!(restore(&mut c,&id,&version,1,"标题").is_err());assert_eq!(read_doc(&c,&id).unwrap().unwrap()["text"],"旧正文");}
 #[test] fn capacity_failure_can_be_rolled_back(){let (mut c,doc)=fixture();let id=doc["id"].as_str().unwrap().to_string();let tx=c.transaction().unwrap();assert!(record(&tx,&id,"manual",Policy{per_document:1,max_age_days:90,total_bytes:1}).is_err());tx.rollback().unwrap();assert!(list(&c,&id).unwrap().is_empty());assert_eq!(read_doc(&c,&id).unwrap().unwrap()["text"],"旧正文");}
 #[test] fn retention_removes_oldest_versions_even_if_manual(){let (mut c,mut doc)=fixture();let id=doc["id"].as_str().unwrap().to_string();let policy=Policy{per_document:2,max_age_days:90000,total_bytes:100000};{let tx=c.transaction().unwrap();record(&tx,&id,"manual",policy).unwrap();tx.commit().unwrap()}for n in 1..4{doc["title"]=json!(format!("T{n}"));write_doc(&c,&doc,false).unwrap();let tx=c.transaction().unwrap();record(&tx,&id,"switch",policy).unwrap();tx.commit().unwrap()}let versions=list(&c,&id).unwrap();assert_eq!(versions.len(),2);assert!(versions.iter().any(|v|v["title"]=="T2"));assert!(versions.iter().any(|v|v["title"]=="T3"));}
 #[test] fn retention_preserves_selected_version_at_count_and_size_limits(){
  for limit_size in [false,true]{
   let (mut c,mut doc)=fixture();let id=doc["id"].as_str().unwrap().to_owned();
   {let tx=c.transaction().unwrap();record(&tx,&id,"manual",Policy::default()).unwrap();tx.commit().unwrap();}
   let target=list(&c,&id).unwrap()[0]["id"].as_str().unwrap().to_owned();
   doc["title"]=json!("标题二");write_doc(&c,&doc,false).unwrap();
   {let tx=c.transaction().unwrap();record(&tx,&id,"manual",Policy::default()).unwrap();tx.commit().unwrap();}
   c.execute("UPDATE document_versions SET createdAt='2020-01-01T00:00:00.000Z' WHERE id=?1",[&target]).unwrap();
   let total:i64=c.query_row("SELECT SUM(sizeBytes) FROM document_versions",[],|r|r.get(0)).unwrap();
   doc["title"]=json!("标题三");write_doc(&c,&doc,false).unwrap();
   let policy=Policy{per_document:if limit_size{100}else{2},max_age_days:90000,total_bytes:if limit_size{total as u64}else{100000}};
   {let tx=c.transaction().unwrap();assert!(record_with_protected(&tx,&id,"before_restore",policy,Some(&target)).unwrap());tx.commit().unwrap();}
   let versions=list(&c,&id).unwrap();assert_eq!(versions.len(),2);assert!(versions.iter().any(|v|v["id"]==target));assert!(versions.iter().any(|v|v["title"]=="标题三"));
  }
 }

}
