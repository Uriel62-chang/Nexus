use std::{ffi::OsStr,io::Read,os::windows::ffi::OsStrExt,path::{Component,Path,Prefix}};
use windows_sys::Win32::UI::Controls::Dialogs::{GetOpenFileNameW,CommDlgExtendedError,OPENFILENAMEW,OFN_FILEMUSTEXIST,OFN_PATHMUSTEXIST,OFN_NOCHANGEDIR};
pub(crate) fn valid_pdf_path(value:&str)->bool{
 if value.is_empty()||value.encode_utf16().count()>32760||value.chars().any(|c|c.is_control())||value.split(['\\','/']).any(|part|part=="."||part==".."){return false}
 let path=Path::new(value);let mut components=path.components();
 if !matches!(components.next(),Some(Component::Prefix(prefix)) if matches!(prefix.kind(),Prefix::Disk(_)|Prefix::VerbatimDisk(_))){return false}
 if !matches!(components.next(),Some(Component::RootDir)){return false}
 if components.any(|c|match c{Component::Normal(s)=>s.to_string_lossy().chars().any(|x|":*?\"<>|".contains(x)),_=>true}){return false}
 path.extension().and_then(OsStr::to_str).is_some_and(|s|s.eq_ignore_ascii_case("pdf"))
}
fn pdf_existing(path:&str)->Result<std::path::PathBuf,String>{
 if !valid_pdf_path(path){return Err("PDF 路径无效，请重新选择本地 PDF 文件".into())}
 let path=crate::isolation::confine_file(Path::new(path),"linked PDF")?;
 let canonical=std::fs::canonicalize(path).map_err(|_|"PDF 文件不存在或无法访问，请重新选择".to_string())?;
 if !valid_pdf_path(&canonical.to_string_lossy()){return Err("PDF 必须位于本地磁盘".into())}
 let mut file=std::fs::File::open(&canonical).map_err(|_|"PDF 文件不存在或无法访问，请重新选择".to_string())?;
 if !file.metadata().map_err(|e|e.to_string())?.is_file(){return Err("所选路径不是文件".into())}
 let mut bytes=[0u8;5];file.read_exact(&mut bytes).map_err(|_|"PDF 文件无效或无法读取".to_string())?;if &bytes!=b"%PDF-"{return Err("文件不是有效的 PDF，请重新选择".into())}
 Ok(canonical)
}
fn choose(owner:isize,english:bool)->Result<Option<String>,String>{
 let mut filename=vec![0u16;32768];let title:Vec<u16>=if english{"Choose a local PDF"}else{"选择本地 PDF 文件"}.encode_utf16().chain(Some(0)).collect();let filter:Vec<u16>="PDF 文件\0*.pdf\0\0".encode_utf16().collect();let initial:Vec<u16>=crate::isolation::dialog_start_dir().map(|p|p.as_os_str().encode_wide().chain(Some(0)).collect()).unwrap_or_default();
 let mut dialog=OPENFILENAMEW::default();dialog.lStructSize=std::mem::size_of::<OPENFILENAMEW>() as u32;dialog.hwndOwner=owner as _;dialog.lpstrFile=filename.as_mut_ptr();dialog.nMaxFile=filename.len() as u32;dialog.lpstrTitle=title.as_ptr();dialog.lpstrFilter=filter.as_ptr();dialog.Flags=OFN_FILEMUSTEXIST|OFN_PATHMUSTEXIST|OFN_NOCHANGEDIR;if !initial.is_empty(){dialog.lpstrInitialDir=initial.as_ptr()}
 if unsafe{GetOpenFileNameW(&mut dialog)}==0{let code=unsafe{CommDlgExtendedError()};return if code==0{Ok(None)}else{Err(format!("文件选择对话框错误：{code}"))}}
 let len=filename.iter().position(|&c|c==0).ok_or("路径过长")?;let path=String::from_utf16(&filename[..len]).map_err(|e|e.to_string())?;pdf_existing(&path)?;Ok(Some(path))
}
#[tauri::command]
pub async fn choose_literature_pdf(app:tauri::AppHandle,english:bool)->Result<Option<String>,String>{use tauri::Manager;let owner=app.get_webview_window("main").and_then(|w|w.hwnd().ok()).map(|h|h.0 as isize).unwrap_or(0);tauri::async_runtime::spawn_blocking(move||std::thread::spawn(move||choose(owner,english)).join().map_err(|_|"PDF 选择线程异常".to_string())?).await.map_err(|e|e.to_string())?}
#[tauri::command]
pub async fn open_literature_pdf(path:String)->Result<(),String>{tauri::async_runtime::spawn_blocking(move||{
 if crate::isolation::current().is_some(){return Err("隔离测试模式不打开外部程序".into())}
 let _verified=pdf_existing(&path)?;let file:Vec<u16>=OsStr::new(&path).encode_wide().chain(Some(0)).collect();let verb:Vec<u16>="open".encode_utf16().chain(Some(0)).collect();let result=unsafe{windows_sys::Win32::UI::Shell::ShellExecuteW(std::ptr::null_mut(),verb.as_ptr(),file.as_ptr(),std::ptr::null(),std::ptr::null(),windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL)} as isize;if result<=32{return Err(format!("无法打开 PDF，请检查系统默认程序（{result}）"))}Ok(())
 }).await.map_err(|e|e.to_string())?}
#[cfg(test)] mod tests{use super::*;#[test]fn accepts_only_local_absolute_pdf_paths(){assert!(valid_pdf_path(r"C:\Papers\paper.PDF"));assert!(!valid_pdf_path(r"C:\Papers\paper.pdf.exe"));assert!(!valid_pdf_path(r"C:\Papers\..\paper.pdf"));assert!(!valid_pdf_path(r"\\server\share\paper.pdf"));assert!(!valid_pdf_path("https://example.com/paper.pdf"));assert!(!valid_pdf_path(r"C:\paper.pdf:evil"));assert!(!valid_pdf_path(r"C:\dir:stream\paper.pdf"));}
 #[test]fn checks_real_file_signature_and_missing_file(){let dir=std::env::temp_dir().join(format!("nexus-pdf-{}",uuid::Uuid::new_v4()));std::fs::create_dir(&dir).unwrap();let good=dir.join("good.pdf");let bad=dir.join("bad.pdf");std::fs::write(&good,b"%PDF-1.7\n").unwrap();std::fs::write(&bad,b"not a pdf").unwrap();assert!(pdf_existing(good.to_str().unwrap()).is_ok());assert!(pdf_existing(bad.to_str().unwrap()).is_err());assert!(pdf_existing(dir.join("missing.pdf").to_str().unwrap()).is_err());std::fs::remove_dir_all(dir).unwrap();}}
