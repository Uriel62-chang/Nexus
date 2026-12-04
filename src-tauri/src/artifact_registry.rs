//! Registry of files created by the restore workflow. Unknown or changed files
//! are retained. This is an accidental-deletion safeguard, not protection from
//! an adversary who can modify the user's files and registry.
use std::{collections::HashSet,fs::{self,File,OpenOptions},io::{Read,Seek,SeekFrom},os::windows::{fs::OpenOptionsExt,io::AsRawHandle},path::{Component,Path}};
use serde_json::{json,Value};
use sha2::{Digest,Sha256};
use windows_sys::Win32::{Foundation::GENERIC_READ,Storage::FileSystem::{BY_HANDLE_FILE_INFORMATION,GetFileInformationByHandle,DELETE,SetFileInformationByHandle,FILE_DISPOSITION_INFO,FileDispositionInfo,FILE_FLAG_OPEN_REPARSE_POINT}};

// Legacy plaintext manifests are deliberately not imported: ownership cannot
// be established retroactively. Their files remain unregistered and retained.
const REGISTRY:&str=".nexus-restore-artifacts.protected";
fn protect(dir:&Path,input:&[u8],encrypt:bool)->Result<Vec<u8>,String>{
 use windows_sys::Win32::{Foundation::LocalFree,Security::Cryptography::{CryptProtectData,CryptUnprotectData,CRYPT_INTEGER_BLOB,CRYPTPROTECT_UI_FORBIDDEN}};
 let size=u32::try_from(input.len()).map_err(|_|"恢复清单过大")?;
 let directory=fs::canonicalize(dir).map_err(|e|format!("无法校验恢复清单目录：{e}"))?;
 let entropy=Sha256::digest(directory.to_string_lossy().to_lowercase().as_bytes());
 let entropy_blob=CRYPT_INTEGER_BLOB{cbData:entropy.len() as u32,pbData:entropy.as_ptr() as *mut u8};
 let source=CRYPT_INTEGER_BLOB{cbData:size,pbData:input.as_ptr() as *mut u8};
 let mut output=CRYPT_INTEGER_BLOB::default();
 let ok=unsafe{if encrypt{CryptProtectData(&source,std::ptr::null(),&entropy_blob,std::ptr::null(),std::ptr::null(),CRYPTPROTECT_UI_FORBIDDEN,&mut output)}else{CryptUnprotectData(&source,std::ptr::null_mut(),&entropy_blob,std::ptr::null(),std::ptr::null(),CRYPTPROTECT_UI_FORBIDDEN,&mut output)}};
 if ok==0{return Err("恢复清单无法验证或保护，已停止自动清理".into())}
 let result=if output.cbData==0{Vec::new()}else{unsafe{std::slice::from_raw_parts(output.pbData,output.cbData as usize)}.to_vec()};
 if !output.pbData.is_null(){unsafe{LocalFree(output.pbData.cast());}}
 Ok(result)
}
fn decode_hex(text:&[u8])->Result<Vec<u8>,String>{
 if text.len()%2!=0{return Err("恢复清单格式无效，已停止清理".into())}
 text.chunks_exact(2).map(|pair|{
  let digit=|c:u8|match c{b'0'..=b'9'=>Some(c-b'0'),b'a'..=b'f'=>Some(c-b'a'+10),_=>None};
  Ok(digit(pair[0]).ok_or("恢复清单格式无效")?*16+digit(pair[1]).ok_or("恢复清单格式无效")?)
 }).collect()
}
fn single_name(s:&str)->bool{let mut c=Path::new(s).components();matches!(c.next(),Some(Component::Normal(_)))&&c.next().is_none()&&!s.contains(':')}
fn valid_name(name:&str,kind:&str)->bool{
 let id=match kind{
  "before"=>name.strip_prefix("nexus-before-restore-").and_then(|v|v.strip_suffix(".nexus")),
  "restored"=>name.strip_prefix("nexus-restored-").and_then(|v|v.strip_suffix(".sqlite3")),
  "raw"=>name.strip_prefix("Nexus-原始救援-"),
  _=>None,
 };
 id.and_then(|v|uuid::Uuid::parse_str(v).ok().filter(|u|u.to_string()==v)).is_some()
}
fn open(path:&Path,delete:bool)->Result<File,String>{
 let mut opts=OpenOptions::new();opts.read(true).share_mode(0).custom_flags(FILE_FLAG_OPEN_REPARSE_POINT);
 if delete{opts.access_mode(GENERIC_READ|DELETE);}
 opts.open(path).map_err(|e|e.to_string())
}
fn fingerprint(file:&mut File)->Result<Value,String>{
 let mut info=BY_HANDLE_FILE_INFORMATION::default();
 if unsafe{GetFileInformationByHandle(file.as_raw_handle() as _,&mut info)}==0{return Err(std::io::Error::last_os_error().to_string())}
 if info.dwFileAttributes&0x410!=0||info.nNumberOfLinks!=1{return Err("恢复产物不是独立普通文件".into())}
 file.seek(SeekFrom::Start(0)).map_err(|e|e.to_string())?;
 let mut digest=Sha256::new();let mut bytes=[0u8;65536];loop{let n=file.read(&mut bytes).map_err(|e|e.to_string())?;if n==0{break}digest.update(&bytes[..n]);}
 Ok(json!({"volume":info.dwVolumeSerialNumber,"indexHigh":info.nFileIndexHigh,"indexLow":info.nFileIndexLow,"sha256":format!("{:x}",digest.finalize())}))
}
fn read_registry(dir:&Path)->Result<Vec<Value>,String>{
 let path=dir.join(REGISTRY);
 let bytes=match fs::read(path){Ok(v)=>v,Err(e) if e.kind()==std::io::ErrorKind::NotFound=>return Ok(Vec::new()),Err(e)=>return Err(e.to_string())};
 if bytes.len()>8*1024*1024{return Err("恢复清单过大，已停止清理".into())}
 let plaintext=protect(dir,&decode_hex(&bytes)?,false)?;
 let value:Value=serde_json::from_slice(&plaintext).map_err(|_|"恢复清单损坏，已停止清理")?;
 if value["version"]!=1{return Err("恢复清单版本无效，已停止清理".into())}
 let entries=value["entries"].as_array().ok_or("恢复清单无效，已停止清理")?.clone();
 let mut seen=HashSet::new();
 for entry in &entries{
  let name=entry["name"].as_str().filter(|v|single_name(v)).ok_or("恢复清单路径无效")?;
  let kind=entry["kind"].as_str().ok_or("恢复清单记录无效")?;
  let created=entry["created"].as_str().ok_or("恢复清单时间无效")?;
  if chrono::DateTime::parse_from_rfc3339(created).is_err()||!seen.insert(name.to_lowercase())||!valid_name(name,kind){return Err("恢复清单记录无效，已停止清理".into())}
  let files=entry["files"].as_array().ok_or("恢复清单文件无效")?;
  if (kind!="raw"&&files.len()!=1)||(kind=="raw"&&(files.is_empty()||files.len()>4)){return Err("恢复清单文件数量无效".into())}
  let mut members=HashSet::new();
  for file in files{
   let member=file["name"].as_str().ok_or("恢复清单文件名无效")?;
   let permitted=if kind=="raw"{matches!(member,"nexus.sqlite3"|"nexus.sqlite3-wal"|"nexus.sqlite3-shm"|"nexus.sqlite3-journal")}else{member==name};
   let identity=&file["identity"];let digest=identity["sha256"].as_str().unwrap_or("");
   if !permitted||!members.insert(member.to_lowercase())||["volume","indexHigh","indexLow"].iter().any(|key|identity[*key].as_u64().is_none_or(|v|v>u32::MAX as u64))||digest.len()!=64||!digest.bytes().all(|c|c.is_ascii_digit()||(b'a'..=b'f').contains(&c)){return Err("恢复清单文件记录无效，已停止清理".into())}
  }
  if kind=="raw"&&!members.contains("nexus.sqlite3"){return Err("原始救援记录缺少数据库".into())}
 }
 Ok(entries)
}
fn write_registry(dir:&Path,entries:&[Value])->Result<(),String>{
 let plaintext=serde_json::to_vec(&json!({"version":1,"entries":entries})).map_err(|e|e.to_string())?;
 let data=protect(dir,&plaintext,true)?.iter().map(|b|format!("{b:02x}")).collect::<String>();
 crate::storage_move::atomic_export(&dir.join(REGISTRY),&data)
}
pub(crate) fn registered_names(dir:&Path)->Result<HashSet<String>,String>{
 Ok(read_registry(dir)?.iter().filter_map(|entry|entry["name"].as_str().map(|name|name.to_lowercase())).collect())
}
pub(crate) fn register(dir:&Path,path:&Path,kind:&str)->Result<(),String>{
 let name=path.file_name().and_then(|v|v.to_str()).filter(|v|single_name(v)).ok_or("恢复产物名称无效")?;
 if path.parent()!=Some(dir)||!valid_name(name,kind){return Err("恢复产物路径无效".into())}
 let mut entries=read_registry(dir)?;
 if entries.iter().any(|v|v["name"].as_str().is_some_and(|v|v.eq_ignore_ascii_case(name))){return Err("恢复产物已登记".into())}
 let files=if kind=="raw"{
  let mut result=Vec::new();
  for item in fs::read_dir(path).map_err(|e|e.to_string())?{
   let item=item.map_err(|e|e.to_string())?;let member=item.file_name().to_string_lossy().into_owned();
   if !matches!(member.as_str(),"nexus.sqlite3"|"nexus.sqlite3-wal"|"nexus.sqlite3-shm"|"nexus.sqlite3-journal"){return Err("原始救援目录包含未知文件".into())}
   let mut f=open(&item.path(),false)?;result.push(json!({"name":member,"identity":fingerprint(&mut f)?}));
  }
  if !result.iter().any(|v|v["name"]=="nexus.sqlite3"){return Err("原始救援缺少数据库".into())}
  result
 }else{let mut f=open(path,false)?;vec![json!({"name":name,"identity":fingerprint(&mut f)?})]};
 entries.push(json!({"name":name,"kind":kind,"created":chrono::Utc::now().to_rfc3339(),"files":files}));
 write_registry(dir,&entries)
}
fn delete_file(file:&File)->Result<(),String>{
 let info=FILE_DISPOSITION_INFO{DeleteFile:true};
 if unsafe{SetFileInformationByHandle(file.as_raw_handle() as _,FileDispositionInfo,(&info as *const FILE_DISPOSITION_INFO).cast(),std::mem::size_of::<FILE_DISPOSITION_INFO>() as u32)}==0{return Err(std::io::Error::last_os_error().to_string())}Ok(())
}
fn prepare_verified(dir:&Path,entry:&Value)->Result<Option<File>,String>{
 let name=entry["name"].as_str().filter(|v|single_name(v)).ok_or("恢复产物名称无效")?;
 let kind=entry["kind"].as_str().ok_or("恢复产物类型无效")?;let path=dir.join(name);
 // Raw directories are retained until we can guarantee that a concurrent
 // writer cannot add a member between enumeration and deletion.
 if kind=="raw"{return Ok(None)}
 if kind=="restored"{for suffix in ["-wal","-shm","-journal"]{let mut n=path.as_os_str().to_os_string();n.push(suffix);if Path::new(&n).try_exists().map_err(|e|format!("无法检查恢复副本日志：{e}"))?{return Ok(None)}}}
 let files=entry["files"].as_array().ok_or("恢复清单无效")?;
 if files.len()!=1||files[0]["name"]!=name{return Err("恢复清单文件不一致".into())}
 if !path.try_exists().map_err(|e|format!("无法检查恢复产物：{e}"))?{return Ok(None)}
 let mut file=open(&path,true).map_err(|e|format!("无法独占恢复产物 {}：{e}",path.display()))?;
 if fingerprint(&mut file)?!=files[0]["identity"]{return Ok(None)}
 Ok(Some(file))
}
pub(crate) fn cleanup(dir:&Path,keep:usize,protected:&[std::path::PathBuf])->Result<(),String>{
 let mut entries=read_registry(dir)?;let mut deleted=HashSet::new();let mut prepared=Vec::new();
 for kind in ["before","restored","raw"]{
  let mut indices:Vec<usize>=entries.iter().enumerate().filter(|(_,v)|v["kind"]==kind).map(|(i,_)|i).collect();
  indices.sort_by(|a,b|entries[*b]["created"].as_str().cmp(&entries[*a]["created"].as_str()));
  for i in indices.into_iter().skip(keep){
   let Some(name)=entries[i]["name"].as_str()else{return Err("恢复清单无效".into())};let path=dir.join(name);
   if protected.iter().any(|p|crate::path_key(p)==crate::path_key(&path)){continue}
   if let Some(file)=prepare_verified(dir,&entries[i])?{prepared.push((i,file));}
  }
 }
 // All records and candidate handles are checked before the first deletion.
 let mut errors=Vec::new();
 for (index,file) in prepared{match delete_file(&file){Ok(())=>{deleted.insert(index);},Err(e)=>errors.push(e)}}
 let removed=deleted.len();
 entries=entries.into_iter().enumerate().filter_map(|(i,v)|(!deleted.contains(&i)).then_some(v)).collect();
 if let Err(e)=write_registry(dir,&entries){return Err(format!("已清理 {removed} 个文件，但无法更新清单：{e}"))}
 if !errors.is_empty(){return Err(format!("已清理 {removed} 个文件，其余文件保留：{}",errors.join("；")))}
 Ok(())
}

#[cfg(test)]
mod tests{
 use super::*;
 fn fixture()->std::path::PathBuf{let p=std::env::temp_dir().join(format!("nexus-registry-{}",uuid::Uuid::new_v4()));fs::create_dir(&p).unwrap();p}
 #[test] fn deletes_only_registered_unchanged_unprotected_files(){
  let d=fixture();let a=d.join(format!("nexus-before-restore-{}.nexus",uuid::Uuid::new_v4()));let b=d.join(format!("nexus-before-restore-{}.nexus",uuid::Uuid::new_v4()));let c=d.join(format!("nexus-before-restore-{}.nexus",uuid::Uuid::new_v4()));
  fs::write(&a,b"a").unwrap();fs::write(&b,b"b").unwrap();fs::write(&c,b"unregistered").unwrap();
  register(&d,&a,"before").unwrap();register(&d,&b,"before").unwrap();
  cleanup(&d,0,&[b.clone()]).unwrap();assert!(!a.exists());assert!(b.exists());assert!(c.exists());fs::remove_dir_all(d).unwrap();
 }
 #[test] fn modified_or_replaced_and_corrupt_registry_are_preserved(){
  let d=fixture();let a=d.join(format!("nexus-before-restore-{}.nexus",uuid::Uuid::new_v4()));fs::write(&a,b"original").unwrap();register(&d,&a,"before").unwrap();
  fs::write(&a,b"changed").unwrap();cleanup(&d,0,&[]).unwrap();assert_eq!(fs::read(&a).unwrap(),b"changed");
  fs::remove_file(&a).unwrap();fs::write(&a,b"original").unwrap();cleanup(&d,0,&[]).unwrap();assert!(a.exists());
  fs::write(d.join(REGISTRY),b"{bad").unwrap();assert!(cleanup(&d,0,&[]).is_err());assert!(a.exists());fs::remove_dir_all(d).unwrap();
 }
 #[test] fn raw_directory_with_extra_content_is_preserved(){
  let d=fixture();let raw=d.join(format!("Nexus-原始救援-{}",uuid::Uuid::new_v4()));fs::create_dir(&raw).unwrap();fs::write(raw.join("nexus.sqlite3"),b"db").unwrap();
  register(&d,&raw,"raw").unwrap();fs::write(raw.join("user-data"),b"keep").unwrap();cleanup(&d,0,&[]).unwrap();
  assert_eq!(fs::read(raw.join("user-data")).unwrap(),b"keep");assert!(raw.join("nexus.sqlite3").exists());fs::remove_dir_all(d).unwrap();
 }
 #[test] fn invalid_registry_names_and_hardlinks_are_rejected(){
  let d=fixture();let other=d.join("user-data");fs::write(&other,b"user").unwrap();
  let linked=d.join(format!("nexus-before-restore-{}.nexus",uuid::Uuid::new_v4()));fs::hard_link(&other,&linked).unwrap();
  assert!(register(&d,&linked,"before").is_err());assert!(other.exists());
  fs::write(d.join(REGISTRY),serde_json::to_vec(&json!({"version":1,"entries":[{"name":"user-data","kind":"before","created":"2026","files":[]}]})).unwrap()).unwrap();
  assert!(cleanup(&d,0,&[]).is_err());assert_eq!(fs::read(&other).unwrap(),b"user");fs::remove_dir_all(d).unwrap();
 }
 #[test] fn partial_corruption_is_rejected_before_any_deletion(){
  let d=fixture();let a=d.join(format!("nexus-before-restore-{}.nexus",uuid::Uuid::new_v4()));let b=d.join(format!("nexus-before-restore-{}.nexus",uuid::Uuid::new_v4()));
  fs::write(&a,b"a").unwrap();fs::write(&b,b"b").unwrap();register(&d,&a,"before").unwrap();register(&d,&b,"before").unwrap();
  let mut entries=read_registry(&d).unwrap();entries[1]["files"]=json!([]);write_registry(&d,&entries).unwrap();
  assert!(cleanup(&d,0,&[]).is_err());assert!(a.exists());assert!(b.exists());fs::remove_dir_all(d).unwrap();
 }
 #[test] fn changed_ciphertext_and_registry_from_another_directory_are_rejected(){
  let d=fixture();let other=fixture();let a=d.join(format!("nexus-before-restore-{}.nexus",uuid::Uuid::new_v4()));
  fs::write(&a,b"a").unwrap();register(&d,&a,"before").unwrap();let mut bytes=fs::read(d.join(REGISTRY)).unwrap();
  fs::write(other.join(REGISTRY),&bytes).unwrap();assert!(read_registry(&other).is_err());
  let i=bytes.len()/2;bytes[i]=if bytes[i]==b'0'{b'1'}else{b'0'};fs::write(d.join(REGISTRY),bytes).unwrap();
  assert!(cleanup(&d,0,&[]).is_err());assert!(a.exists());fs::remove_dir_all(d).unwrap();fs::remove_dir_all(other).unwrap();
 }
 #[test] fn legacy_plaintext_registry_is_not_imported(){
  let d=fixture();let a=d.join(format!("nexus-before-restore-{}.nexus",uuid::Uuid::new_v4()));fs::write(&a,b"a").unwrap();
  fs::write(d.join(".nexus-restore-artifacts.json"),br#"{"version":1,"entries":[]}"#).unwrap();
  assert!(read_registry(&d).unwrap().is_empty());cleanup(&d,0,&[]).unwrap();assert!(a.exists());fs::remove_dir_all(d).unwrap();
 }
}
