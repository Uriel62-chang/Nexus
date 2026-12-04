//! Test-build filesystem isolation.
//!
//! Production builds never activate this policy. A build compiled with the
//! `test-isolation` feature must be given an explicit, previously unused (or
//! previously marked) test root through `NEXUS_TEST_ROOT`. Without it the test
//! build refuses to start; it never falls back to the production app data
//! directory.
//!
//! The test root is the only data location used by the test build:
//!
//! - `<root>/app-data` replaces Tauri's app data directory
//! - `<root>/bin` replaces the executable directory (portable config)
//! - `<root>/temp` replaces the system temporary directory for staging
//! - `<root>/webview` is the WebView2 data directory
//! - `<root>/evidence` stores the root marker, startup manifest and audit log
//!
//! Existing paths are accepted only after opening them and asking Windows for
//! the final path of the opened handle. This defeats drive aliases, short
//! names, `..`, junctions and symbolic links. Reparse points inside the test
//! root are rejected, and regular files with more than one hard link are
//! rejected. Handles are held without delete sharing while the caller uses the
//! validated path, which closes the usual check-then-replace window for the
//! file that was checked.
//!
//! New paths are resolved through their nearest existing ancestor, which is
//! itself opened and checked. Write targets are validated again by the low
//! level file helpers while the parent directory handles are held.
//!
//! This is a containment mechanism for accidental test access to production
//! data, not a security boundary against a hostile process running as the same
//! Windows user.

use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::ffi::{OsStr, OsString};
use std::fs::{self, File, OpenOptions};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Component, Path, PathBuf};
use std::sync::{Mutex, OnceLock};

#[cfg(windows)]
use std::os::windows::ffi::OsStrExt;
#[cfg(windows)]
use std::os::windows::io::{AsRawHandle, FromRawHandle};
#[cfg(windows)]
use windows_sys::Win32::Foundation::{GENERIC_READ, HANDLE, INVALID_HANDLE_VALUE};
#[cfg(windows)]
use windows_sys::Win32::Storage::FileSystem::{
    CreateFileW, GetFileInformationByHandle, GetFinalPathNameByHandleW,
    BY_HANDLE_FILE_INFORMATION, FILE_ATTRIBUTE_DIRECTORY,
    FILE_ATTRIBUTE_NORMAL, FILE_ATTRIBUTE_REPARSE_POINT, FILE_FLAG_BACKUP_SEMANTICS,
    FILE_FLAG_OPEN_REPARSE_POINT, FILE_SHARE_READ, FILE_SHARE_WRITE, FILE_NAME_NORMALIZED,
    OPEN_EXISTING, VOLUME_NAME_DOS,
};

pub(crate) const TEST_IDENTIFIER: &str = "app.nexus.test";
pub(crate) const TEST_MUTEX_PREFIX: &str = "Local\\Nexus.Test.Isolation.v1.";
const PRODUCTION_MUTEX: &str = "Local\\Nexus.App.Workspace.v1";
const ROOT_MARKER: &str = ".nexus-test-root.json";
const ROOT_SCHEMA: u64 = 1;
const ROOT_PURPOSE: &str = "Nexus isolated test data";
const MAX_CONFIG_BYTES: u64 = 1024 * 1024;

static TEST_ROOT: OnceLock<TestRoot> = OnceLock::new();
static AUDIT_LOCK: Mutex<()> = Mutex::new(());

/// A prepared and validated test root. Created only from an explicitly
/// supplied directory that is either empty or carries our marker.
#[derive(Debug)]
pub(crate) struct TestRoot {
    root: PathBuf,
    app_data: PathBuf,
    bin: PathBuf,
    temp: PathBuf,
    webview: PathBuf,
    evidence: PathBuf,
    run_id: String,
}

impl TestRoot {
    pub(crate) fn root(&self) -> &Path { &self.root }
    pub(crate) fn app_data(&self) -> &Path { &self.app_data }
    pub(crate) fn bin(&self) -> &Path { &self.bin }
    pub(crate) fn temp(&self) -> &Path { &self.temp }
    pub(crate) fn webview(&self) -> &Path { &self.webview }
    pub(crate) fn evidence(&self) -> &Path { &self.evidence }
    pub(crate) fn run_id(&self) -> &str { &self.run_id }

    fn marker_path(&self) -> PathBuf { self.root.join(ROOT_MARKER) }

    /// Open an existing path, verify its final handle path is inside the root
    /// and reject reparse points and multiply-linked files. The returned guard
    /// keeps the file and its parent directories open without delete sharing.
    fn open_existing(&self, path: &Path, purpose: &str) -> Result<ConfinedFile, String> {
        if !path.is_absolute() {
            return self.deny(purpose, path, None, "path is not absolute");
        }
        let ancestors = self.lock_ancestors(path, purpose)?;
        let no_follow = open_no_follow(path).map_err(|error| {
            format!("无法检查测试数据路径 {}：{error}", path.display())
        })?;
        let attributes = attributes(&no_follow);
        if attributes & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
            return self.deny(purpose, path, None, "reparse point inside test root");
        }
        let is_dir = attributes & FILE_ATTRIBUTE_DIRECTORY != 0;
        let normal = open_normal(path).map_err(|error| {
            format!("无法打开测试数据路径 {}：{error}", path.display())
        })?;
        let info = handle_info(&normal)?;
        let final_path = final_path(&normal)?;
        if !is_within(&self.root, &final_path) {
            return self.deny(purpose, path, Some(&final_path), "resolved outside test root");
        }
        if !is_dir && info.nNumberOfLinks > 1 {
            return self.deny(
                purpose,
                path,
                Some(&final_path),
                &format!("file has {} hard links", info.nNumberOfLinks),
            );
        }
        self.audit("allow", purpose, path, Some(&final_path), "existing");
        Ok(ConfinedFile {
            file: normal,
            final_path,
            is_dir,
            _no_follow: no_follow,
            _ancestors: ancestors,
        })
    }

    /// Open each existing directory between the root and the requested path,
    /// keeping handles without delete sharing so its ancestry cannot be
    /// renamed or replaced during the check.
    fn lock_ancestors(&self, path: &Path, purpose: &str) -> Result<Vec<File>, String> {
        let mut guards = Vec::new();
        let root_guard = open_without_delete(&self.root)?;
        if final_path(&root_guard)? != self.root {
            return self.deny(purpose, path, None, "root handle changed");
        }
        guards.push(root_guard);
        let relative = match path.strip_prefix(&self.root) {
            Ok(value) => value.to_path_buf(),
            Err(_) => {
                // Could be an alias/short name; open the nearest existing
                // ancestor and let the final handle check below validate it.
                let mut current = path.to_path_buf();
                loop {
                    if current.try_exists().map_err(|e| e.to_string())? {
                        break;
                    }
                    current = current
                        .parent()
                        .ok_or("测试数据路径没有有效父目录")?
                        .to_path_buf();
                }
                let ancestor = open_no_follow(&current)?;
                let info = handle_info(&ancestor)?;
                if info.dwFileAttributes & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
                    return self.deny(purpose, path, Some(&current), "ancestor is a reparse point");
                }
                let ancestor_final = final_path(&ancestor)?;
                if !is_within(&self.root, &ancestor_final) {
                    return self.deny(
                        purpose,
                        path,
                        Some(&ancestor_final),
                        "ancestor outside test root",
                    );
                }
                return Ok(Vec::new());
            }
        };
        let mut current = self.root.clone();
        let components: Vec<Component> = relative.components().collect();
        for component in components.iter().take(components.len().saturating_sub(1)) {
            let name = component.as_os_str();
            if name.is_empty() {
                continue;
            }
            current.push(name);
            if !current.try_exists().map_err(|e| e.to_string())? {
                break;
            }
            let dir = open_no_follow(&current)?;
            let info = handle_info(&dir)?;
            if info.dwFileAttributes & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
                return self.deny(purpose, path, Some(&current), "ancestor is a reparse point");
            }
            if info.dwFileAttributes & FILE_ATTRIBUTE_DIRECTORY == 0 {
                return self.deny(purpose, path, Some(&current), "ancestor is not a directory");
            }
            let final_dir = final_path(&dir)?;
            if !is_within(&self.root, &final_dir) {
                return self.deny(purpose, path, Some(&final_dir), "ancestor outside test root");
            }
            guards.push(dir);
        }
        Ok(guards)
    }

    pub(crate) fn check_directory(&self, path: &Path, purpose: &str) -> Result<PathBuf, String> {
        let entry = self.open_existing(path, purpose)?;
        if !entry.is_dir {
            return self.deny(purpose, path, Some(&entry.final_path), "expected a directory");
        }
        Ok(entry.final_path)
    }

    pub(crate) fn check_file(&self, path: &Path, purpose: &str) -> Result<PathBuf, String> {
        let entry = self.open_existing(path, purpose)?;
        if entry.is_dir {
            return self.deny(purpose, path, Some(&entry.final_path), "expected a file");
        }
        Ok(entry.final_path)
    }

    /// Validate a path that may or may not exist. Existing entries must be
    /// files inside the root; new entries must have a confined parent.
    pub(crate) fn check_write_target(&self, path: &Path, purpose: &str) -> Result<PathBuf, String> {
        if path.try_exists().map_err(|e| format!("无法检查写入目标：{e}"))? {
            let final_path = self.check_file(path, purpose)?;
            self.audit("allow", purpose, path, Some(&final_path), "existing write target");
            return Ok(final_path);
        }
        let final_path = self.resolve_new(path, purpose)?;
        self.audit("allow", purpose, path, Some(&final_path), "new write target");
        Ok(final_path)
    }

    /// Validate a path and return a guard holding the confined parent
    /// directories while a low-level write/replace happens.
    pub(crate) fn guard_write_target(
        &self,
        path: &Path,
        purpose: &str,
    ) -> Result<WriteGuard, String> {
        if path.try_exists().map_err(|e| format!("无法检查写入目标：{e}"))? {
            let final_path = self.check_file(path, purpose)?;
            let parent = final_path.parent().ok_or("写入目标没有父目录")?;
            let ancestors = self.lock_existing_ancestors(parent, purpose)?;
            return Ok(WriteGuard { path: final_path, _ancestors: ancestors });
        }
        let final_path = self.resolve_new(path, purpose)?;
        let parent = final_path.parent().ok_or("写入目标没有父目录")?;
        let ancestors = self.lock_existing_ancestors(parent, purpose)?;
        Ok(WriteGuard { path: final_path, _ancestors: ancestors })
    }

    fn lock_existing_ancestors(&self, directory: &Path, purpose: &str) -> Result<Vec<File>, String> {
        let relative = directory
            .strip_prefix(&self.root)
            .map_err(|_| format!("目录不在测试根目录内：{}", directory.display()))?;
        let mut current = self.root.clone();
        let mut guards = Vec::new();
        let root_guard = open_without_delete(&current)?;
        if final_path(&root_guard)? != self.root {
            return self.deny(purpose, directory, None, "root handle changed");
        }
        guards.push(root_guard);
        for component in relative.components() {
            current.push(component.as_os_str());
            let guard = open_without_delete(&current)?;
            let info = handle_info(&guard)?;
            if info.dwFileAttributes & FILE_ATTRIBUTE_REPARSE_POINT != 0
                || info.dwFileAttributes & FILE_ATTRIBUTE_DIRECTORY == 0
            {
                return self.deny(purpose, directory, Some(&current), "unsafe ancestor");
            }
            guards.push(guard);
        }
        Ok(guards)
    }

    fn resolve_new(&self, path: &Path, purpose: &str) -> Result<PathBuf, String> {
        if !path.is_absolute() {
            return self.deny(purpose, path, None, "path is not absolute");
        }
        let mut existing = path.to_path_buf();
        let mut missing: Vec<OsString> = Vec::new();
        loop {
            if existing.try_exists().map_err(|e| format!("无法检查路径：{e}"))? {
                break;
            }
            let name = existing
                .file_name()
                .ok_or_else(|| format!("测试数据路径没有文件名：{}", path.display()))?;
            if name.is_empty() {
                return self.deny(purpose, path, None, "empty file name");
            }
            missing.push(name.to_os_string());
            existing = existing
                .parent()
                .filter(|parent| !parent.as_os_str().is_empty())
                .ok_or_else(|| format!("测试数据路径没有有效父目录：{}", path.display()))?
                .to_path_buf();
        }
        for component in existing.components() {
            if matches!(component, Component::CurDir | Component::ParentDir) {
                return self.deny(purpose, path, None, "ambiguous path component");
            }
        }
        let ancestor = self.check_directory(&existing, purpose)?;
        let mut final_path = ancestor;
        for name in missing.iter().rev() {
            if name == OsStr::new(".") || name == OsStr::new("..") {
                return self.deny(purpose, path, None, "ambiguous file name");
            }
            final_path.push(name);
        }
        if !is_within(&self.root, &final_path) {
            return self.deny(purpose, path, Some(&final_path), "new path outside test root");
        }
        Ok(final_path)
    }

    pub(crate) fn ensure_dir_all(&self, path: &Path, purpose: &str) -> Result<PathBuf, String> {
        if path.try_exists().map_err(|e| format!("无法检查目录：{e}"))? {
            return self.check_directory(path, purpose);
        }
        let final_path = self.resolve_new(path, purpose)?;
        let relative = final_path
            .strip_prefix(&self.root)
            .map_err(|_| format!("目录不在测试根目录内：{}", final_path.display()))?;
        let mut current = self.root.clone();
        for component in relative.components() {
            current.push(component.as_os_str());
            if current.try_exists().map_err(|e| format!("无法检查目录：{e}"))? {
                self.check_directory(&current, purpose)?;
                continue;
            }
            fs::create_dir(&current)
                .map_err(|error| format!("无法创建测试目录 {}：{error}", current.display()))?;
            self.check_directory(&current, purpose)?;
        }
        Ok(final_path)
    }

    pub(crate) fn read_file(
        &self,
        path: &Path,
        purpose: &str,
        max_bytes: u64,
    ) -> Result<Vec<u8>, String> {
        let mut entry = self.open_existing(path, purpose)?;
        if entry.is_dir {
            return self.deny(purpose, path, Some(&entry.final_path), "expected a file");
        }
        let length = entry.len();
        if length > max_bytes {
            return Err(format!(
                "测试数据文件超过允许大小（{} > {} 字节）：{}",
                length,
                max_bytes,
                entry.final_path.display()
            ));
        }
        let mut bytes = Vec::with_capacity(length as usize);
        let source = entry.file()?;
        source.seek(SeekFrom::Start(0)).map_err(|e| e.to_string())?;
        source.read_to_end(&mut bytes).map_err(|e| e.to_string())?;
        Ok(bytes)
    }

    fn deny<T>(
        &self,
        purpose: &str,
        requested: &Path,
        resolved: Option<&Path>,
        reason: &str,
    ) -> Result<T, String> {
        self.audit("deny", purpose, requested, resolved, reason);
        Err(format!(
            "测试隔离拒绝访问：{reason}（用途：{purpose}；路径：{}）",
            requested.display()
        ))
    }

    fn audit(
        &self,
        decision: &str,
        purpose: &str,
        requested: &Path,
        resolved: Option<&Path>,
        detail: &str,
    ) {
        let _guard = AUDIT_LOCK.lock();
        let line = format!(
            "{} decision={} purpose={} requested={} resolved={} detail={}\n",
            chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true),
            decision,
            purpose.replace('\n', " "),
            requested.display(),
            resolved.map(|path| path.display().to_string()).unwrap_or_else(|| "-".into()),
            detail.replace('\n', " "),
        );
        let path = self.evidence.join("audit.log");
        if let Ok(mut file) = OpenOptions::new().create(true).append(true).open(path) {
            let _ = file.write_all(line.as_bytes());
            let _ = file.sync_data();
        }
    }
}

pub(crate) struct ConfinedFile {
    file: File,
    pub(crate) final_path: PathBuf,
    pub(crate) is_dir: bool,
    _no_follow: File,
    _ancestors: Vec<File>,
}

impl ConfinedFile {
    pub(crate) fn file(&mut self) -> Result<&mut File, String> {
        Ok(&mut self.file)
    }
    pub(crate) fn len(&self) -> u64 {
        handle_info(&self.file)
            .map(|info| ((info.nFileSizeHigh as u64) << 32) | info.nFileSizeLow as u64)
            .unwrap_or(0)
    }
}

pub(crate) struct WriteGuard {
    path: PathBuf,
    _ancestors: Vec<File>,
}

impl WriteGuard {
    pub(crate) fn path(&self) -> &Path { &self.path }
}

/// A prepared root and its evidence, used by tests and by startup.
pub(crate) fn prepare_at(
    raw_root: &Path,
    production_paths: &[PathBuf],
    identifier: &str,
) -> Result<TestRoot, String> {
    if !raw_root.is_absolute() {
        return Err("NEXUS_TEST_ROOT 必须是绝对路径".into());
    }
    if raw_root.file_name().is_none() {
        return Err("NEXUS_TEST_ROOT 不能是磁盘或共享根目录".into());
    }
    reject_production_ancestor_artifacts(raw_root)?;
    let raw_canonical = canonical_or_lexical(raw_root)?;
    for production in production_paths {
        let production = canonical_or_lexical(production)?;
        if overlaps(&raw_canonical, &production) {
            return Err(format!(
                "测试根目录与正式应用数据位置重叠，已拒绝启动：{} 与 {}",
                raw_canonical.display(),
                production.display()
            ));
        }
    }
    let root = prepare_root_directory(raw_root)?;
    reject_production_ancestor_artifacts(&root)?;
    for production in production_paths {
        let production = canonical_or_lexical(production)?;
        if overlaps(&root, &production) {
            return Err(format!(
                "测试根目录与正式应用数据位置重叠，已拒绝启动：{} 与 {}",
                root.display(),
                production.display()
            ));
        }
    }
    let marker = root.join(ROOT_MARKER);
    if marker.try_exists().map_err(|e| format!("无法检查测试根标记：{e}"))? {
        let bytes = read_small_file(&marker, MAX_CONFIG_BYTES)?;
        let value: Value = serde_json::from_slice(&bytes)
            .map_err(|_| "测试根标记不是有效 JSON，已拒绝启动".to_string())?;
        if value["schema"].as_u64() != Some(ROOT_SCHEMA)
            || value["purpose"].as_str() != Some(ROOT_PURPOSE)
            || value["identifier"].as_str() != Some(identifier)
        {
            return Err("测试根标记不属于当前隔离协议，已拒绝启动".into());
        }
        let recorded = value["root"].as_str().ok_or("测试根标记缺少根路径")?;
        if !same_path(Path::new(recorded), &root) {
            return Err(format!(
                "测试根标记记录的是 {}，与当前根目录 {} 不一致",
                recorded,
                root.display()
            ));
        }
    } else {
        require_empty_directory(&root)?;
        let content = serde_json::to_vec_pretty(&json!({
            "schema": ROOT_SCHEMA,
            "purpose": ROOT_PURPOSE,
            "identifier": identifier,
            "root": root.to_string_lossy(),
            "createdAt": chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true),
        }))
        .map_err(|e| e.to_string())?;
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&marker)
            .map_err(|e| format!("无法创建测试根标记：{e}"))?;
        file.write_all(&content).and_then(|_| file.sync_all())
            .map_err(|e| format!("无法写入测试根标记：{e}"))?;
    }

    let app_data = root.join("app-data");
    let bin = root.join("bin");
    let temp = root.join("temp");
    let webview = root.join("webview");
    let evidence = root.join("evidence");
    for directory in [&app_data, &bin, &temp, &webview, &evidence] {
        fs::create_dir_all(directory)
            .map_err(|e| format!("无法创建测试布局目录 {}：{e}", directory.display()))?;
    }
    let run_id = uuid::Uuid::new_v4().to_string();
    let test_root = TestRoot {
        root,
        app_data,
        bin,
        temp,
        webview,
        evidence,
        run_id,
    };
    for directory in [&test_root.app_data, &test_root.bin, &test_root.temp, &test_root.webview, &test_root.evidence] {
        test_root.check_directory(directory, "test layout")?;
    }
    test_root.write_startup_manifest(identifier)?;
    test_root.audit("allow", "startup", test_root.root(), Some(test_root.root()), "test root prepared");
    Ok(test_root)
}

fn prepare_root_directory(raw: &Path) -> Result<PathBuf, String> {
    if raw.try_exists().map_err(|e| format!("无法检查测试根目录：{e}"))? {
        final_path_of_existing_directory(raw)
    } else {
        let parent = raw.parent().ok_or("测试根目录没有父目录")?;
        if !parent.try_exists().map_err(|e| format!("无法检查测试根父目录：{e}"))? {
            return Err(format!(
                "测试根目录的父目录不存在，请先创建：{}",
                parent.display()
            ));
        }
        fs::create_dir(raw).map_err(|e| format!("无法创建测试根目录 {}：{e}", raw.display()))?;
        final_path_of_existing_directory(raw)
    }
}

fn require_empty_directory(path: &Path) -> Result<(), String> {
    let mut entries = fs::read_dir(path).map_err(|e| format!("无法读取测试根目录：{e}"))?;
    if entries.next().is_some() {
        return Err(format!(
            "测试根目录既没有隔离标记也不是空目录，已拒绝使用：{}",
            path.display()
        ));
    }
    Ok(())
}

/// A test root must not be created inside an existing Nexus data directory.
/// This catches attempts such as choosing a subdirectory of the production
/// app-data folder before the root marker exists.
fn reject_production_ancestor_artifacts(root: &Path) -> Result<(), String> {
    for ancestor in root.ancestors().skip(1) {
        let entries = fs::read_dir(ancestor)
            .map_err(|e| format!("无法检查测试根上级目录 {}：{e}", ancestor.display()))?;
        for entry in entries {
            let entry = entry.map_err(|e| e.to_string())?;
            let name = entry.file_name().to_string_lossy().into_owned();
            let is_artifact = matches!(
                name.as_str(),
                "storage-location.json"
                    | ".nexus-last-location.json"
                    | ".nexus-database-initialized"
                    | "nexus.sqlite3"
            ) || name.starts_with("nexus.sqlite3-")
                || (name.starts_with("nexus-restored-") && name.ends_with(".sqlite3"))
                || (name.starts_with("nexus-before-restore-") && name.ends_with(".nexus"))
                || name.starts_with("Nexus-原始救援-");
            if is_artifact {
                return Err(format!(
                    "测试根目录位于已有 Nexus 数据目录内，已拒绝启动：{}（发现 {}）",
                    root.display(),
                    entry.path().display()
                ));
            }
        }
    }
    Ok(())
}

fn final_path_of_existing_directory(path: &Path) -> Result<PathBuf, String> {
    let file = open_without_delete(path)?;
    let info = handle_info(&file)?;
    if info.dwFileAttributes & FILE_ATTRIBUTE_DIRECTORY == 0 {
        return Err(format!("测试根路径不是目录：{}", path.display()));
    }
    final_path(&file)
}

fn read_small_file(path: &Path, max_bytes: u64) -> Result<Vec<u8>, String> {
    let file = open_without_delete(path)?;
    let info = handle_info(&file)?;
    if info.dwFileAttributes & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
        return Err(format!("文件是重解析点，已拒绝：{}", path.display()));
    }
    if info.dwFileAttributes & FILE_ATTRIBUTE_DIRECTORY != 0 {
        return Err(format!("期望文件但找到目录：{}", path.display()));
    }
    if info.nNumberOfLinks > 1 {
        return Err(format!("文件存在多个硬链接，已拒绝：{}", path.display()));
    }
    let length = ((info.nFileSizeHigh as u64) << 32) | info.nFileSizeLow as u64;
    if length > max_bytes {
        return Err(format!("文件超过允许大小：{}", path.display()));
    }
    let mut source = file;
    let mut bytes = Vec::with_capacity(length as usize);
    source.read_to_end(&mut bytes).map_err(|e| e.to_string())?;
    Ok(bytes)
}

impl TestRoot {
    fn write_startup_manifest(&self, identifier: &str) -> Result<(), String> {
        let executable = std::env::current_exe().map_err(|e| format!("无法确定程序位置：{e}"))?;
        let executable_hash = hash_file(&executable).unwrap_or_else(|error| format!("unavailable: {error}"));
        let manifest = json!({
            "schema": 1,
            "kind": "nexus-isolated-test-startup",
            "identifier": identifier,
            "testRoot": self.root.to_string_lossy(),
            "appData": self.app_data.to_string_lossy(),
            "bin": self.bin.to_string_lossy(),
            "temp": self.temp.to_string_lossy(),
            "webview": self.webview.to_string_lossy(),
            "evidence": self.evidence.to_string_lossy(),
            "runId": self.run_id.as_str(),
            "pid": std::process::id(),
            "executable": executable.to_string_lossy(),
            "executableSha256": executable_hash,
            "compiledWithTestIsolation": cfg!(feature = "test-isolation"),
            "debugBuild": cfg!(debug_assertions),
            "startedAt": chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true),
            "environment": {
                "NEXUS_TEST_ROOT": std::env::var("NEXUS_TEST_ROOT").ok(),
                "APPDATA": std::env::var("APPDATA").ok(),
                "LOCALAPPDATA": std::env::var("LOCALAPPDATA").ok(),
                "TEMP": std::env::var("TEMP").ok(),
            }
        });
        let target = self.evidence.join(format!("startup-{}.json", self.run_id));
        let content = serde_json::to_vec_pretty(&manifest).map_err(|e| e.to_string())?;
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&target)
            .map_err(|e| format!("无法创建启动证据 {}：{e}", target.display()))?;
        file.write_all(&content).and_then(|_| file.sync_all())
            .map_err(|e| format!("无法写入启动证据：{e}"))?;
        Ok(())
    }
}

/// Configuration checks shared by startup and unit tests.
pub(crate) fn validate_test_config(config: &tauri::utils::config::Config) -> Result<(), String> {
    if config.identifier != TEST_IDENTIFIER {
        return Err(format!(
            "测试构建使用了错误的 Tauri 标识 {}，期望 {}。请使用 src-tauri/tauri.test.conf.json。",
            config.identifier, TEST_IDENTIFIER
        ));
    }
    if config.app.windows.iter().any(|window| window.create) {
        return Err("测试构建配置仍在启动时自动创建窗口；窗口必须由隔离启动代码创建，以设置 WebView 数据目录。".into());
    }
    Ok(())
}

fn required_test_root(value: Option<OsString>) -> Result<PathBuf, String> {
    value.map(PathBuf::from).ok_or_else(|| {
        "测试构建必须显式设置 NEXUS_TEST_ROOT；不会回退到正式应用数据目录。".to_string()
    })
}

/// Called from `run()` before Tauri creates any window. It checks the embedded
/// config first, then prepares the explicitly supplied test root.
#[cfg(feature = "test-isolation")]
pub(crate) fn initialize(config: &tauri::Config) -> Result<(), String> {
    validate_test_config(config)?;
    let raw = required_test_root(std::env::var_os("NEXUS_TEST_ROOT"))?;
    let root = prepare_at(&raw, &production_paths(), TEST_IDENTIFIER)?;
    TEST_ROOT
        .set(root)
        .map_err(|_| "测试隔离已经初始化，不能在同一进程中重复初始化".to_string())?;
    Ok(())
}

#[cfg(feature = "test-isolation")]
fn production_paths() -> Vec<PathBuf> {
    let mut paths = Vec::new();
    let mut configs = Vec::new();
    for key in ["APPDATA", "LOCALAPPDATA"] {
        if let Some(base) = std::env::var_os(key) {
            let app = PathBuf::from(base).join("app.nexus.local");
            paths.push(app.clone());
            configs.push(app.join("storage-location.json"));
            configs.push(app.join(".nexus-last-location.json"));
        }
    }
    if let Some(local) = std::env::var_os("LOCALAPPDATA") {
        let programs = PathBuf::from(local).join("Programs").join("Nexus");
        paths.push(programs.clone());
        configs.push(programs.join("storage-location.json"));
    }
    if let Some(formal) = std::env::var_os("NEXUS_FORMAL_APP_DIR") {
        let formal = PathBuf::from(formal);
        if let Some(parent) = formal.parent() {
            paths.push(parent.to_path_buf());
        }
        paths.push(formal.clone());
        configs.push(formal.join("storage-location.json"));
    }
    if let Some(formal_db) = std::env::var_os("NEXUS_FORMAL_DB_PATH") {
        let path = PathBuf::from(formal_db);
        if path.is_absolute() {
            paths.push(path.clone());
            if let Some(parent) = path.parent() {
                paths.push(parent.to_path_buf());
            }
        }
    }
    // Read production configs only to learn their referenced paths. The test
    // build must reject any test root that overlaps these paths; it never opens
    // the databases themselves here.
    for config in configs {
        let Ok(bytes) = std::fs::read(&config) else { continue };
        let Ok(value) = serde_json::from_slice::<Value>(&bytes) else { continue };
        for key in ["databasePath", "previousDatabase", "preRestoreBackup"] {
            let Some(raw) = value.get(key).and_then(Value::as_str) else { continue };
            let path = PathBuf::from(raw);
            if !path.is_absolute() {
                continue;
            }
            paths.push(path.clone());
            if let Some(parent) = path.parent() {
                paths.push(parent.to_path_buf());
            }
        }
    }
    paths
}

pub(crate) fn current() -> Option<&'static TestRoot> { TEST_ROOT.get() }

#[cfg(feature = "test-isolation")]
pub(crate) fn webview_data_dir() -> Result<PathBuf, String> {
    current()
        .map(|root| root.webview().to_path_buf())
        .ok_or_else(|| "测试隔离尚未初始化".to_string())
}

pub(crate) fn temp_dir() -> PathBuf {
    current()
        .map(|root| root.temp().to_path_buf())
        .unwrap_or_else(std::env::temp_dir)
}

pub(crate) fn app_data_dir(app: &tauri::AppHandle) -> Result<PathBuf, String> {
    if let Some(root) = current() {
        return Ok(root.app_data().to_path_buf());
    }
    use tauri::Manager;
    app.path().app_data_dir().map_err(|e| e.to_string())
}

pub(crate) fn exe_dir(app: &tauri::AppHandle) -> Result<PathBuf, String> {
    if let Some(root) = current() {
        return Ok(root.bin().to_path_buf());
    }
    let _ = app;
    let exe = std::env::current_exe().map_err(|e| format!("无法确定程序位置：{e}"))?;
    exe.parent()
        .map(Path::to_path_buf)
        .ok_or_else(|| "无法确定程序目录".to_string())
}

pub(crate) fn instance_mutex_name() -> String {
    match current() {
        Some(root) => {
            let mut digest = Sha256::new();
            digest.update(root.root().to_string_lossy().as_bytes());
            let hash = format!("{:x}", digest.finalize());
            format!("{TEST_MUTEX_PREFIX}{}", &hash[..16])
        }
        None => PRODUCTION_MUTEX.to_string(),
    }
}

pub(crate) fn dialog_start_dir() -> Option<PathBuf> {
    current().map(|root| root.root().to_path_buf())
}

pub(crate) fn confine_file(path: &Path, purpose: &str) -> Result<PathBuf, String> {
    match current() {
        Some(root) => root.check_file(path, purpose),
        None => Ok(path.to_path_buf()),
    }
}

pub(crate) fn confine_directory(path: &Path, purpose: &str) -> Result<PathBuf, String> {
    match current() {
        Some(root) => root.check_directory(path, purpose),
        None => Ok(path.to_path_buf()),
    }
}

pub(crate) fn confine_write_target(path: &Path, purpose: &str) -> Result<PathBuf, String> {
    match current() {
        Some(root) => root.check_write_target(path, purpose),
        None => Ok(path.to_path_buf()),
    }
}

pub(crate) fn ensure_dir_all(path: &Path, purpose: &str) -> Result<PathBuf, String> {
    match current() {
        Some(root) => root.ensure_dir_all(path, purpose),
        None => {
            fs::create_dir_all(path).map_err(|e| format!("无法创建目录 {}：{e}", path.display()))?;
            Ok(path.to_path_buf())
        }
    }
}

/// Read a configuration file through a handle whose final path is checked.
/// Production builds use the ordinary read path.
pub(crate) fn read_config(path: &Path, purpose: &str) -> Result<Vec<u8>, String> {
    match current() {
        Some(root) => root.read_file(path, purpose, MAX_CONFIG_BYTES),
        None => fs::read(path).map_err(|e| format!("无法读取 {}：{e}", path.display())),
    }
}

/// Validate an existing database file and hold it without delete sharing while
/// SQLite opens it. `create` is only used for the default, unconfigured
/// database location.
pub(crate) fn guard_database(
    path: &Path,
    create: bool,
    purpose: &str,
) -> Result<(PathBuf, Option<ConfinedFile>), String> {
    let Some(root) = current() else {
        return Ok((path.to_path_buf(), None));
    };
    if path.try_exists().map_err(|e| format!("无法检查数据库文件：{e}"))? {
        let entry = root.open_existing(path, purpose)?;
        if entry.is_dir {
            return Err(format!("数据库路径是目录：{}", path.display()));
        }
        let final_path = entry.final_path.clone();
        return Ok((final_path, Some(entry)));
    }
    if !create {
        return Err(format!("配置的数据库不存在：{}", path.display()));
    }
    let final_path = root.check_write_target(path, purpose)?;
    let parent = final_path.parent().ok_or("数据库路径没有父目录")?;
    root.ensure_dir_all(parent, purpose)?;
    let file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&final_path)
        .map_err(|e| format!("无法创建数据库文件 {}：{e}", final_path.display()))?;
    drop(file);
    let entry = root.open_existing(&final_path, purpose)?;
    let final_path = entry.final_path.clone();
    Ok((final_path, Some(entry)))
}

pub(crate) fn guard_write_target(
    path: &Path,
    purpose: &str,
) -> Result<(PathBuf, Option<WriteGuard>), String> {
    match current() {
        Some(root) => {
            let guard = root.guard_write_target(path, purpose)?;
            Ok((guard.path().to_path_buf(), Some(guard)))
        }
        None => Ok((path.to_path_buf(), None)),
    }
}

/// Open and validate an existing file in test mode. Production returns no
/// handle and leaves normal exclusive-open behavior to the caller.
pub(crate) fn open_existing_handle(
    path: &Path,
    purpose: &str,
) -> Result<Option<ConfinedFile>, String> {
    match current() {
        Some(root) => Ok(Some(root.open_existing(path, purpose)?)),
        None => Ok(None),
    }
}

#[cfg(feature = "test-isolation")]
#[tauri::command]
pub fn isolation_status() -> Value {
    match current() {
        Some(root) => json!({
            "enabled": true,
            "identifier": TEST_IDENTIFIER,
            "root": root.root().to_string_lossy(),
            "appData": root.app_data().to_string_lossy(),
            "bin": root.bin().to_string_lossy(),
            "temp": root.temp().to_string_lossy(),
            "webview": root.webview().to_string_lossy(),
            "evidence": root.evidence().to_string_lossy(),
            "runId": root.run_id(),
            "marker": root.marker_path().to_string_lossy(),
        }),
        None => json!({"enabled": false, "mode": "production"}),
    }
}

fn canonical_or_lexical(path: &Path) -> Result<PathBuf, String> {
    if let Ok(value) = fs::canonicalize(path) {
        return Ok(value);
    }
    let parent = path.parent().filter(|value| !value.as_os_str().is_empty());
    match parent {
        Some(parent) => {
            let parent = canonical_or_lexical(parent)?;
            Ok(parent.join(path.file_name().ok_or("路径没有文件名")?))
        }
        None => Ok(path.to_path_buf()),
    }
}

fn overlaps(a: &Path, b: &Path) -> bool {
    is_within(a, b) || is_within(b, a)
}

fn is_within(root: &Path, candidate: &Path) -> bool {
    let mut candidate_components = candidate.components();
    for root_component in root.components() {
        match candidate_components.next() {
            Some(candidate_component) if component_eq(root_component, candidate_component) => {}
            _ => return false,
        }
    }
    true
}

fn component_eq(a: Component<'_>, b: Component<'_>) -> bool {
    a.as_os_str()
        .to_string_lossy()
        .eq_ignore_ascii_case(&b.as_os_str().to_string_lossy())
}

fn same_path(a: &Path, b: &Path) -> bool {
    is_within(a, b) && is_within(b, a)
}

fn hash_file(path: &Path) -> Result<String, String> {
    let mut file = File::open(path).map_err(|e| e.to_string())?;
    let mut digest = Sha256::new();
    let mut buffer = [0u8; 65536];
    loop {
        let read = file.read(&mut buffer).map_err(|e| e.to_string())?;
        if read == 0 {
            break;
        }
        digest.update(&buffer[..read]);
    }
    Ok(format!("{:x}", digest.finalize()))
}

// ---------------------------------------------------------------------------
// Windows handle helpers
// ---------------------------------------------------------------------------

#[cfg(windows)]
fn wide(path: &OsStr) -> Vec<u16> {
    path.encode_wide().chain(std::iter::once(0)).collect()
}

#[cfg(windows)]
fn open_with_path(
    path: &Path,
    desired_access: u32,
    share: u32,
    disposition: u32,
    flags: u32,
) -> Result<File, String> {
    let wide_path = wide(path.as_os_str());
    let handle = unsafe {
        CreateFileW(
            wide_path.as_ptr(),
            desired_access,
            share,
            std::ptr::null(),
            disposition,
            flags | FILE_ATTRIBUTE_NORMAL,
            std::ptr::null_mut(),
        )
    };
    if handle == INVALID_HANDLE_VALUE || handle.is_null() {
        return Err(std::io::Error::last_os_error().to_string());
    }
    Ok(unsafe { File::from_raw_handle(handle as _) })
}

/// Open without following a final-component reparse point. The handle itself
/// is shared read/write but not delete, so the directory entry cannot be
/// renamed or replaced while the caller holds it.
#[cfg(windows)]
fn open_no_follow(path: &Path) -> Result<File, String> {
    open_with_path(
        path,
        GENERIC_READ,
        FILE_SHARE_READ | FILE_SHARE_WRITE,
        OPEN_EXISTING,
        FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT,
    )
}

#[cfg(windows)]
fn open_normal(path: &Path) -> Result<File, String> {
    open_with_path(
        path,
        GENERIC_READ,
        FILE_SHARE_READ | FILE_SHARE_WRITE,
        OPEN_EXISTING,
        FILE_FLAG_BACKUP_SEMANTICS,
    )
}

#[cfg(windows)]
fn open_without_delete(path: &Path) -> Result<File, String> {
    open_with_path(
        path,
        GENERIC_READ,
        FILE_SHARE_READ | FILE_SHARE_WRITE,
        OPEN_EXISTING,
        FILE_FLAG_BACKUP_SEMANTICS,
    )
}

#[cfg(windows)]
fn handle_info(file: &File) -> Result<BY_HANDLE_FILE_INFORMATION, String> {
    let mut info = BY_HANDLE_FILE_INFORMATION::default();
    let ok = unsafe { GetFileInformationByHandle(file.as_raw_handle() as HANDLE, &mut info) };
    if ok == 0 {
        return Err(std::io::Error::last_os_error().to_string());
    }
    Ok(info)
}

#[cfg(windows)]
fn attributes(file: &File) -> u32 {
    handle_info(file)
        .map(|info| info.dwFileAttributes)
        .unwrap_or(0)
}

#[cfg(windows)]
fn final_path(file: &File) -> Result<PathBuf, String> {
    let mut buffer = vec![0u16; 32768];
    let length = unsafe {
        GetFinalPathNameByHandleW(
            file.as_raw_handle() as HANDLE,
            buffer.as_mut_ptr(),
            buffer.len() as u32,
            VOLUME_NAME_DOS | FILE_NAME_NORMALIZED,
        )
    };
    if length == 0 {
        return Err(std::io::Error::last_os_error().to_string());
    }
    if length as usize >= buffer.len() {
        buffer.resize(length as usize + 1, 0);
        let length = unsafe {
            GetFinalPathNameByHandleW(
                file.as_raw_handle() as HANDLE,
                buffer.as_mut_ptr(),
                buffer.len() as u32,
                VOLUME_NAME_DOS | FILE_NAME_NORMALIZED,
            )
        };
        if length == 0 || length as usize >= buffer.len() {
            return Err("无法读取文件最终路径".into());
        }
    }
    let path = String::from_utf16(&buffer[..length as usize])
        .map_err(|_| "文件最终路径不是有效 UTF-16".to_string())?;
    Ok(PathBuf::from(path))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::process::Command;

    struct Fixture {
        parent: PathBuf,
        root: PathBuf,
    }

    impl Fixture {
        fn new() -> Self {
            let parent = std::env::temp_dir().join(format!(
                "nexus-isolation-test-{}",
                uuid::Uuid::new_v4()
            ));
            fs::create_dir_all(&parent).unwrap();
            let root = parent.join("run");
            Self { parent, root }
        }
    }

    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.parent);
        }
    }

    fn production_paths(parent: &Path) -> Vec<PathBuf> {
        vec![
            parent.join("production-app-data"),
            parent.join("local-app-data"),
        ]
    }

    fn prepared(fixture: &Fixture) -> TestRoot {
        prepare_at(&fixture.root, &production_paths(&fixture.parent), TEST_IDENTIFIER).unwrap()
    }

    #[test]
    fn prepares_layout_marker_and_evidence() {
        let fixture = Fixture::new();
        let root = prepared(&fixture);
        assert_eq!(root.root(), fs::canonicalize(&fixture.root).unwrap());
        for directory in [root.app_data(), root.bin(), root.temp(), root.webview(), root.evidence()] {
            assert!(directory.is_dir());
            assert!(is_within(root.root(), &fs::canonicalize(directory).unwrap()));
        }
        let marker: Value = serde_json::from_slice(
            &fs::read(root.root().join(ROOT_MARKER)).unwrap(),
        )
        .unwrap();
        assert_eq!(marker["schema"], json!(ROOT_SCHEMA));
        assert_eq!(marker["purpose"], json!(ROOT_PURPOSE));
        assert_eq!(marker["identifier"], json!(TEST_IDENTIFIER));
        let evidence = root.evidence().join(format!("startup-{}.json", root.run_id()));
        let manifest: Value = serde_json::from_slice(&fs::read(evidence).unwrap()).unwrap();
        assert_eq!(manifest["identifier"], json!(TEST_IDENTIFIER));
        assert_eq!(manifest["testRoot"], json!(root.root().to_string_lossy()));
        assert_eq!(manifest["compiledWithTestIsolation"], json!(cfg!(feature = "test-isolation")));
        assert!(root.evidence().join("audit.log").is_file());
        // A second preparation with the same root is allowed and reuses the marker.
        let again = prepare_at(&fixture.root, &production_paths(&fixture.parent), TEST_IDENTIFIER).unwrap();
        assert_eq!(again.root(), root.root());
    }

    #[test]
    fn refuses_nonempty_unmarked_root_without_modifying_it() {
        let fixture = Fixture::new();
        fs::create_dir_all(&fixture.root).unwrap();
        let existing = fixture.root.join("production-data.sqlite3");
        fs::write(&existing, b"do not touch").unwrap();
        let error = prepare_at(
            &fixture.root,
            &production_paths(&fixture.parent),
            TEST_IDENTIFIER,
        )
        .unwrap_err();
        assert!(error.contains("既没有隔离标记也不是空目录"));
        assert_eq!(fs::read(&existing).unwrap(), b"do not touch");
        assert!(!fixture.root.join(ROOT_MARKER).exists());
    }

    #[test]
    fn refuses_overlap_with_production_app_data() {
        let fixture = Fixture::new();
        let production = fixture.parent.join("production-app-data");
        fs::create_dir_all(&production).unwrap();
        let error = prepare_at(&production, &production_paths(&fixture.parent), TEST_IDENTIFIER)
            .unwrap_err();
        assert!(error.contains("与正式应用数据位置重叠"), "{error}");
        let child = production.join("child");
        let error = prepare_at(&child, &production_paths(&fixture.parent), TEST_IDENTIFIER)
            .unwrap_err();
        assert!(error.contains("与正式应用数据位置重叠"), "{error}");
    }

    #[test]
    fn refuses_invalid_or_foreign_marker() {
        let fixture = Fixture::new();
        fs::create_dir_all(&fixture.root).unwrap();
        fs::write(
            fixture.root.join(ROOT_MARKER),
            serde_json::to_vec(&json!({
                "schema": 99,
                "purpose": "something else",
                "identifier": TEST_IDENTIFIER,
                "root": fixture.root.to_string_lossy(),
            }))
            .unwrap(),
        )
        .unwrap();
        assert!(prepare_at(
            &fixture.root,
            &production_paths(&fixture.parent),
            TEST_IDENTIFIER
        )
        .is_err());
    }

    #[test]
    fn refuses_root_inside_existing_nexus_data_directory() {
        let fixture = Fixture::new();
        let production = fixture.parent.join("D-Nexus-data");
        fs::create_dir_all(&production).unwrap();
        fs::write(production.join("nexus.sqlite3"), b"production").unwrap();
        let child = production.join("run");
        let error = prepare_at(&child, &production_paths(&fixture.parent), TEST_IDENTIFIER)
            .unwrap_err();
        assert!(error.contains("已有 Nexus 数据目录内"), "{error}");
        assert!(!child.exists());
        assert_eq!(fs::read(production.join("nexus.sqlite3")).unwrap(), b"production");
    }

    #[test]
    #[ignore = "sets the process-global isolation root; run separately with --ignored"]
    fn global_policy_applies_to_database_config_and_export_paths() {
        let fixture = Fixture::new();
        let root = prepared(&fixture);
        TEST_ROOT.set(root).unwrap();
        TEST_ROOT.get().unwrap();

        let database = TEST_ROOT.get().unwrap().app_data().join("nexus.sqlite3");
        let (resolved, configured) = crate::database_location(
            TEST_ROOT.get().unwrap().app_data(),
            TEST_ROOT.get().unwrap().bin(),
        )
        .unwrap();
        assert_eq!(resolved, database);
        assert!(!configured);
        assert_eq!(
            crate::isolation::confine_write_target(&database, "default database").unwrap(),
            database
        );
        let connection = crate::open_database(&resolved, false).unwrap();
        connection.execute_batch("CREATE TABLE test(value TEXT)").unwrap();
        drop(connection);

        let outside_database = fixture.parent.join("outside.sqlite3");
        std::fs::write(&outside_database, b"outside").unwrap();
        let config = TEST_ROOT.get().unwrap().bin().join("storage-location.json");
        std::fs::write(
            &config,
            serde_json::to_vec(&json!({"databasePath": outside_database})).unwrap(),
        )
        .unwrap();
        let error = crate::database_location(
            TEST_ROOT.get().unwrap().app_data(),
            TEST_ROOT.get().unwrap().bin(),
        )
        .unwrap_err();
        assert!(error.contains("测试隔离拒绝访问"), "{error}");

        let outside_export = fixture.parent.join("outside.json");
        let error = crate::storage_move::atomic_export(&outside_export, "{}").unwrap_err();
        assert!(error.contains("测试隔离拒绝访问"), "{error}");

        let error = crate::snapshot::inspect(&outside_export).unwrap_err();
        assert!(error.contains("测试隔离拒绝访问"), "{error}");

        let outside_destination = fixture.parent.join("outside destination");
        std::fs::create_dir_all(&outside_destination).unwrap();
        let error = crate::storage_move::migrate_for_test(
            &database,
            &config,
            &outside_destination,
        )
        .unwrap_err();
        assert!(error.contains("测试隔离拒绝访问"), "{error}");

        let missing = TEST_ROOT.get().unwrap().app_data().join("missing-current.sqlite3");
        std::fs::write(
            &config,
            serde_json::to_vec(&json!({"databasePath": missing})).unwrap(),
        )
        .unwrap();
        let error = crate::snapshot::configured_source_for_test(
            &config,
            TEST_ROOT.get().unwrap().app_data(),
            false,
        )
        .unwrap_err();
        assert!(error.contains("missing-current.sqlite3"), "{error}");
        assert_eq!(
            crate::snapshot::configured_source_for_test(
                &config,
                TEST_ROOT.get().unwrap().app_data(),
                true,
            )
            .unwrap(),
            missing
        );

        let audit = std::fs::read_to_string(TEST_ROOT.get().unwrap().evidence().join("audit.log")).unwrap();
        assert!(audit.contains("decision=deny"), "{audit}");
        assert!(audit.contains("decision=allow"), "{audit}");
    }

    #[test]
    fn refuses_root_near_restore_artifacts_without_primary_database() {
        let fixture = Fixture::new();
        let production = fixture.parent.join("only-restored");
        fs::create_dir_all(&production).unwrap();
        fs::write(production.join("nexus-restored-deadbeef.sqlite3"), b"production").unwrap();
        let child = production.join("run");
        let error = prepare_at(&child, &production_paths(&fixture.parent), TEST_IDENTIFIER)
            .unwrap_err();
        assert!(error.contains("已有 Nexus 数据目录内"), "{error}");
        assert!(!child.exists());
    }

    #[test]
    fn confines_existing_paths_and_rejects_outside() {
        let fixture = Fixture::new();
        let root = prepared(&fixture);
        let inside = root.app_data().join("inside.sqlite3");
        fs::write(&inside, b"inside").unwrap();
        assert_eq!(
            root.check_file(&inside, "test inside").unwrap(),
            fs::canonicalize(&inside).unwrap()
        );
        let outside = fixture.parent.join("outside.sqlite3");
        fs::write(&outside, b"outside").unwrap();
        assert!(root.check_file(&outside, "test outside").is_err());
        let escape = root.app_data().join("..").join("..").join("outside.sqlite3");
        assert!(root.check_file(&escape, "test dotdot").is_err());
        assert!(root.check_file(&root.app_data().join("missing.sqlite3"), "missing").is_err());
    }

    #[test]
    fn rejects_hard_links_and_reparse_escapes() {
        let fixture = Fixture::new();
        let root = prepared(&fixture);
        let outside_file = fixture.parent.join("outside-secret.txt");
        fs::write(&outside_file, b"secret").unwrap();
        let hard_link = root.app_data().join("hard-link.txt");
        fs::hard_link(&outside_file, &hard_link).unwrap();
        let error = root.check_file(&hard_link, "hard link").unwrap_err();
        assert!(error.contains("硬链接") || error.contains("hard links"), "{error}");
        fs::remove_file(&hard_link).unwrap();

        let outside_dir = fixture.parent.join("outside-dir");
        fs::create_dir_all(&outside_dir).unwrap();
        fs::write(outside_dir.join("secret.txt"), b"secret").unwrap();
        let junction = root.app_data().join("escape");
        let status = Command::new("cmd")
            .args(["/C", "mklink", "/J", junction.to_str().unwrap(), outside_dir.to_str().unwrap()])
            .status();
        if let Ok(status) = status {
            if status.success() {
                assert!(root.check_file(&junction.join("secret.txt"), "junction escape").is_err());
                assert!(root
                    .check_write_target(&junction.join("new.txt"), "junction write escape")
                    .is_err());
                let _ = fs::remove_dir(&junction);
            }
        }
    }

    #[test]
    fn validates_new_paths_through_nearest_ancestor() {
        let fixture = Fixture::new();
        let root = prepared(&fixture);
        let target = root.app_data().join("new").join("backup.nexus");
        let resolved = root.check_write_target(&target, "new nested").unwrap();
        assert_eq!(resolved, fs::canonicalize(root.app_data()).unwrap().join("new").join("backup.nexus"));
        let created = root.ensure_dir_all(&root.app_data().join("new"), "create nested").unwrap();
        assert!(created.is_dir());
        let outside = fixture.parent.join("outside-dir").join("file.txt");
        assert!(root.check_write_target(&outside, "outside new").is_err());
        let inside_dotdot = root
            .check_write_target(&root.app_data().join("..").join("inside.txt"), "dotdot inside")
            .unwrap();
        assert_eq!(inside_dotdot, root.root().join("inside.txt"));
        let outside_dotdot = root
            .app_data()
            .join("..")
            .join("..")
            .join("outside-dir")
            .join("escape.txt");
        assert!(root.check_write_target(&outside_dotdot, "dotdot outside").is_err());
    }

    #[test]
    fn guard_prevents_rename_until_dropped() {
        let fixture = Fixture::new();
        let root = prepared(&fixture);
        let target = root.app_data().join("guarded.sqlite3");
        fs::write(&target, b"guarded").unwrap();
        let guard = root.open_existing(&target, "guard").unwrap();
        let moved = root.app_data().join("moved.sqlite3");
        assert!(fs::rename(&target, &moved).is_err());
        drop(guard);
        fs::rename(&target, &moved).unwrap();
        assert!(moved.is_file());
    }

    #[test]
    fn read_file_enforces_size_and_handle_identity() {
        let fixture = Fixture::new();
        let root = prepared(&fixture);
        let config = root.bin().join("storage-location.json");
        fs::write(&config, br#"{"databasePath":"C:\\test\\nexus.sqlite3"}"#).unwrap();
        assert_eq!(
            root.read_file(&config, "config", MAX_CONFIG_BYTES).unwrap(),
            fs::read(&config).unwrap()
        );
        let large = root.bin().join("large.json");
        fs::write(&large, vec![b'x'; (MAX_CONFIG_BYTES + 1) as usize]).unwrap();
        assert!(root.read_file(&large, "large config", MAX_CONFIG_BYTES).is_err());
        let outside = fixture.parent.join("outside.json");
        fs::write(&outside, b"{}").unwrap();
        assert!(root.read_file(&outside, "outside config", MAX_CONFIG_BYTES).is_err());
    }

    #[test]
    fn mutex_name_is_independent_and_stable_for_root() {
        let fixture = Fixture::new();
        let root = prepared(&fixture);
        let mut digest = Sha256::new();
        digest.update(root.root().to_string_lossy().as_bytes());
        let expected = format!("{TEST_MUTEX_PREFIX}{}", &format!("{:x}", digest.finalize())[..16]);
        assert_eq!(instance_mutex_name_for_test(root.root()), expected);
        assert_ne!(expected, PRODUCTION_MUTEX);
    }

    fn instance_mutex_name_for_test(root: &Path) -> String {
        let mut digest = Sha256::new();
        digest.update(root.to_string_lossy().as_bytes());
        format!("{TEST_MUTEX_PREFIX}{}", &format!("{:x}", digest.finalize())[..16])
    }

    #[test]
    #[ignore = "sets the process-global isolation root and environment; run separately with --ignored"]
    #[cfg(feature = "test-isolation")]
    fn startup_initialization_is_fail_closed_and_uses_the_explicit_root() {
        let fixture = Fixture::new();
        let config: tauri::utils::config::Config =
            serde_json::from_str(include_str!("../tauri.test.conf.json")).unwrap();
        std::env::remove_var("NEXUS_TEST_ROOT");
        let error = initialize(&config).unwrap_err();
        assert!(error.contains("NEXUS_TEST_ROOT"), "{error}");
        assert!(current().is_none());
        std::env::set_var("NEXUS_TEST_ROOT", &fixture.root);
        initialize(&config).unwrap();
        let root = current().unwrap();
        assert_eq!(root.root(), fs::canonicalize(&fixture.root).unwrap());
        assert!(root.app_data().starts_with(root.root()));
        assert!(root.webview().starts_with(root.root()));
        assert_eq!(instance_mutex_name(), instance_mutex_name_for_test(root.root()));
        let startup = root.evidence().join(format!("startup-{}.json", root.run_id()));
        let manifest: Value = serde_json::from_slice(&fs::read(startup).unwrap()).unwrap();
        assert_eq!(manifest["identifier"], json!(TEST_IDENTIFIER));
        assert_eq!(manifest["compiledWithTestIsolation"], json!(true));
    }

    #[test]
    fn test_config_is_separate_and_does_not_autocreate_window() {
        let production: Value = serde_json::from_str(include_str!("../tauri.conf.json")).unwrap();
        let test: Value = serde_json::from_str(include_str!("../tauri.test.conf.json")).unwrap();
        assert_eq!(production["identifier"], json!("app.nexus.local"));
        assert_eq!(test["identifier"], json!(TEST_IDENTIFIER));
        assert_ne!(production["identifier"], test["identifier"]);
        let windows = test["app"]["windows"].as_array().unwrap();
        assert!(windows.iter().all(|window| window["create"] == json!(false)));
        assert_eq!(test["bundle"]["active"], json!(false));
    }

    #[test]
    fn test_build_validation_rejects_production_config_and_missing_root() {
        let production: tauri::utils::config::Config =
            serde_json::from_str(include_str!("../tauri.conf.json")).unwrap();
        assert!(validate_test_config(&production).is_err());
        let mut test: tauri::utils::config::Config =
            serde_json::from_str(include_str!("../tauri.test.conf.json")).unwrap();
        assert!(validate_test_config(&test).is_ok());
        test.app.windows[0].create = true;
        let error = validate_test_config(&test).unwrap_err();
        assert!(error.contains("自动创建窗口"), "{error}");
        let error = required_test_root(None).unwrap_err();
        assert!(error.contains("NEXUS_TEST_ROOT"), "{error}");
        assert_eq!(
            required_test_root(Some(OsString::from(r"C:\NexusTest"))).unwrap(),
            PathBuf::from(r"C:\NexusTest")
        );
    }

    #[test]
    fn is_within_uses_components_not_string_prefixes() {
        let root = Path::new(r"\\?\C:\NexusTest");
        assert!(is_within(root, Path::new(r"\\?\C:\NexusTest")));
        assert!(is_within(root, Path::new(r"\\?\C:\NexusTest\app-data")));
        assert!(is_within(root, Path::new(r"\\?\c:\nexustest\APP-DATA")));
        assert!(!is_within(root, Path::new(r"\\?\C:\NexusTest2")));
        assert!(!is_within(root, Path::new(r"\\?\C:\NexusTest2\app-data")));
        assert!(!is_within(root, Path::new(r"\\?\C:\Other\NexusTest")));
    }
}
