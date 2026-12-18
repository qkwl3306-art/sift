//! Explicit safety whitelist. No ordinary-cleaner guard relaxation.
use serde::Serialize;
use std::{
    collections::{HashMap, HashSet},
    fs::{self, File},
    io::Read,
    path::{Component, Path, PathBuf},
    rc::Rc,
    sync::atomic::{AtomicBool, Ordering},
    time::{SystemTime, UNIX_EPOCH},
};

const OLD_MS:u64=24*60*60*1000;
const MAX_VISIBLE:usize=2000;
const MAX_SET:usize=300_000;
const MAX_CACHE:usize=120_000;
const MAX_WALK:usize=120_000;
const MAX_DEPTH:usize=12;
const MAX_RECYCLE:usize=200;
const FILETIME_OFFSET:u64=116_444_736_000_000_000;
const UNSAFE:u32=0x1|0x2|0x4|0x400|0x1000|0x4000|0x00040000|0x00400000;
const DIRECTORY:u32=0x10;
const CHANGED:&str="路径或内容已改变，未移入回收站；请重新扫描。";
const FAILED:&str="无法确认已完整移入回收站。没有尝试永久删除。";
type Res<T>=Result<T,String>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Stamp {
    volume:u32,id:u64,bytes:u64,created:u64,modified:u64,attrs:u32,links:u32,
}
impl Stamp {
    fn dir(self)->bool{self.attrs&DIRECTORY!=0}
    fn ms(self)->u64 {(self.modified.saturating_sub(FILETIME_OFFSET))/10_000}
    fn identity(self)->(u32,u64){(self.volume,self.id)}
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind{Temp, Node, Cargo, Venv, Pycache, Gradle}
impl Kind{
    fn get(path:&Path)->Option<Self>{
        match path.file_name()?.to_str()?{
            "node_modules"=>Some(Self::Node),"target"=>Some(Self::Cargo),
            ".venv"=>Some(Self::Venv),"__pycache__"=>Some(Self::Pycache),
            ".gradle"=>Some(Self::Gradle),_=>None,
        }
    }
    fn label(self)->&'static str{
        match self{Self::Temp=>"temp",Self::Node=>"node_modules",Self::Cargo=>"target",
            Self::Venv=>".venv",Self::Pycache=>"__pycache__",Self::Gradle=>".gradle"}
    }
    fn min_bytes(self)->u64{match self{Self::Temp=>1,Self::Pycache=>4096,_=>65536}}
}
#[derive(Clone, Serialize)]
#[serde(rename_all="camelCase")]
pub(crate) struct Candidate{
    pub id:String,pub name:String,pub path:String,pub kind:&'static str,
    pub bytes:u64,pub modified_ms:u64,pub files:u64,
}
#[derive(Serialize)]
#[serde(rename_all="camelCase")]
pub(crate) struct RecycleIssue{pub id:String,pub message:String}
#[derive(Default,Serialize)]
#[serde(rename_all="camelCase")]
pub(crate) struct RecycleReport{pub recycled_ids:Vec<String>,pub recycled_bytes:u64,pub errors:Vec<RecycleIssue>}

#[derive(Debug,PartialEq,Eq)]
struct Frozen{
    entries:HashMap<PathBuf,Stamp>,
    ancestors:Vec<(u32,u64)>,
    proofs:HashMap<PathBuf,Stamp>,
    bytes:u64,
    files:u64,
    modified_ms:u64,
}
struct Anchor { _pin: File, _parent: Option<Rc<Anchor>> }
struct Item{path:PathBuf,scope:PathBuf,kind:Kind,frozen:Frozen}
#[derive(Default)]
pub(crate) struct Catalog{
    pub candidates:Vec<Candidate>,
    pub warnings:Vec<String>,
    pub skipped:u64,
    items:HashMap<String,Item>,
    entries:usize,
}

fn check(cancel:&AtomicBool)->Res<()>{
    if cancel.load(Ordering::Relaxed){Err("CANCELLED".into())}else{Ok(())}
}
fn now()->u64{
    SystemTime::now().duration_since(UNIX_EPOCH).ok().and_then(|d|u64::try_from(d.as_millis()).ok()).unwrap_or_default()
}
fn ordinary_name(s:&str)->bool{
    if s.is_empty()||s.ends_with([' ','.'])||s.chars().any(|c|c.is_control()
        || r#"\/:*?"<>|"#.contains(c)||('\u{202a}'..='\u{202e}').contains(&c)
        ||('\u{2066}'..='\u{2069}').contains(&c)){
        return false;
    }
    let b=s.split('.').next().unwrap_or("").trim_end_matches(' ').to_ascii_uppercase();
    if matches!(b.as_str(),"CON"|"PRN"|"AUX"|"NUL"|"CONIN$"|"CONOUT$"|"CLOCK$"){return false;}
    !b.strip_prefix("COM").or_else(||b.strip_prefix("LPT")).is_some_and(|x|
        x.chars().count()==1&&x.chars().all(|c|c.is_ascii_digit()||matches!(c,'¹'|'²'|'³')))
}
fn safe_shape(path:&Path)->bool{
    if !path.is_absolute(){return false;}
    let mut parts=path.components();
    #[cfg(windows)]
    {
        use std::path::Prefix;
        if !matches!(parts.next(),Some(Component::Prefix(p)) if matches!(p.kind(),Prefix::Disk(_))) {return false;}
    }
    if parts.next()!=Some(Component::RootDir){return false;}
    parts.all(|p|matches!(p,Component::Normal(s) if s.to_str().is_some_and(ordinary_name)))
}

#[cfg(windows)]
fn open_meta(path:&Path, lock_ancestors:bool, read_contents:bool)->Res<(File,Stamp)>{
    use std::os::windows::{fs::OpenOptionsExt,io::AsRawHandle};
    use windows_sys::Win32::Storage::FileSystem::*;
    let mut o=fs::OpenOptions::new();
    o.custom_flags(FILE_FLAG_OPEN_REPARSE_POINT|FILE_FLAG_BACKUP_SEMANTICS|FILE_FLAG_OPEN_NO_RECALL);
    if read_contents {
        o.read(true).share_mode(FILE_SHARE_READ);
    }else{
        o.access_mode(FILE_READ_ATTRIBUTES).share_mode(FILE_SHARE_READ|FILE_SHARE_WRITE|
            if lock_ancestors{0}else{FILE_SHARE_DELETE});
    }
    let f=o.open(path).map_err(|_|CHANGED)?;
    let mut info=BY_HANDLE_FILE_INFORMATION::default();
    // SAFETY: live handle and sized output. No filesystem write privileges requested.
    if unsafe{GetFileInformationByHandle(f.as_raw_handle(),&mut info)}==0{
        return Err(CHANGED.into());
    }
    let join=|h:u32,l:u32|(u64::from(h)<<32)|u64::from(l);
    let stamp=Stamp{volume:info.dwVolumeSerialNumber,id:join(info.nFileIndexHigh,info.nFileIndexLow),
        bytes:join(info.nFileSizeHigh,info.nFileSizeLow),
        created:join(info.ftCreationTime.dwHighDateTime,info.ftCreationTime.dwLowDateTime),
        modified:join(info.ftLastWriteTime.dwHighDateTime,info.ftLastWriteTime.dwLowDateTime),
        attrs:info.dwFileAttributes,links:info.nNumberOfLinks};
    let disallowed=if lock_ancestors && stamp.dir() {UNSAFE & !0x7} else {UNSAFE};
    if stamp.id==0||stamp.attrs&disallowed!=0||(!stamp.dir()&&stamp.links!=1){return Err(CHANGED.into())}
    Ok((f,stamp))
}
#[cfg(not(windows))]
fn open_meta(_: &Path,_:bool,_:bool)->Res<(File,Stamp)>{Err("快速清理仅支持 Windows 本地 NTFS。".into())}

fn locks(parent:&Path)->Res<Vec<(File,(u32,u64))>>{
    if !safe_shape(parent)||!crate::disks::recycles(parent){return Err(CHANGED.into());}
    let mut trail=parent.ancestors().filter(|p|p.is_absolute()).collect::<Vec<_>>();
    trail.reverse();
    let mut held=Vec::new();
    for path in trail{
        let (f,s)=open_meta(path,true,false)?;
        if !s.dir()||held.first().is_some_and(|(_,id):&(File,(u32,u64))|id.0!=s.volume){return Err(CHANGED.into());}
        held.push((f,s.identity()));
    }
    Ok(held)
}
fn safe_leaf(path:&Path)->Res<Stamp>{
    let name=path.file_name().and_then(|x|x.to_str()).ok_or(CHANGED)?;
    if !ordinary_name(name){return Err(CHANGED.into());}
    let (f,stamp)=open_meta(path,false,false)?;
    drop(f);
    Ok(stamp)
}
fn alternatives(base:&Path,names:&[&str],proofs:&mut HashMap<PathBuf,Stamp>)->bool{
    names.iter().any(|n|{
        let p=base.join(n);
        match safe_leaf(&p){Ok(s) if !s.dir()&&s.bytes>0&&s.bytes<=1024*1024=>{proofs.insert(p,s);true},_=>false}
    })
}
fn marker(path:&Path,check_content:impl FnOnce(&str)->bool,proofs:&mut HashMap<PathBuf,Stamp>)->Res<()>{
    let (f,s)=open_meta(path,false,true)?;
    if s.dir()||s.bytes==0||s.bytes>256*1024{return Err(CHANGED.into());}
    let mut text=String::new();
    f.take(256*1024+1).read_to_string(&mut text).map_err(|_|CHANGED)?;
    if !check_content(&text){return Err(CHANGED.into());}
    proofs.insert(path.to_owned(),s);
    Ok(())
}

#[cfg(windows)]
fn local_appdata()->Res<PathBuf>{
    use std::{ffi::OsString,os::windows::ffi::OsStringExt,ptr::null_mut};
    use windows_sys::Win32::{System::Com::CoTaskMemFree,UI::Shell::{SHGetKnownFolderPath,FOLDERID_LocalAppData}};
    let mut raw=std::ptr::null_mut();
    // SAFETY: Windows returns a CoTaskMem-allocated, terminated buffer on success.
    let hr=unsafe{SHGetKnownFolderPath(&FOLDERID_LocalAppData,0,null_mut(),&mut raw)};
    if hr<0||raw.is_null(){return Err("无法验证当前 Windows 用户的 LocalAppData。".into());}
    let result=(||{
        let mut len=0;
        while len<32768&&unsafe{*raw.add(len)}!=0{len+=1;}
        if len==32768{return Err(CHANGED.into());}
        Ok(PathBuf::from(OsString::from_wide(unsafe{std::slice::from_raw_parts(raw,len)})))
    })();
    unsafe{CoTaskMemFree(raw.cast())};
    result
}
#[cfg(not(windows))]
fn local_appdata()->Res<PathBuf>{Err("快速清理仅支持 Windows 本地 NTFS。".into())}
fn match_temp(actual:&Path,expected:&Path)->Res<PathBuf>{
    const RELOCATED:&str="%TEMP% 不在当前用户的本地 AppData\\Local\\Temp，已跳过。";
    if !safe_shape(actual)||!safe_shape(expected){return Err(RELOCATED.into());}
    let short=locks(actual)?;
    let known=locks(expected)?;
    let id=|a:&[(File,(u32,u64))]|a.last().map(|(_,id)|*id);
    if id(&short).is_none()||id(&short)!=id(&known){return Err(RELOCATED.into());}
    let p=dunce::canonicalize(expected).map_err(|_|CHANGED)?;
    let a=dunce::canonicalize(actual).map_err(|_|CHANGED)?;
    if !safe_shape(&p)||!safe_shape(&a)||
        !a.to_str().zip(p.to_str()).is_some_and(|(a,p)|a.eq_ignore_ascii_case(p)){
        return Err(RELOCATED.into());
    }
    Ok(p)
}
fn temp_scope()->Res<PathBuf>{
    let actual=std::env::var_os("TEMP").map(PathBuf::from).ok_or("未找到当前用户的 %TEMP%。")?;
    match_temp(&actual,&local_appdata()?.join("Temp"))
}
fn temp_approved(path:&Path,stamp:Stamp,time:u64)->bool{
    !stamp.dir() && stamp.ms()!=0 && (stamp.created.saturating_sub(FILETIME_OFFSET)/10_000)!=0
        && time.checked_sub(stamp.ms()).is_some_and(|age|age>OLD_MS)
        && time.checked_sub(stamp.created.saturating_sub(FILETIME_OFFSET)/10_000).is_some_and(|age|age>OLD_MS)
        && path.extension().and_then(|e|e.to_str()).is_some_and(|e|e.eq_ignore_ascii_case("tmp")||e.eq_ignore_ascii_case("temp"))
}

fn project_proofs(path:&Path,kind:Kind)->Res<HashMap<PathBuf,Stamp>>{
    let parent=path.parent().ok_or(CHANGED)?;
    let mut proof=HashMap::new();
    match kind{
        Kind::Node=>{
            marker(&parent.join("package.json"),|t|{
                let s=t.trim();s.starts_with('{')&&s.ends_with('}')&&["\"name\"","\"dependencies\"","\"devDependencies\"","\"workspaces\""]
                    .iter().any(|token|s.contains(token))
            },&mut proof)?;
        }
        Kind::Cargo=>{
            marker(&parent.join("Cargo.toml"),|t|t.lines().any(|l|matches!(l.trim(),"[package]"|"[workspace]")),&mut proof)?;
            marker(&path.join("CACHEDIR.TAG"),|t|t.lines().next()==Some("Signature: 8a477f597d28d172789f06886806bc55"),&mut proof)?;
        }
        Kind::Venv=>{
            if !alternatives(parent,&["pyproject.toml","requirements.txt","Pipfile","setup.py","setup.cfg"],&mut proof){return Err(CHANGED.into());}
            marker(&path.join("pyvenv.cfg"),|t|t.lines().any(|l|l.split_once('=').is_some_and(|(k,v)|k.trim()=="home"&&!v.trim().is_empty())),&mut proof)?;
            let scripts=path.join("Scripts");
            let (_scripts,s)=open_meta(&scripts,true,false)?;
            if !s.dir(){return Err(CHANGED.into());}
            let p=scripts.join("python.exe");
            let s=safe_leaf(&p)?;
            if s.dir()||s.bytes==0{return Err(CHANGED.into());}
            proof.insert(p,s);
        }
        Kind::Gradle=>{
            if !alternatives(parent,&["settings.gradle","settings.gradle.kts","build.gradle","build.gradle.kts"],&mut proof){return Err(CHANGED.into());}
        }
        _=>(),
    }
    Ok(proof)
}
fn personal(name:&str)->bool{
    let s=name.to_ascii_lowercase();
    let ext=s.rsplit_once('.').map_or("",|(_,e)|e);
    s.starts_with(".env")||s.starts_with("secret")||s.starts_with("credentials")||
      matches!(s.as_str(),".git"|".ssh"|".gnupg"|".npmrc"|".pypirc"|"gradle.properties"|"local.properties"|
          "id_rsa"|"id_ed25519"|"thumbs.db"|"desktop.ini")
      ||matches!(ext,"doc"|"docx"|"xls"|"xlsx"|"ppt"|"pptx"|"pdf"|"odt"|"ods"|"odp"|"rtf"|
         "mp3"|"mp4"|"mov"|"mkv"|"wav"|"heic"|"jpeg"|"jpg"|"png"|"gif"|"webp"|"raw"|
         "kdbx"|"pem"|"ppk"|"pfx"|"p12"|"key"|"jks"|"sqlite"|"db"|"lnk"|"url"|"bak")
      ||(matches!(ext,"txt"|"md"|"rst")&&
         !["readme","license","licence","copying","notice","authors","record","installer","top_level",
           "entry_points","changelog","changes","metadata","requires","wheel","direct_url","thirdpartynotices","pkg-info"]
           .iter().any(|p|s==*p||s.starts_with(&format!("{p}."))||s.starts_with(&format!("{p}-"))))
}
fn direct_shape(kind:Kind,name:&str,dir:bool)->bool{
    match kind{
        Kind::Node=>{
            if dir {
                name==".bin"||name==".pnpm"||name==".cache"||
                    (!name.starts_with('.')&&name.bytes().all(|b|b.is_ascii_alphanumeric()||b"@_.-".contains(&b)))
            }else{name==".package-lock.json"||name==".modules.yaml"}
        }
        Kind::Cargo=>{
            if dir{
                matches!(name,"debug"|"release"|"doc"|"tmp"|"package"|"criterion"|"flycheck0")||
                    (name.split('-').count()>=3&&name.bytes().all(|b|b.is_ascii_alphanumeric()||b"_-. ".contains(&b)))
            }else{matches!(name,"CACHEDIR.TAG"|".rustc_info.json"|".future-incompat-report.json")}
        }
        Kind::Venv=>{
            if dir {matches!(name,"Scripts"|"Lib"|"Include"|"share"|"etc")}
            else {matches!(name,"pyvenv.cfg"|".gitignore"|".gitignore-global"|"CACHEDIR.TAG")}
        }
        Kind::Pycache=>!dir&&name.ends_with(".pyc"),
        Kind::Gradle=>{
            if dir{
                matches!(name,"buildOutputCleanup"|"configuration-cache"|"vcs-1"|"noVersion"|"native"|"checksums")
                    ||(name.contains('.')&&name.bytes().all(|b|b.is_ascii_digit()||b".-".contains(&b)))
            }else{matches!(name,"file-system.probe"|"gc.properties")}
        }
        Kind::Temp=>false,
    }
}
fn node_shape(path:&Path,name:&str,proofs:&mut HashMap<PathBuf,Stamp>)->Res<()>{
    let (_pin,dir)=open_meta(path,true,false)?;
    if !dir.dir(){return Err(CHANGED.into());}
    if name.starts_with('@'){
        let mut count=0;
        for entry in fs::read_dir(path).map_err(|_|CHANGED)?{
            let p=entry.map_err(|_|CHANGED)?.path();count+=1;
            let (_package,stamp)=open_meta(&p,true,false)?;
            if count>4096||!stamp.dir()||
              !alternatives(&p,&["package.json"],proofs){return Err(CHANGED.into());}
        }
        if count==0{return Err(CHANGED.into());}
    }else if !matches!(name,".bin"|".pnpm"|".cache")&&!alternatives(path,&["package.json"],proofs){
        return Err(CHANGED.into());
    }
    Ok(())
}
fn freeze(scope:&Path,path:&Path,kind:Kind,cancel:&AtomicBool,time:u64,cap:usize)->Res<Frozen>{
    check(cancel)?;
    let parent=path.parent().ok_or(CHANGED)?;
    if !path.starts_with(scope)||path==scope||!safe_shape(path){return Err(CHANGED.into());}
    if kind==Kind::Temp {
        if parent!=scope{return Err(CHANGED.into());}
    }else{
        let g=crate::cleaner::Guards::new(scope);
        if g.protect_path(scope).is_some()||g.protect_path(path).is_some()||Kind::get(path)!=Some(kind){
            return Err(CHANGED.into());
        }
    }
    let held=locks(parent)?;
    let ancestors:Vec<_>=held.iter().map(|(_,id)|*id).collect();
    let scope_volume=ancestors.first().ok_or(CHANGED)?.0;
    let top=safe_leaf(path)?;
    if top.volume!=scope_volume||((kind==Kind::Temp)==top.dir()){return Err(CHANGED.into());}
    let top_pin=if top.dir(){Some(open_meta(path,true,false)?)}else{None};
    if top_pin.as_ref().is_some_and(|(_,s)|*s!=top){return Err(CHANGED.into());}
    let mut proofs=project_proofs(path,kind)?;
    let mut snap=Frozen{entries:HashMap::new(),ancestors,proofs:HashMap::new(),bytes:0,files:0,modified_ms:top.ms()};
    if kind==Kind::Temp {
        if !temp_approved(path,top,time){return Err(CHANGED.into());}
        snap.bytes=top.bytes;snap.files=1;
        snap.entries.insert(PathBuf::new(),top);
    } else {
        let mut todo=vec![(path.to_owned(),PathBuf::new(),top,None)];
        let mut scanned=0usize;
        while let Some((entry,rel,prior,pin))=todo.pop(){
            check(cancel)?;
            scanned+=1;
            if scanned>cap.min(MAX_CACHE){return Err("缓存项目太多，无法完整校验，已跳过。".into());}
            if safe_leaf(&entry)?!=prior||(prior.volume!=scope_volume){return Err(CHANGED.into());}
            if prior.dir(){
                let dir_hold=open_meta(&entry,true,false)?;
                if dir_hold.1!=prior{return Err(CHANGED.into());}
                let anchor=Rc::new(Anchor{_pin:dir_hold.0,_parent:pin});
                for kid in fs::read_dir(&entry).map_err(|_|CHANGED)?{
                    check(cancel)?;
                    let kid=kid.map_err(|_|CHANGED)?;
                    let name=kid.file_name();
                    let str_name=name.to_str().ok_or(CHANGED)?;
                    if !ordinary_name(str_name)||personal(str_name)||todo.len().saturating_add(scanned)>=cap.min(MAX_CACHE){
                        return Err(CHANGED.into());
                    }
                    let p=kid.path();
                    let s=safe_leaf(&p)?;
                    if let Some(root_name)=rel.iter().next().and_then(|x|x.to_str()){
                        if kind==Kind::Node && root_name==".bin" &&
                            (s.dir()||!str_name.bytes().all(|b|b.is_ascii_alphanumeric()||b"_.-".contains(&b))){
                            return Err(CHANGED.into());
                        }
                    }else{
                        if !direct_shape(kind,str_name,s.dir()){return Err(CHANGED.into());}
                        if kind==Kind::Node&&s.dir(){node_shape(&p,str_name,&mut proofs)?;}
                        if kind==Kind::Pycache{
                            let file=str_name.split_once(".cpython-").or_else(||str_name.split_once(".pypy")).map(|(x,_)|x).ok_or(CHANGED)?;
                            let src=parent.join(format!("{file}.py"));
                            if file.is_empty()||!alternatives(parent,&[src.file_name().and_then(|s|s.to_str()).ok_or(CHANGED)?],&mut proofs){return Err(CHANGED.into());}
                        }
                    }
                    todo.push((p,rel.join(name),s,Some(anchor.clone())));
                }
            }else{
                snap.files+=1;
                snap.bytes=snap.bytes.checked_add(prior.bytes).ok_or(CHANGED)?;
            }
            snap.modified_ms=snap.modified_ms.max(prior.ms());
            snap.entries.insert(rel,prior);
        }
    }
    if snap.files==0||snap.bytes<kind.min_bytes()||safe_leaf(path)?!=top{return Err(CHANGED.into());}
    snap.proofs=proofs;
    Ok(snap)
}

impl Catalog{
    fn collect(&mut self,scope:&Path,path:PathBuf,kind:Kind,cancel:&AtomicBool,time:u64)->Res<()>{
        if self.entries>=MAX_SET||self.candidates.len()>=MAX_VISIBLE{
            self.skipped+=1;
            return Ok(());
        }
        match freeze(scope,&path,kind,cancel,time,MAX_SET-self.entries){
            Ok(frozen)=>{
                let id=uuid::Uuid::new_v4().to_string();
                self.entries+=frozen.entries.len();
                self.candidates.push(Candidate{id:id.clone(),name:path.file_name().unwrap_or_default().to_string_lossy().into_owned(),
                    path:path.to_string_lossy().into_owned(),kind:kind.label(),bytes:frozen.bytes,
                    modified_ms:frozen.modified_ms,files:frozen.files});
                self.items.insert(id,Item{path,scope:scope.into(),kind,frozen});
            }
            Err(e) if e=="CANCELLED"=>return Err(e),
            Err(_)=>self.skipped+=1,
        }
        Ok(())
    }
    fn scan_dev(&mut self,scope:&Path,cancel:&AtomicBool,time:u64)->Res<()>{
        let g=crate::cleaner::Guards::new(scope);
        if g.protect_path(scope).is_some()||!safe_shape(scope){return Err("所选目录受保护或不是本地固定 NTFS。请选具体项目目录。".into());}
        let _held=locks(scope)?;
        let mut dirs=vec![(scope.to_owned(),0)];
        let mut scanned=0;
        while let Some((dir,depth))=dirs.pop(){
            check(cancel)?;
            let Ok(_trail)=locks(&dir) else{continue;};
            let Ok(list)=fs::read_dir(&dir)else{continue;};
            for e in list{
                check(cancel)?;
                scanned+=1;
                if scanned>MAX_WALK||self.entries>=MAX_SET||self.candidates.len()>=MAX_VISIBLE{
                    self.warnings.push("达到扫描上限，未展开其余目录。".into());
                    return Ok(())
                }
                let Ok(e)=e else{continue;};
                let p=e.path();
                if !e.file_type().is_ok_and(|f|f.is_dir()&&!f.is_symlink())||
                    g.protect_path(&p).is_some(){continue;}
                if !safe_leaf(&p).is_ok_and(Stamp::dir){continue;}
                if let Some(kind)=Kind::get(&p){
                    self.collect(scope,p,kind,cancel,time)?;
                }else if depth<MAX_DEPTH && !e.file_name().to_string_lossy().starts_with('.'){
                    dirs.push((p,depth+1));
                }
            }
        }
        Ok(())
    }
    fn prepare(&self,ids:&[String],time:u64)->Res<Vec<(&str,&Item)>>{
        if ids.is_empty()||ids.len()>MAX_RECYCLE{return Err("没有有效的清理选择，或一次选择太多。".into());}
        let mut uniq=HashSet::new();
        let mut items=Vec::new();
        for id in ids{
            if !uniq.insert(id){return Err(CHANGED.into());}
            let Some((key,item))=self.items.get_key_value(id)else{return Err(CHANGED.into());};
            if item.kind==Kind::Temp&&temp_scope()?!=item.scope{return Err(CHANGED.into());}
            let validated=freeze(&item.scope,&item.path,item.kind,&AtomicBool::new(false),time,MAX_CACHE)?;
            if validated!=item.frozen{return Err(CHANGED.into());}
            items.push((key.as_str(),item));
        }
        Ok(items)
    }
    pub(crate) fn recycle(&self,ids:&[String])->Res<RecycleReport>{
        if !cfg!(windows)||!crate::mft::can_modify(){return Err("Windows 安全权限无法核验，快速清理已禁用。".into());}
        let time=now();
        let items=self.prepare(ids,time)?;
        let mut result=RecycleReport::default();
        for (id,item) in items{
            let move_one=||->Res<()>{
                let held=locks(item.path.parent().ok_or(CHANGED)?)?;
                if held.iter().map(|(_,id)|*id).ne(item.frozen.ancestors.iter().copied()){
                    return Err(CHANGED.into());
                }
                if freeze(&item.scope,&item.path,item.kind,&AtomicBool::new(false),time,MAX_CACHE)?!=item.frozen{
                    return Err(CHANGED.into());
                }
                // Native Shell recycle only. Hold ancestor handles against rename/replace.
                // The Shell takes a path, so this is not a transaction on the target handle.
                trash::delete(&item.path).map_err(|_|FAILED)?;
                if !matches!(fs::symlink_metadata(&item.path),Err(e) if e.kind()==std::io::ErrorKind::NotFound){
                    return Err(FAILED.into());
                }
                drop(held);
                Ok(())
            };
            match move_one(){
                Ok(())=>{result.recycled_ids.push(id.into());result.recycled_bytes=result.recycled_bytes.saturating_add(item.frozen.bytes);}
                Err(message)=>result.errors.push(RecycleIssue{id:id.into(),message}),
            }
        }
        Ok(result)
    }
}

pub(crate) fn scan(developer_root:Option<&Path>,cancel:&AtomicBool)->Res<Catalog>{
    check(cancel)?;
    let time=now();
    let mut out=Catalog::default();
    match temp_scope(){
        Ok(temp)=>{
            if let Ok(_temp_chain)=locks(&temp) {
            if let Ok(list)=fs::read_dir(&temp){
                for (i,e) in list.enumerate(){
                    check(cancel)?;
                    if i>=MAX_WALK||out.candidates.len()>=MAX_VISIBLE{
                        out.warnings.push("临时文件达到扫描上限。".into());
                        break;
                    }
                    let Ok(e)=e else{continue;};
                    let path=e.path();
                    if !safe_leaf(&path).is_ok_and(|s|temp_approved(&path,s,time)){continue;}
                    out.collect(&temp,path,Kind::Temp,cancel,time)?;
                }
            }else{
                out.warnings.push("无法读取安全临时目录，已跳过。".into());
            }
            }else{out.warnings.push("无法固定安全临时目录路径，已跳过。".into());}
        }
        Err(e)=>out.warnings.push(e),
    }
    if let Some(input)=developer_root{
        let res=(||{
            if !safe_shape(input){return Err("不是普通本地目录，已跳过开发缓存。".into());}
            let _lock=locks(input)?;
            let root=dunce::canonicalize(input).map_err(|_|CHANGED)?;
            out.scan_dev(&root,cancel,time)
        })();
        match res{ Err(e) if e=="CANCELLED"=>return Err(e), Err(e)=>out.warnings.push(e), Ok(())=>() }
    }
    out.candidates.sort_by(|a,b|b.bytes.cmp(&a.bytes).then(a.path.cmp(&b.path)));
    Ok(out)
}

#[cfg(all(windows,test))]
#[path="junk_tests.rs"]
mod tests;

