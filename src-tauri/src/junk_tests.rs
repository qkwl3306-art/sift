use super::*;

fn fixture()->tempfile::TempDir {
    let base=Path::new(env!("CARGO_MANIFEST_DIR")).join("target");
    fs::create_dir_all(&base).unwrap();
    tempfile::tempdir_in(base).unwrap()
}
fn npm(base:&Path)->PathBuf {
    fs::write(base.join("package.json"),r#"{"name":"fixture"}"#).unwrap();
    let cache=base.join("node_modules");
    let package=cache.join("fixture-package");
    fs::create_dir_all(&package).unwrap();
    fs::write(package.join("package.json"),r#"{"name":"fixture-package"}"#).unwrap();
    fs::write(package.join("index.js"),vec![b'x';70_000]).unwrap();
    cache
}

#[test]
fn temp_requires_regular_whitelisted_suffix_and_both_old_timestamps(){
    let now=1730000000000u64;
    let ago=|t:u64|FILETIME_OFFSET+(now-t)*10_000;
    let mut s=Stamp{volume:1,id:1,bytes:10,created:ago(OLD_MS+10),modified:ago(OLD_MS+1),attrs:0,links:1};
    assert!(temp_approved(Path::new("old.TmP"),s,now));
    assert!(!temp_approved(Path::new("old.docx"),s,now));
    s.modified=ago(OLD_MS);
    assert!(!temp_approved(Path::new("not-older.tmp"),s,now));
    s.modified=ago(OLD_MS+1);s.created=ago(2);
    assert!(!temp_approved(Path::new("copied.tmp"),s,now));
    s.created=ago(OLD_MS+1);s.attrs=DIRECTORY;
    assert!(!temp_approved(Path::new("folder.tmp"),s,now));
}
#[test]
fn synthetic_node_modules_is_selectable_but_mixed_or_changed_contents_are_not(){
    let d=fixture();
    let cache=npm(d.path());
    let c=AtomicBool::new(false);
    let mut cat=Catalog::default();
    cat.scan_dev(d.path(),&c,now()).unwrap();
    assert_eq!(cat.candidates.len(),1,"{:?}",cat.warnings);
    let id=cat.candidates[0].id.clone();
    assert_eq!(cat.candidates[0].kind,"node_modules");
    assert_eq!(cat.candidates[0].files,2);
    assert!(cat.prepare(std::slice::from_ref(&id),now()).is_ok());
    assert!(cat.prepare(&[id.clone(),id.clone()],now()).is_err());
    assert!(cat.prepare(&[cache.to_string_lossy().into_owned()],now()).is_err());
    fs::write(cache.join("fixture-package").join("personal.docx"),b"do not touch").unwrap();
    assert!(cat.prepare(&[id],now()).is_err());
    let mut rescan=Catalog::default();
    rescan.scan_dev(d.path(),&c,now()).unwrap();
    assert!(rescan.candidates.is_empty()&&rescan.skipped>0);
    assert!(cache.join("fixture-package").join("personal.docx").is_file());
}
#[test]
fn unverified_cargo_and_independent_python_bytecode_are_not_guessed(){
    let d=fixture();
    let p=d.path().join("project");
    fs::create_dir_all(p.join("target").join("debug")).unwrap();
    fs::write(p.join("Cargo.toml"),"[package]\nname='test'\n").unwrap();
    fs::write(p.join("target/debug/test.exe"),vec![1;70_000]).unwrap();
    fs::create_dir_all(p.join("__pycache__")).unwrap();
    fs::write(p.join("__pycache__/fixture.cpython-311.pyc"),vec![2;5000]).unwrap();
    let c=AtomicBool::new(false);
    let mut a=Catalog::default();
    a.scan_dev(d.path(),&c,now()).unwrap();
    assert!(a.candidates.is_empty());
    fs::write(p.join("target/CACHEDIR.TAG"),"Signature: 8a477f597d28d172789f06886806bc55\n").unwrap();
    fs::write(p.join("fixture.py"),"# generated fixture").unwrap();
    let mut b=Catalog::default();
    b.scan_dev(d.path(),&c,now()).unwrap();
    assert_eq!(b.candidates.len(),2);
    assert!(b.candidates.iter().any(|x|x.kind=="target"));
    assert!(b.candidates.iter().any(|x|x.kind=="__pycache__"));
}
#[test]
fn synthetic_root_scope_and_path_forms_fail_closed(){
    assert!(!safe_shape(Path::new(r"\\server\share\tmp")));
    assert!(!safe_shape(Path::new(r"\\?\C:\Users\qa")));
    assert!(!safe_shape(Path::new(r"C:\Users\qa\..\escape")));
    for name in ["NUL","aux.tmp","COM¹.tmp","x.tmp:ads","ended."]{
        assert!(!ordinary_name(name));
    }
    let d=fixture();
    let cache=npm(d.path());
    let target_dir=d.path().join("synthetic-personal-file.txt");
    fs::write(&target_dir,b"untouched").unwrap();
    if std::os::windows::fs::symlink_file(&target_dir,cache.join("fixture-package/link.js")).is_ok(){
        let mut cat=Catalog::default();
        cat.scan_dev(d.path(),&AtomicBool::new(false),now()).unwrap();
        assert!(cat.candidates.is_empty()&&cat.skipped>0);
    }
    assert_eq!(fs::read(target_dir).unwrap(),b"untouched");
}


#[test]
fn recognized_gradle_and_venv_show_latest_validated_child_timestamp() {
    let d=fixture();
    let gradle=d.path().join("gradle-project");
    fs::create_dir_all(gradle.join(".gradle/8.10/executionHistory")).unwrap();
    fs::write(gradle.join("settings.gradle.kts"),"rootProject.name = \"fixture\"").unwrap();
    let newest=gradle.join(".gradle/8.10/executionHistory/executionHistory.bin");
    fs::write(&newest,vec![7;70_000]).unwrap();
    let later=SystemTime::now()+std::time::Duration::from_secs(60);
    File::options().write(true).open(&newest).unwrap()
        .set_times(fs::FileTimes::new().set_modified(later)).unwrap();
    let expected=safe_leaf(&newest).unwrap().ms();

    let python=d.path().join("python-project");
    fs::create_dir_all(python.join(".venv/Scripts")).unwrap();
    fs::create_dir_all(python.join(".venv/Lib/site-packages")).unwrap();
    fs::write(python.join("pyproject.toml"),"[project]\nname='fixture'\n").unwrap();
    fs::write(python.join(".venv/pyvenv.cfg"),r"home = C:\fake-python").unwrap();
    fs::write(python.join(".venv/Scripts/python.exe"),vec![9;70_000]).unwrap();
    let mut out=Catalog::default();
    out.scan_dev(d.path(),&AtomicBool::new(false),now()).unwrap();
    assert_eq!(out.candidates.len(),2);
    assert!(out.candidates.iter().any(|i|i.kind==".venv"));
    assert!(out.candidates.iter().any(|i|i.kind==".gradle"&&i.modified_ms==expected));
}


#[test]
fn hidden_ancestors_can_be_pinned_but_hidden_leaves_are_never_candidates(){
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Storage::FileSystem::{SetFileAttributesW,FILE_ATTRIBUTE_HIDDEN,FILE_ATTRIBUTE_NORMAL};
    fn set(path:&Path,attrs:u32){
        let wide:Vec<_>=path.as_os_str().encode_wide().chain([0]).collect();
        // SAFETY: synthetic path is live, owned by this test, with a terminated string.
        assert_ne!(unsafe{SetFileAttributesW(wide.as_ptr(),attrs)},0);
    }
    let d=fixture();
    let ancestor=d.path().join("AppData-fake");
    let temp=ancestor.join("Temp-fake");
    fs::create_dir_all(&temp).unwrap();
    let file=temp.join("fixture.tmp");
    fs::write(&file,b"synthetic").unwrap();
    set(&ancestor,FILE_ATTRIBUTE_HIDDEN);
    assert!(locks(&temp).is_ok(),"drive root and hidden directories are allowed as ancestors only");
    assert!(safe_leaf(&ancestor).is_err());
    set(&file,FILE_ATTRIBUTE_HIDDEN);
    assert!(safe_leaf(&file).is_err());
    set(&file,FILE_ATTRIBUTE_NORMAL);
    set(&ancestor,FILE_ATTRIBUTE_NORMAL);
}


#[test]
fn short_aliases_and_case_match_only_the_same_pinned_temp_directory(){
    use std::os::windows::ffi::{OsStrExt,OsStringExt};
    use windows_sys::Win32::Storage::FileSystem::GetShortPathNameW;
    let d=fixture();
    let p=d.path().join("Windows Temp Long Synthetic");
    let wrong=d.path().join("Relocated Elsewhere Synthetic");
    fs::create_dir(&p).unwrap();
    fs::create_dir(&wrong).unwrap();
    let variant=p.with_file_name("windows temp long synthetic");
    assert_eq!(match_temp(&variant,&p).unwrap(),dunce::canonicalize(&p).unwrap());
    let wide:Vec<_>=p.as_os_str().encode_wide().chain([0]).collect();
    let mut short=[0u16;1024];
    // SAFETY: initialized sized output, stable terminated input.
    let len=unsafe{GetShortPathNameW(wide.as_ptr(),short.as_mut_ptr(),short.len() as u32)} as usize;
    if len>0 && len<short.len(){
        let alias=PathBuf::from(std::ffi::OsString::from_wide(&short[..len]));
        assert_eq!(match_temp(&alias,&p).unwrap(),dunce::canonicalize(&p).unwrap());
    }
    assert!(match_temp(&wrong,&p).is_err());
}

#[test]
#[ignore = "Opt-in: verifies the current user TEMP binding, no directory enumeration or file content"]
fn host_temp_path_identity_only(){
    assert_eq!(std::env::var("FANGCUN_QA_TEMP_IDENTITY_ONLY").as_deref(),Ok("yes"));
    assert!(temp_scope().is_ok(),"TEMP did not resolve to the same pinned Windows known folder");
    println!("Current host TEMP and Known Folder LocalAppData/Temp resolve to the same pinned directory.");
}
