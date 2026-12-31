//! Offline Authenticode verification of the on-disk executable. This is not a
//! claim about the integrity of the running address space. All WinTrust work
//! is done on the signature worker, not on the sampler or window thread.
use super::{FileTime, Handle, OwnedHandle, ProcessKey, OpenProcess, GetProcessTimes,
    PROCESS_QUERY_LIMITED_INFORMATION, image_path, windows_dir};
use std::{collections::HashMap, ffi::c_void, mem::size_of, ptr::{null, null_mut}, time::{Duration, Instant}};

const MAX_FILE: u64 = 128 * 1024 * 1024;
const FILE_CACHE_MAX: usize = 128;
pub(in crate::monitor) const TTL: Duration = Duration::from_secs(180);

#[repr(C)]
#[derive(Clone, Copy)]
struct Guid { d1:u32, d2:u16, d3:u16, d4:[u8;8] }
const AUTHENTICODE: Guid = Guid { d1:0x00aac56b,d2:0xcd44,d3:0x11d0,d4:[0x8c,0xc2,0x00,0xc0,0x4f,0xc2,0x95,0xee] };
#[repr(C)]
struct TrustData { size:u32, policy:*mut c_void, sip:*mut c_void, ui:u32, revocation:u32,
    choice:u32, subject:*mut c_void, action:u32, state:Handle, url:*const u16,
    flags:u32, ui_context:u32, signature_settings:*mut c_void }
#[repr(C)]
struct FileInfo { size:u32, path:*const u16, file:Handle, subject:*const Guid }
#[repr(C)]
struct CatalogInfo { size:u32, version:u32, catalog:*const u16, tag:*const u16, path:*const u16,
    file:Handle, hash:*mut u8, hash_len:u32, context:*const c_void, admin:Handle }
#[repr(C)]
struct CatalogPath { size:u32, path:[u16;260] }
#[repr(C)]
struct ProviderSigner { size:u32, verify_as_of:FileTime, cert_count:u32, certs:*const c_void,
    signer_type:u32, signer:*const c_void, error:u32, counter_count:u32,
    counters:*const c_void, chain:*const c_void }
// Only the documented leading fields are read, never pointer arithmetic on the prefix.
#[repr(C)]
struct ProviderCertPrefix { size:u32, cert:*const c_void }
#[repr(C)]
struct PolicyPara { size:u32, flags:u32, extra:*const c_void }
#[repr(C)]
struct PolicyStatus { size:u32, error:u32, chain_index:i32, element_index:i32, extra:*mut c_void }
#[repr(C)]
#[derive(Default)]
struct ByHandleInfo { attributes:u32, creation:FileTime, access:FileTime, write:FileTime,
    volume:u32, size_high:u32, size_low:u32, links:u32, index_high:u32,index_low:u32 }
#[derive(Clone, Copy, Eq, PartialEq, Hash)]
struct FileId { volume:u64, index:[u8;16], len:u64, created:u64, modified:u64, changed:i64 }
#[repr(C)]
#[derive(Default)]
struct BasicInfo{creation:i64,access:i64,write:i64,change:i64,attributes:u32}
#[repr(C)]
#[derive(Default)]
struct FileIdInfo{volume:u64,id:[u8;16]}

#[cfg(target_pointer_width="64")]
const _: () = {
    assert!(size_of::<TrustData>()==88);
    assert!(size_of::<FileInfo>()==32);
    assert!(size_of::<CatalogInfo>()==72);
    assert!(size_of::<ProviderSigner>()==64);
    assert!(size_of::<PolicyPara>()==16);
    assert!(size_of::<PolicyStatus>()==24);
    assert!(size_of::<ByHandleInfo>()==52);
    assert!(size_of::<BasicInfo>()==40);
    assert!(size_of::<FileIdInfo>()==24);
};

#[link(name="kernel32")]
unsafe extern "system" {
    fn LoadLibraryExW(name:*const u16, file:Handle, flags:u32)->Handle;
    fn FreeLibrary(module:Handle)->i32;
    fn GetProcAddress(module:Handle, name:*const u8)->*const c_void;
    fn CreateFileW(name:*const u16, access:u32, share:u32, security:*const c_void,
        disposition:u32, flags:u32, template:Handle)->Handle;
    fn GetFileInformationByHandle(file:Handle, info:*mut ByHandleInfo)->i32;
    fn GetFileInformationByHandleEx(file:Handle,class:u32,info:*mut c_void,len:u32)->i32;
    fn GetFinalPathNameByHandleW(file:Handle, path:*mut u16, len:u32, flags:u32)->u32;
    fn GetCurrentThread()->Handle;
    fn GetExitCodeProcess(process:Handle,code:*mut u32)->i32;
    fn SetThreadPriority(thread:Handle, priority:i32)->i32;
    fn SetFilePointerEx(file:Handle, distance:i64, new_position:*mut i64, method:u32)->i32;
}
struct Module(Handle);
impl Module {
    fn load(name:&str)->Option<Self> {
        let name=wide(name);
        // SAFETY: NUL-terminated constant DLL name, restrict search to System32.
        let h=unsafe {LoadLibraryExW(name.as_ptr(),null_mut(),0x800)};
        if h.is_null(){None}else{Some(Self(h))}
    }
    fn symbol(&self,name:&[u8])->Option<*const c_void> {
        // SAFETY: module is owned; all callers pass fixed NUL-terminated export names.
        let p=unsafe {GetProcAddress(self.0,name.as_ptr())};
        (!p.is_null()).then_some(p)
    }
}
impl Drop for Module {fn drop(&mut self){
    // SAFETY: owned module reference; no procedure is used after drop.
    unsafe{FreeLibrary(self.0);}
}}
macro_rules! proc_addr {
    ($m:ident,$name:literal,$ty:ty) => {{
        // SAFETY: exact named export and its documented extern-system ABI;
        // module remains loaded for the lifetime of the function pointers.
        unsafe {std::mem::transmute::<*const c_void,$ty>($m.symbol(concat!($name,"\0").as_bytes())?)}
    }};
}
type Verify=unsafe extern "system" fn(Handle,*const Guid,*mut TrustData)->i32;
type Provider=unsafe extern "system" fn(Handle)->*const c_void;
type Signer=unsafe extern "system" fn(*const c_void,u32,i32,u32)->*const ProviderSigner;
type ChainPolicy=unsafe extern "system" fn(*const u8,*const c_void,*const PolicyPara,*mut PolicyStatus)->i32;
type CertName=unsafe extern "system" fn(*const c_void,u32,u32,*const c_void,*mut u16,u32)->u32;
type Acquire=unsafe extern "system" fn(*mut Handle,*const Guid,*const u16,*const c_void,u32)->i32;
type HashFile=unsafe extern "system" fn(Handle,Handle,*mut u32,*mut u8,u32)->i32;
type FindCatalog=unsafe extern "system" fn(Handle,*mut u8,u32,u32,*mut Handle)->Handle;
type CatalogPathFn=unsafe extern "system" fn(Handle,*mut CatalogPath,u32)->i32;
type ReleaseCatalog=unsafe extern "system" fn(Handle,Handle,u32)->i32;
type ReleaseAdmin=unsafe extern "system" fn(Handle,u32)->i32;
struct Api {
    _trust:Module,_crypt:Module, verify:Verify,provider:Provider,signer:Signer,
    chain_policy:ChainPolicy,cert_name:CertName,acquire:Acquire,hash_file:HashFile,
    find_catalog:FindCatalog,catalog_path:CatalogPathFn,release_catalog:ReleaseCatalog,release_admin:ReleaseAdmin,
}
impl Api {
    fn load()->Option<Self> {
        let trust=Module::load("wintrust.dll")?;
        let crypt=Module::load("crypt32.dll")?;
        Some(Self {verify:proc_addr!(trust,"WinVerifyTrust",Verify),
            provider:proc_addr!(trust,"WTHelperProvDataFromStateData",Provider),
            signer:proc_addr!(trust,"WTHelperGetProvSignerFromChain",Signer),
            chain_policy:proc_addr!(crypt,"CertVerifyCertificateChainPolicy",ChainPolicy),
            cert_name:proc_addr!(crypt,"CertGetNameStringW",CertName),
            acquire:proc_addr!(trust,"CryptCATAdminAcquireContext2",Acquire),
            hash_file:proc_addr!(trust,"CryptCATAdminCalcHashFromFileHandle2",HashFile),
            find_catalog:proc_addr!(trust,"CryptCATAdminEnumCatalogFromHash",FindCatalog),
            catalog_path:proc_addr!(trust,"CryptCATCatalogInfoFromContext",CatalogPathFn),
            release_catalog:proc_addr!(trust,"CryptCATAdminReleaseCatalogContext",ReleaseCatalog),
            release_admin:proc_addr!(trust,"CryptCATAdminReleaseContext",ReleaseAdmin),_trust:trust,_crypt:crypt})
    }
    fn windows_signer(&self,state:Handle)->bool {
        if state.is_null(){return false;}
        // SAFETY: provider and signer data are owned by this still-open successful trust state.
        let Some(s)= (unsafe {let p=(self.provider)(state); if p.is_null(){return false;}
            (self.signer)(p,0,0,0).as_ref()}) else {return false;};
        if s.size < size_of::<ProviderSigner>() as u32 || s.error!=0 || s.cert_count==0 || s.chain.is_null() || s.certs.is_null(){return false;}
        // SAFETY: nonempty verified provider certificate array. Read only the first entry's prefix.
        let leaf=unsafe{&*s.certs.cast::<ProviderCertPrefix>()};
        if leaf.size < size_of::<ProviderCertPrefix>() as u32 || leaf.cert.is_null(){return false;}
        let mut cn=[0_u16;128];
        // SAFETY: live leaf certificate, CERT_NAME_ATTR_TYPE with the CN OID, writable UTF-16 output.
        let n=unsafe{(self.cert_name)(leaf.cert,3,0,c"2.5.4.3".as_ptr().cast(),cn.as_mut_ptr(),cn.len() as u32)} as usize;
        if n<2 || n>cn.len() || cn[n-1]!=0 {return false;}
        let Ok(name)=String::from_utf16(&cn[..n-1]) else {return false;};
        if name!="Microsoft Windows" && name!="Microsoft Windows Publisher" {return false;}
        // This additional policy compares the root public key, not its display name.
        // Neither the test-root flag nor any trust-error ignore flag is set.
        [0,0x00020000].into_iter().any(|flags|{
            let para=PolicyPara{size:size_of::<PolicyPara>() as u32,flags,extra:null()};
            let mut status=PolicyStatus{size:size_of::<PolicyStatus>() as u32,error:1,chain_index:-1,element_index:-1,extra:null_mut()};
            // SAFETY: chain belongs to the live verified signer; policy identifier 7 is MICROSOFT_ROOT.
            (unsafe{(self.chain_policy)(7_usize as *const u8,s.chain,&para,&mut status)})!=0 && status.error==0
        })
    }
    fn trust(&self,choice:u32,subject:*mut c_void)->TrustOutcome {
        let mut data=TrustData {size:size_of::<TrustData>() as u32,policy:null_mut(),sip:null_mut(),ui:2,
            revocation:1,choice,subject,action:1,state:null_mut(),url:null(),
            // Cache-only chain revocation check; never suppress revocation or trust errors.
            flags:0x1000|0x80|0x2000,ui_context:0,signature_settings:null_mut()};
        // SAFETY: initialized WinTrust data with the selected live subject; no UI or network URL retrieval.
        let code=unsafe{(self.verify)(-1_isize as Handle,&AUTHENTICODE,&mut data)};
        #[cfg(test)]
        let signer_ok=code==0 && self.windows_signer(data.state);
        #[cfg(test)]
        eprintln!("WinVerifyTrust choice={choice}: 0x{:08x}, Windows signer={signer_ok}",code as u32);
        let result=if code==0 && self.windows_signer(data.state){TrustOutcome::Verified}
            else if code as u32==0x800b0100 {TrustOutcome::NoSignature} else {TrustOutcome::Unknown};
        data.action=2;
        // SAFETY: close the state for this same trust request, including failed verifications.
        unsafe{(self.verify)(-1_isize as Handle,&AUTHENTICODE,&mut data);}
        result
    }
    fn embedded(&self,file:Handle,path:&[u16])->TrustOutcome {
        let mut info=FileInfo{size:size_of::<FileInfo>() as u32,path:path.as_ptr(),file,subject:null()};
        self.trust(1,std::ptr::from_mut(&mut info).cast())
    }
    fn catalog(&self,file:Handle,path:&[u16],algorithm:&str)->bool {
        let alg=wide(algorithm);
        let mut admin=null_mut();
        // SAFETY: valid output pointer and terminated algorithm; default catalog subsystem.
        if unsafe{(self.acquire)(&mut admin,null(),alg.as_ptr(),null(),0)}==0 || admin.is_null(){return false;}
        let admin=CatalogAdmin{api:self,handle:admin};
        let mut hash=[0_u8;64];let mut len=hash.len() as u32;
        // SAFETY: rewind the owned read-only file and calculate its Authenticode catalog hash.
        if unsafe{SetFilePointerEx(file,0,null_mut(),0)==0 || (self.hash_file)(admin.handle,file,&mut len,hash.as_mut_ptr(),0)==0}
            || len==0 || len as usize>hash.len(){return false;}
        // SAFETY: valid catalog administrator and hash buffer; first matching catalog only.
        let cat=unsafe{(self.find_catalog)(admin.handle,hash.as_mut_ptr(),len,0,null_mut())};
        if cat.is_null(){return false;}
        let cat=Catalog{admin:&admin,handle:cat};
        let mut info=CatalogPath{size:size_of::<CatalogPath>() as u32,path:[0;260]};
        // SAFETY: live catalog and correctly initialized writable CATALOG_INFO.
        if unsafe{(self.catalog_path)(cat.handle,&mut info,0)}==0 || !info.path.contains(&0) || info.path[0]==0{return false;}
        let tag=wide(&hash[..len as usize].iter().map(|b|format!("{b:02X}")).collect::<String>());
        let mut ci=CatalogInfo{size:size_of::<CatalogInfo>() as u32,version:0,catalog:info.path.as_ptr(),tag:tag.as_ptr(),path:path.as_ptr(),
            file,hash:hash.as_mut_ptr(),hash_len:len,context:null(),admin:admin.handle};
        // SAFETY: rewind file for the verifier; all subject buffers remain live until state close.
        if unsafe{SetFilePointerEx(file,0,null_mut(),0)}==0{return false;}
        self.trust(2,std::ptr::from_mut(&mut ci).cast())==TrustOutcome::Verified
    }
}
#[derive(Clone,Copy,PartialEq,Eq,Debug)]
enum TrustOutcome { Verified,NoSignature,Unknown }
struct CatalogAdmin<'a>{api:&'a Api,handle:Handle}
impl Drop for CatalogAdmin<'_>{fn drop(&mut self){
    // SAFETY: owned admin with no remaining catalog handles.
    unsafe{(self.api.release_admin)(self.handle,0);}
}}
struct Catalog<'a>{admin:&'a CatalogAdmin<'a>,handle:Handle}
impl Drop for Catalog<'_>{fn drop(&mut self){
    // SAFETY: owned catalog and still-live administrator.
    unsafe{(self.admin.api.release_catalog)(self.admin.handle,self.handle,0);}
}}
fn wide(value:&str)->Vec<u16>{value.encode_utf16().chain(std::iter::once(0)).collect()}

/// Restrict candidates to a local, canonical Windows-directory descendant.
/// The second check on the opened file's final path catches reparse redirects.
fn windows_path(path:&str,root:&str)->bool {
    let normal=|s:&str|s.strip_prefix(r"\\?\").unwrap_or(s).replace('/',"\\").to_ascii_lowercase();
    let p=normal(path);let r=normal(root);
    let r=r.trim_end_matches('\\');
    let Some(rest)=p.strip_prefix(r).and_then(|s|s.strip_prefix('\\')) else{return false;};
    p.as_bytes().get(1..3)==Some(b":\\") && p.as_bytes().first().is_some_and(u8::is_ascii_alphabetic)
        && rest.ends_with(".exe") && !rest.contains(':') && !rest.split('\\').any(|p|p.is_empty() || p=="." || p=="..")
}
fn file_id(file:Handle)->Option<FileId>{
    let mut i=ByHandleInfo::default();
    // SAFETY: valid file handle and writable ABI-sized BY_HANDLE_FILE_INFORMATION.
    if unsafe{GetFileInformationByHandle(file,&mut i)}==0 || i.attributes&0x10!=0{return None;}
    let combine=|a:u32,b:u32|u64::from(a)<<32|u64::from(b);
    let mut basic=BasicInfo::default();let mut identity=FileIdInfo::default();
    // SAFETY: held file and initialized FILE_BASIC_INFO / FILE_ID_INFO outputs with exact sizes.
    if unsafe{GetFileInformationByHandleEx(file,0,std::ptr::from_mut(&mut basic).cast(),size_of::<BasicInfo>() as u32)==0
        || GetFileInformationByHandleEx(file,18,std::ptr::from_mut(&mut identity).cast(),size_of::<FileIdInfo>() as u32)==0}{return None;}
    let id=FileId{volume:identity.volume,index:identity.id,len:combine(i.size_high,i.size_low),created:i.creation.ticks(),modified:i.write.ticks(),changed:basic.change};
    (id.index!=[0;16] && id.len>0 && id.len<=MAX_FILE).then_some(id)
}
fn open_candidate(path:&str,root:&str)->Option<(OwnedHandle,Vec<u16>,FileId)>{
    if !windows_path(path,root){return None;}
    let p=wide(path);
    // SAFETY: read-only open of an existing local candidate, deny concurrent write/delete sharing.
    let file=OwnedHandle::new(unsafe{CreateFileW(p.as_ptr(),0x80000000,1,null(),3,0x80,null_mut())})?;
    let mut final_path=[0_u16;2048];
    // SAFETY: held file and valid writable path buffer. Default flags: normalized DOS path.
    let n=unsafe{GetFinalPathNameByHandleW(file.0,final_path.as_mut_ptr(),final_path.len() as u32,0)} as usize;
    if n==0 || n>=final_path.len() {return None;}
    let final_name=String::from_utf16(&final_path[..n]).ok()?;
    if !windows_path(&final_name,root){return None;}
    let id=file_id(file.0)?;
    Some((file,wide(final_name.strip_prefix(r"\\?\").unwrap_or(&final_name)),id))
}
fn process_image(key:ProcessKey)->Option<(OwnedHandle,String)>{
    if key.pid<=4 || key.creation==0{return None;}
    // SAFETY: query-only access to the exact process, no inheritance or elevation.
    let h=OwnedHandle::new(unsafe{OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION,0,key.pid)})?;
    let (mut c,mut e,mut k,mut u)=(FileTime::default(),FileTime::default(),FileTime::default(),FileTime::default());
    let mut exit_code=0;
    // SAFETY: held process and writable time values, reject PID reuse and exited process.
    if unsafe{GetProcessTimes(h.0,&mut c,&mut e,&mut k,&mut u)==0 || GetExitCodeProcess(h.0,&mut exit_code)==0} || c.ticks()!=key.creation || exit_code!=259{return None;}
    let path=image_path(h.0)?;
    Some((h,path))
}
#[derive(Clone,Copy)]
pub(in crate::monitor) struct ResultAt{pub verified:bool,pub checked:Instant}
impl ResultAt{fn unknown()->Self{Self{verified:false,checked:Instant::now()}}}
pub(in crate::monitor) struct Verifier{root:Option<String>,cache:HashMap<FileId,ResultAt>}
impl Verifier {
    pub(in crate::monitor) fn new()->Self {
        // SAFETY: current worker thread pseudohandle; lower its priority, not the UI/process priority.
        unsafe{SetThreadPriority(GetCurrentThread(),-1);}
        Self{root:windows_dir(),cache:HashMap::new()}
    }
    pub(in crate::monitor) fn check(&mut self,key:ProcessKey)->ResultAt {
        let Some((_process,path))=process_image(key) else{return ResultAt::unknown();};
        self.check_path(&path)
    }
    fn check_path(&mut self,path:&str)->ResultAt{
        let Some(root)=&self.root else{return ResultAt::unknown();};
        let Some((file,path,id))=open_candidate(path,root) else{return ResultAt::unknown();};
        if let Some(result)=self.cache.get(&id).filter(|r|r.checked.elapsed()<TTL){return *result;}
        self.cache.retain(|_,r|r.checked.elapsed()<TTL);
        if self.cache.len()>=FILE_CACHE_MAX {
            if let Some(old)=self.cache.iter().min_by_key(|(_,r)|r.checked).map(|(k,_)|*k){self.cache.remove(&old);}
        }
        // Release our DLL references after each uncached file. WinTrust state
        // and catalog contexts close before Api drops; cached files never reload it.
        let Some(api)=Api::load() else{return ResultAt::unknown();};
        let verified=match api.embedded(file.0,&path){
            TrustOutcome::Verified=>true,
            TrustOutcome::NoSignature=>api.catalog(file.0,&path,"SHA256") || api.catalog(file.0,&path,"SHA1"),
            TrustOutcome::Unknown=>false,
        } && file_id(file.0)==Some(id);
        let result=ResultAt{verified,checked:Instant::now()};
        self.cache.insert(id,result);result
    }
}

#[cfg(test)]
mod tests{
    use super::*;
    #[test]
    fn candidate_paths_reject_lookalikes_and_redirects(){
        let root=r"C:\Windows";
        assert!(windows_path(r"\\?\C:\WINDOWS\System32\svchost.exe",root));
        for p in [r"C:\WindowsFake\svchost.exe",r"C:\Users\svchost.exe",r"C:\Windows\..\Users\svchost.exe",r"C:\Windows\a.exe:payload.exe",r"\\server\Windows\svchost.exe"]{assert!(!windows_path(p,root),"{p}");}
    }
    #[test]
    fn foreign_file_and_stale_identity_never_verify(){
        let mut verifier=Verifier::new();
        let path=std::env::current_exe().unwrap();
        assert!(!verifier.check_path(path.to_str().unwrap()).verified);
        assert!(!verifier.check(ProcessKey{pid:std::process::id(),creation:1}).verified);
    }
    #[test]
    fn misleading_name_cannot_bypass_authenticode(){
        // Test a fake svchost in an isolated temporary directory accepted as the
        // fixture root. This exercises the trust provider, not only the path gate.
        let root=std::env::temp_dir().join(format!("rwin-signature-fixture-{}",std::process::id()));
        std::fs::create_dir(&root).expect("new isolated fixture directory");
        struct Fixture(std::path::PathBuf);
        impl Drop for Fixture{fn drop(&mut self){let _=std::fs::remove_dir_all(&self.0);}}
        let fixture=Fixture(root);
        let root=std::fs::canonicalize(&fixture.0).expect("canonical fixture root");
        let path=root.join("svchost.exe");
        std::fs::copy(std::env::current_exe().unwrap(),&path).expect("copy test executable");
        let mut verifier=Verifier::new();
        verifier.root=root.to_str().map(str::to_owned);
        assert!(open_candidate(path.to_str().unwrap(),verifier.root.as_deref().unwrap()).is_some());
        assert!(!verifier.check_path(path.to_str().unwrap()).verified);
    }
    #[test]
    fn real_windows_file_verification_smoke(){
        let mut verifier=Verifier::new();
        let root=verifier.root.clone().unwrap();
        let mut confirmed=0;
        for name in [r"System32\cmd.exe",r"System32\svchost.exe",r"System32\winlogon.exe",r"explorer.exe"] {
            let result=verifier.check_path(&format!("{root}\\{name}"));
            eprintln!("Windows local trust: {name}: {}",result.verified);
            confirmed+=usize::from(result.verified);
        }
        // Outside CI a missing/stale local trust cache is a legitimate fail-closed result.
        // A release runner must demonstrate at least one successful real verification.
        eprintln!("Windows locally confirmed fixtures: {confirmed}/4");
        if std::env::var_os("GITHUB_ACTIONS").is_some(){assert!(confirmed>0,"CI did not demonstrate any positive signature verification");}
    }
}
