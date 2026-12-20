//! Completed archives are independent from the pending recovery journal.
//! Only a locally sealed archive or an open portable delivery can authorize repair.
use super::{
    browse,
    planner::{self, BuiltIngestPlan},
    recovery::Store,
};
use crate::core::{
    db::DbState,
    paths::{
        directory_id, ensure_destination_parent, file_blake3_hex_checked,
        persist_named_temp_noclobber, DirectoryId,
    },
};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, HashMap},
    fs,
    io::{Read, Write},
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering},
};
type Result<T> = std::result::Result<T, String>;
fn err(e: impl std::fmt::Display) -> String {
    format!("副本核對：{e}")
}
const LIMIT: u64 = 256 * 1024 * 1024;

#[derive(Clone, Serialize, Deserialize)]
struct Source {
    root: PathBuf,
    relative: String,
}
#[derive(Clone, Serialize, Deserialize)]
struct Entry {
    target: String,
    digest: String,
    size: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    source: Option<Source>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    other: Option<String>,
}
#[derive(Clone, Serialize, Deserialize)]
struct Target {
    role: String,
    root: PathBuf,
    identity: Option<DirectoryId>,
    files: Vec<Entry>,
}
#[derive(Serialize, Deserialize)]
pub struct Archive {
    version: u8,
    id: String,
    created: u64,
    excluded: usize,
    verification: String,
    targets: Vec<Target>,
    #[serde(default)]
    sources: Vec<PathBuf>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    selection: Option<Selection>,
}
#[derive(Serialize, Deserialize)]
struct Selection {
    source_ids: Vec<(String, DirectoryId)>,
    excluded_keys: Vec<String>,
    date_filter: Option<super::types::IngestDateFilter>,
    videos: bool,
    sidecars: bool,
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Record {
    id: String,
    created: u64,
    excluded: usize,
    verification: String,
    primary: String,
    secondary: Option<String>,
    count: usize,
    error: Option<String>,
}

fn relative(root: &Path, path: &Path) -> Result<String> {
    Ok(path
        .strip_prefix(root)
        .map_err(err)?
        .to_str()
        .ok_or("非 Unicode 檔名")?
        .replace('\\', "/"))
}
impl Archive {
    pub(super) fn capture(
        id: &str,
        created: u64,
        roots: &[DirectoryId],
        p: &BuiltIngestPlan,
    ) -> Result<Self> {
        let mut targets = vec![];
        let mut cards = HashMap::new();
        for (path, digest) in &p.proofs {
            for (source_id, (_, root, _)) in &p.source_paths {
                if path.starts_with(root) {
                    let rel = relative(root, path)?;
                    let size = p
                        .inventory
                        .get(source_id)
                        .and_then(|m| m.get(&rel))
                        .map_or(0, |v| v.0);
                    cards.insert(
                        digest,
                        (
                            Source {
                                root: root.clone(),
                                relative: rel,
                            },
                            size,
                        ),
                    );
                }
            }
        }
        for item in &p.items {
            let (_, root, _) = p.source_paths.get(&item.source_id).ok_or("缺少原始來源")?;
            cards.insert(
                &item.fingerprint,
                (
                    Source {
                        root: root.clone(),
                        relative: item.source_relative.clone(),
                    },
                    item.size,
                ),
            );
        }
        for (index, root) in std::iter::once(&p.primary_root)
            .chain(p.secondary_root.iter())
            .enumerate()
        {
            let mut files = BTreeMap::new();
            for item in &p.items {
                if if index == 0 {
                    item.need_primary
                } else {
                    item.need_secondary
                } {
                    files.insert(
                        item.target_relative.clone(),
                        Entry {
                            target: item.target_relative.clone(),
                            digest: item.fingerprint.clone(),
                            size: item.size,
                            source: Some(Source {
                                root: p.source_paths[&item.source_id].1.clone(),
                                relative: item.source_relative.clone(),
                            }),
                            other: None,
                        },
                    );
                }
            }
            for (path, digest) in &p.proofs {
                if !path.starts_with(root) {
                    continue;
                }
                let name = relative(root, path)?;
                let src = cards.get(digest);
                files.entry(name.clone()).or_insert(Entry {
                    target: name,
                    digest: digest.clone(),
                    size: src.map_or(0, |v| v.1),
                    source: src.map(|v| v.0.clone()),
                    other: None,
                });
            }
            targets.push(Target {
                role: if index == 0 { "primary" } else { "secondary" }.into(),
                root: root.clone(),
                identity: roots.get(p.request.sources.len() + index).cloned(),
                files: files.into_values().collect(),
            });
        }
        if let [a, b] = targets.as_mut_slice() {
            fn pair(a: &mut Target, b: &Target) {
                let other: HashMap<_, _> = b.files.iter().map(|e| (&e.digest, &e.target)).collect();
                for f in &mut a.files {
                    f.other = other.get(&f.digest).map(|p| (*p).clone());
                }
            }
            pair(a, b);
            pair(b, a);
        }
        Ok(Self {
            version: 1,
            id: id.to_string(),
            created,
            excluded: p.summary.unselected_by_source.values().sum(),
            verification: if p.request.verify_mode == super::types::IngestVerifyMode::ReadBack {
                "readBack"
            } else {
                "sourceOnly"
            }
            .into(),
            targets,
            selection: Some(Selection {
                source_ids: p
                    .request
                    .sources
                    .iter()
                    .zip(roots)
                    .map(|(source, identity)| (source.id.clone(), identity.clone()))
                    .collect(),
                excluded_keys: p.request.excluded_keys.clone(),
                date_filter: p.request.date_filter.clone(),
                videos: p.request.include_videos,
                sidecars: p.request.include_sidecars,
            }),
            sources: p
                .request
                .sources
                .iter()
                .map(|s| PathBuf::from(&s.path))
                .collect(),
        })
    }
    fn summary(&self) -> Record {
        Record {
            id: self.id.clone(),
            created: self.created,
            excluded: self.excluded,
            verification: self.verification.clone(),
            primary: self.targets[0].root.to_string_lossy().into_owned(),
            secondary: self
                .targets
                .get(1)
                .map(|t| t.root.to_string_lossy().into_owned()),
            count: self.targets.iter().map(|t| t.files.len()).sum(),
            error: None,
        }
    }
    pub(super) fn persist(&self, path: &Path) -> Result<()> {
        let bytes = serde_json::to_vec(self).map_err(err)?;
        if bytes.len() as u64 > LIMIT {
            return Err("核對清單過大".into());
        }
        let mut tmp = tempfile::NamedTempFile::new_in(path.parent().ok_or("請選擇輸出資料夾")?)
            .map_err(err)?;
        tmp.write_all(blake3::hash(&bytes).to_hex().as_bytes())
            .and_then(|_| tmp.write_all(b"\n"))
            .and_then(|_| tmp.write_all(&bytes))
            .and_then(|_| tmp.as_file().sync_all())
            .map_err(err)?;
        persist_named_temp_noclobber(tmp, path).map_err(err)?;
        #[cfg(unix)]
        fs::File::open(path.parent().ok_or("無效路徑")?)
            .and_then(|f| f.sync_all())
            .map_err(err)?;
        Ok(())
    }
    fn read(path: &Path) -> Result<Self> {
        if !path
            .symlink_metadata()
            .is_ok_and(|m| m.file_type().is_file() && m.len() <= LIMIT + 65)
        {
            return Err("清單不存在、過大或為連結".into());
        }
        let mut raw = Vec::new();
        fs::File::open(path)
            .map_err(err)?
            .take(LIMIT + 66)
            .read_to_end(&mut raw)
            .map_err(err)?;
        if raw.len() <= 65
            || raw[64] != b'\n'
            || raw.len() as u64 > LIMIT + 65
            || raw[..64] != *blake3::hash(&raw[65..]).to_hex().as_bytes()
        {
            return Err("核對清單損壞".into());
        }
        let a: Self = serde_json::from_slice(&raw[65..]).map_err(err)?;
        if a.version != 1
            || a.targets.is_empty()
            || a.targets.len() > 2
            || a.targets
                .iter()
                .enumerate()
                .any(|(i, t)| t.role != ["primary", "secondary"][i])
        {
            return Err("不支援此核對清單版本或目的地".into());
        }
        for t in &a.targets {
            for e in &t.files {
                if e.digest.len() != 64
                    || !e.digest.bytes().all(|c| c.is_ascii_hexdigit())
                    || e.target.split('/').any(|s| {
                        s.is_empty() || matches!(s, "." | "..") || s.contains(['\\', ':', '\0'])
                    })
                {
                    return Err("清單包含無效項目".into());
                }
            }
        }
        Ok(a)
    }
    fn delivery(db: &DbState, root: &Path, id: &str) -> Result<Self> {
        db.with_manifest(root, |c, _| {
            let (destination, created): (String, i64) = c.query_row(
                "SELECT destination,started FROM delivery_batches
                 WHERE id=?1 AND kind='copy' AND state='done'",[id], |r| Ok((r.get(0)?,r.get(1)?))
            ).map_err(|_|"找不到已完成的精選批次，證據不足")?;
            let mut q=c.prepare(
                "SELECT i.target,i.digest,p.relative_path,COALESCE(l.size,0),i.state
                 FROM delivery_items i LEFT JOIN portable_photos p ON i.photo_id=p.photo_id AND i.digest=p.digest
                 LEFT JOIN library_photos l ON p.relative_path=l.relative_path WHERE i.batch=?1 ORDER BY i.seq"
            ).map_err(err)?;
            let mut rows=q.query([id]).map_err(err)?;
            let mut files=vec![];
            while let Some(r)=rows.next().map_err(err)?{
                let entry=Entry{
                    target:r.get(0).map_err(|_|"批次缺少輸出名稱，證據不足")?,
                    digest:r.get(1).map_err(err)?,
                    source:r.get::<_,Option<String>>(2).map_err(err)?.map(|relative|Source{root:root.to_owned(),relative}),
                    size:r.get::<_,i64>(3).map_err(err)?.try_into().map_err(err)?,
                    other:None
                };
                if r.get::<_,String>(4).map_err(err)?!="done" || entry.digest.len()!=64 {
                    return Err("批次未完成或缺少摘要，證據不足".into())
                }
                crate::core::paths::validate_relative_path(&entry.target)?;
                files.push(entry);
            }
            if files.is_empty(){return Err("此批次無可核對清單，證據不足".into())}
            Ok(Self{id:id.into(),version:1,created:created as u64,excluded:0,verification:"delivery".into(),
                targets:vec![Target{root:destination.into(),role:"primary".into(),files,identity:None}],
                sources:vec![root.to_owned()],selection:None})
        })
    }
}

impl Store {
    pub fn records(&self) -> Result<Vec<Record>> {
        let mut list = Vec::new();
        for entry in fs::read_dir(&self.dir).map_err(err)? {
            let path = entry.map_err(err)?.path();
            if path.extension().is_none_or(|ext| ext != "completed") {
                continue;
            }
            let Some(id) = path.file_stem().and_then(|v| v.to_str()) else {
                continue;
            };
            list.push(match self.archive(id) {
                Ok(a) => a.summary(),
                Err(e) => Record {
                    id: id.into(),
                    created: 0,
                    excluded: 0,
                    verification: "unknown".into(),
                    primary: String::new(),
                    secondary: None,
                    count: 0,
                    error: Some(e),
                },
            });
        }
        list.sort_by_key(|a| std::cmp::Reverse(a.created));
        Ok(list)
    }
    pub(super) fn archive(&self, id: &str) -> Result<Archive> {
        let a = Archive::read(&self.file(id)?.with_extension("completed"))?;
        if a.id != id {
            return Err("批次身分不符".into());
        }
        Ok(a)
    }
    pub fn export_checklist(&self, id: &str, destination: &Path) -> Result<()> {
        if !destination.is_absolute() || destination.extension().is_none_or(|v| v != "cadris-check")
        {
            return Err("請使用 .cadris-check 副檔名".into());
        }
        let mut a = self.archive(id)?;
        a.sources.clear();
        a.selection = None;
        for t in &mut a.targets {
            t.root.clear();
            t.identity = None;
            for e in &mut t.files {
                e.source = None;
                e.other = None;
            }
        }
        a.persist(destination)
    }
}

#[derive(Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Check {
    pub id: String,
    pub role: String,
    pub primary: String,
    pub secondary: String,
    pub source: String,
    pub new_copy: bool,
    pub imported: Option<String>,
    pub library: Option<String>,
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Audit {
    pub token: String,
    pub rows: Vec<Row>,
    pub bytes: u64,
    pub required: u64,
    pub verified: usize,
    pub missing: usize,
    pub conflicts: usize,
    pub unreadable: usize,
    pub unchecked: usize,
    pub repairable: usize,
    pub repaired: usize,
    pub cancelled: bool,
    pub warnings: Vec<String>,
    pub checked_at: u64,
    pub excluded: usize,
}
#[derive(Serialize)]
pub struct Row {
    role: String,
    path: String,
    size: u64,
    status: &'static str,
    problem: String,
    from: Option<String>,
}
struct Work {
    row: usize,
    src: PathBuf,
    source_root: PathBuf,
    src_id: DirectoryId,
    root: PathBuf,
    dest_id: DirectoryId,
    entry: Entry,
}
#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct Progress {
    processed: usize,
    total: usize,
    bytes: u64,
    total_bytes: u64,
}
fn cancelled(flag: &AtomicBool) -> Result<()> {
    if flag.load(Ordering::Acquire) {
        Err("已取消復查".into())
    } else {
        Ok(())
    }
}
fn root_path(path: &Path) -> Result<PathBuf> {
    browse::resolve(path, "")?.ok_or_else(|| "請重新連接磁碟".into())
}
fn overlap(a: &Path, b: &Path) -> bool {
    a.starts_with(b) || b.starts_with(a)
}
fn choose(t: &Target, req: &Check) -> PathBuf {
    let override_path = if t.role == "primary" {
        &req.primary
    } else {
        &req.secondary
    };
    if override_path.is_empty() {
        t.root.clone()
    } else {
        PathBuf::from(override_path)
    }
}
fn hash(path: &Path, cancel: &AtomicBool) -> Result<String> {
    file_blake3_hex_checked(path, || cancelled(cancel))
}
fn donor(
    a: &Archive,
    t: &Target,
    entry: &Entry,
    req: &Check,
    dest: &Path,
    cancel: &AtomicBool,
) -> Result<(PathBuf, PathBuf, DirectoryId)> {
    let (root, rel) = match req.source.as_str() {
        "replica" => {
            let other = a
                .targets
                .iter()
                .find(|v| v.role != t.role)
                .ok_or("沒有另一份副本")?;
            (
                root_path(&choose(other, req))?,
                entry.other.as_deref().ok_or("缺少對應副本路徑")?,
            )
        }
        "original" => {
            let source = entry.source.as_ref().ok_or("原始來源無法核對")?;
            (root_path(&source.root)?, source.relative.as_str())
        }
        _ => return Err("尚未指定補傳來源".into()),
    };
    if overlap(&root, dest) {
        return Err("來源與目的地不能重疊".into());
    }
    let identity = directory_id(&root)?;
    let path = browse::resolve(&root, rel)?.ok_or("來源已離線或缺少檔案")?;
    if !path.is_file() || hash(&path, cancel)? != entry.digest {
        return Err("補傳來源摘要不符".into());
    }
    Ok((path, root, identity))
}
fn publish(work: &Work, cancel: &AtomicBool) -> Result<()> {
    let current = || -> Result<()> {
        cancelled(cancel)?;
        if directory_id(&work.root)? != work.dest_id
            || directory_id(&work.source_root)? != work.src_id
        {
            return Err("磁碟已更換".into());
        }
        if browse::resolve(&work.root, &work.entry.target)?.is_some() {
            return Err("預覽後出現同名檔案，已保留".into());
        }
        Ok(())
    };
    current()?;
    let rel = Path::new(&work.entry.target);
    let parent = ensure_destination_parent(&work.root, rel.parent().ok_or("無效目標")?)?;
    let dest = parent.join(rel.file_name().ok_or("無效目標")?);
    let mut input = fs::File::open(&work.src).map_err(err)?;
    let mut tmp = tempfile::NamedTempFile::new_in(&parent).map_err(err)?;
    let mut buf = vec![0; 1024 * 1024];
    loop {
        cancelled(cancel)?;
        let n = input.read(&mut buf).map_err(err)?;
        if n == 0 {
            break;
        }
        tmp.write_all(&buf[..n]).map_err(err)?;
    }
    if let Ok(time) = input.metadata().and_then(|m| m.modified()) {
        tmp.as_file().set_modified(time).map_err(err)?;
    }
    tmp.as_file().sync_all().map_err(err)?;
    if hash(tmp.path(), cancel)? != work.entry.digest {
        return Err("來源或暫存檔已變動".into());
    }
    current()?;
    persist_named_temp_noclobber(tmp, &dest).map_err(err)?;
    if hash(&dest, cancel)? != work.entry.digest || directory_id(&work.root)? != work.dest_id {
        return Err("補傳後驗證失敗，保留來源與目標".into());
    }
    Ok(())
}
fn resolve_archive(store: &Store, db: Option<&DbState>, req: &Check) -> Result<Archive> {
    if let Some(path) = &req.imported {
        if req.library.is_some() || req.new_copy || !req.source.is_empty() {
            return Err("外部清單僅供唯讀復查".into());
        }
        let mut a = Archive::read(Path::new(path))?;
        for t in &mut a.targets {
            t.root.clear();
            t.identity = None;
        }
        a.sources.clear();
        a.selection = None;
        return Ok(a);
    }
    if let Some(root) = &req.library {
        return Archive::delivery(db.ok_or("請開啟圖庫")?, Path::new(root), &req.id);
    }
    store.archive(&req.id)
}

pub fn audit(
    store: &Store,
    db: Option<&DbState>,
    req: &Check,
    confirm: Option<&str>,
    cancel: &AtomicBool,
    mut progress: impl FnMut(Progress),
) -> Result<Audit> {
    if !matches!(req.source.as_str(), "" | "original" | "replica")
        || req.new_copy
            && (req.source.is_empty()
                || (if req.role == "primary" {
                    &req.primary
                } else {
                    &req.secondary
                })
                .is_empty())
    {
        return Err("請指定補傳來源並重選空白目的地".into());
    }
    let a = resolve_archive(store, db, req)?;
    let readonly = req.imported.is_some();
    let chosen: Vec<_> = a
        .targets
        .iter()
        .filter(|t| req.role == "both" || req.role == t.role)
        .collect();
    if chosen.is_empty() || req.new_copy && chosen.len() != 1 {
        return Err("請選擇要核對的目的地".into());
    }
    let mut result = Audit {
        token: String::new(),
        rows: vec![],
        bytes: 0,
        required: 0,
        verified: 0,
        missing: 0,
        conflicts: 0,
        unreadable: 0,
        unchecked: 0,
        repairable: 0,
        repaired: 0,
        cancelled: false,
        warnings: vec![],
        checked_at: 0,
        excluded: a.excluded,
    };
    let mut jobs = Vec::new();
    let mut token = blake3::Hasher::new();
    token.update(&serde_json::to_vec(&(&req, &a)).map_err(err)?);
    let mut tick = Progress {
        processed: 0,
        total: chosen.iter().map(|t| t.files.len()).sum(),
        bytes: 0,
        total_bytes: chosen
            .iter()
            .flat_map(|t| &t.files)
            .fold(0u64, |sum, f| sum.saturating_add(f.size)),
    };
    progress(tick.clone());
    let mut last = std::time::Instant::now();
    let mut free_by_volume = HashMap::<u64, (u64, u64)>::new();
    for t in chosen {
        let path = choose(t, req);
        let label = if t.role == "primary" {
            "主碟"
        } else {
            "副碟"
        };
        let location = root_path(&path).and_then(|root| Ok((directory_id(&root)?, root)));
        let start = result.rows.len();
        let Some((identity, root)) = location.ok() else {
            result
                .warnings
                .push(format!("{label} 未連線或位置無效，未檢查"));
            for item in &t.files {
                result.rows.push(Row {
                    role: t.role.clone(),
                    path: item.target.clone(),
                    size: item.size,
                    status: "unchecked",
                    problem: String::new(),
                    from: None,
                });
            }
            continue;
        };
        token.update(&serde_json::to_vec(&identity).map_err(err)?);
        if a.sources
            .iter()
            .any(|p| overlap(&root, p) || root_path(p).is_ok_and(|r| overlap(&r, &root)))
        {
            return Err("目的地與來源範圍重疊".into());
        }
        for other in a.targets.iter().filter(|v| v.role != t.role) {
            if root_path(&choose(other, req)).is_ok_and(|r| overlap(&r, &root))
                || other.identity.as_ref() == Some(&identity)
            {
                return Err("主副碟位置重疊或角色對調".into());
            }
        }
        if req.new_copy
            && (root_path(&t.root).is_ok_and(|r| overlap(&root, &r))
                || fs::read_dir(&root).map_err(err)?.next().is_some()
                || t.identity.as_ref() == Some(&identity))
        {
            return Err("建立新副本需要另外選擇空白資料夾".into());
        }
        let mut matched = 0;
        let first_job = jobs.len();
        for item in &t.files {
            let mut row = Row {
                role: t.role.clone(),
                path: item.target.clone(),
                size: item.size,
                status: "unchecked",
                problem: String::new(),
                from: None,
            };
            if cancelled(cancel).is_ok() {
                let check = browse::resolve(&root, &item.target).and_then(|file| match file {
                    Some(f) if f.is_file() => {
                        let digest = hash(&f, cancel)?;
                        token.update(digest.as_bytes());
                        row.size = f.metadata().map_err(err)?.len();
                        tick.bytes = tick.bytes.saturating_add(row.size);
                        Ok(if digest == item.digest {
                            "verified"
                        } else {
                            "conflict"
                        })
                    }
                    Some(_) => Ok("conflict"),
                    None => Ok("missing"),
                });
                match check {
                    Ok("verified") => {
                        row.status = "verified";
                        matched += 1;
                    }
                    Ok("missing") => {
                        row.status = "missing";
                        if !readonly && !req.source.is_empty() {
                            match donor(&a, t, item, req, &root, cancel) {
                                Ok((src, source_root, src_id)) => {
                                    token.update(&serde_json::to_vec(&src_id).map_err(err)?);
                                    row.size = src.metadata().map_err(err)?.len();
                                    row.from = Some(src.to_string_lossy().into_owned());
                                    jobs.push(Work {
                                        row: result.rows.len(),
                                        src,
                                        source_root,
                                        src_id,
                                        root: root.clone(),
                                        dest_id: identity.clone(),
                                        entry: Entry {
                                            size: row.size,
                                            ..item.clone()
                                        },
                                    });
                                }
                                Err(e) => row.problem = e,
                            }
                        }
                    }
                    Ok(_) => {
                        row.status = "conflict";
                        row.problem = "內容不同，保留現有檔案".into();
                    }
                    Err(e) if !cancel.load(Ordering::Acquire) => {
                        row.status = "unreadable";
                        row.problem = e;
                    }
                    Err(_) => {}
                }
                tick.processed += 1;
                if last.elapsed().as_millis() > 100 {
                    progress(tick.clone());
                    last = std::time::Instant::now();
                }
            }
            result.rows.push(row);
        }
        let lost = directory_id(&root).as_ref() != Ok(&identity);
        if lost
            || (!req.new_copy
                && t.identity.as_ref() != Some(&identity)
                && (matched == 0
                    || (t.identity.is_some()
                        && if t.role == "primary" {
                            req.primary.is_empty()
                        } else {
                            req.secondary.is_empty()
                        }))
                && jobs.len() > first_job)
        {
            jobs.truncate(first_job);
            for row in &mut result.rows[start..] {
                row.from = None;
                if lost {
                    row.status = "unchecked";
                }
            }
            result.warnings.push(format!(
                "{label} 無法核對原目的地，請重新連接，或指定其他空白資料夾建立新副本"
            ));
        }
        if jobs.len() > first_job {
            let free = fs2::available_space(&root).map_err(err)?;
            let space = free_by_volume.entry(identity.volume).or_insert((free, 0));
            space.0 = space.0.min(free);
            for work in &jobs[first_job..] {
                space.1 = space
                    .1
                    .checked_add(work.entry.size)
                    .ok_or("容量計算超過上限")?;
            }
        }
    }
    progress(tick);
    result.cancelled = cancel.load(Ordering::Acquire);
    result.required = jobs.iter().map(|w| w.entry.size).sum();
    if free_by_volume
        .values()
        .any(|(free, need)| !planner::space_sufficient(*free, *need))
    {
        result
            .warnings
            .push("可用空間不足，請清出空間後重新復查".into());
        jobs.clear();
    }
    if result.cancelled {
        jobs.clear();
    }
    result.repairable = jobs.len();
    token.update(&serde_json::to_vec(&result.rows).map_err(err)?);
    if !jobs.is_empty() {
        result.token = token.finalize().to_hex().to_string();
    }
    if let Some(confirmation) = confirm {
        if readonly || confirmation.is_empty() || confirmation != result.token {
            return Err("復查已過期、取消或裝置變更，請重新檢查".into());
        }
        let mut repair = Progress {
            processed: 0,
            total: jobs.len(),
            bytes: 0,
            total_bytes: result.required,
        };
        progress(repair.clone());
        for work in jobs {
            if cancel.load(Ordering::Acquire) {
                result.cancelled = true;
                break;
            }
            let row = &mut result.rows[work.row];
            match publish(&work, cancel) {
                Ok(()) => {
                    result.repaired += 1;
                    repair.processed += 1;
                    repair.bytes = repair.bytes.saturating_add(work.entry.size);
                    if last.elapsed().as_millis() > 100 || repair.processed == repair.total {
                        progress(repair.clone());
                        last = std::time::Instant::now();
                    }
                    row.status = "verified";
                }
                Err(e) => {
                    row.problem = e;
                    row.status = "unchecked";
                    result.cancelled = cancel.load(Ordering::Acquire);
                    result
                        .warnings
                        .push("補傳已停止，請重新核對剩餘項目".into());
                    break;
                }
            }
        }
        result.token.clear();
        result.repairable = 0;
    }
    for row in &result.rows {
        match row.status {
            "verified" => {
                result.verified += 1;
                result.bytes = result.bytes.saturating_add(row.size);
            }
            "missing" => result.missing += 1,
            "conflict" => result.conflicts += 1,
            "unreadable" => result.unreadable += 1,
            _ => result.unchecked += 1,
        }
    }
    result.checked_at = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    Ok(result)
}
