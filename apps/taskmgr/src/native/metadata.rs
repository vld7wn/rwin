//! Bounded, asynchronous executable descriptions and small resource icons.
//! Metadata is presentation only, never evidence of trust.
use super::{Handle, glass_host};
use rwin_platform::monitor::{Presentation,ProcessRow,signatures::Notify};
use std::{collections::HashMap, ffi::c_void, ptr::null_mut, sync::{Arc,mpsc}, time::{Duration,Instant}};

#[link(name="kernel32")]
unsafe extern "system" {
    fn GetDriveTypeW(root:*const u16)->u32;
    fn LoadLibraryExW(name:*const u16,file:Handle,flags:u32)->Handle;
    fn GetProcAddress(module:Handle,name:*const u8)->*mut c_void;
    fn FreeLibrary(module:Handle)->i32;
}
#[link(name="version")]
unsafe extern "system" {
    fn GetFileVersionInfoSizeW(path:*const u16,unused:*mut u32)->u32;
    fn GetFileVersionInfoW(path:*const u16,unused:u32,size:u32,data:*mut c_void)->i32;
    fn VerQueryValueW(data:*const c_void,sub:*const u16,value:*mut *mut c_void,len:*mut u32)->i32;
}
#[link(name="user32")]
unsafe extern "system" {fn DestroyIcon(icon:Handle)->i32;}

fn wide(s:&str)->Vec<u16>{s.encode_utf16().chain([0]).collect()}
fn fixed_local_path(path:&str)->bool {
    let b=path.as_bytes();
    if b.len()<4 || !b[0].is_ascii_alphabetic() || &b[1..3]!=b":\\" || path.contains('\0'){return false;}
    let root=[u16::from(b[0]),58,92,0];
    // SAFETY: null-terminated drive root, no network paths or UNC lookup.
    unsafe{GetDriveTypeW(root.as_ptr())==3}
}
fn query(data:&[u32],key:&str)->Option<(*mut c_void,usize)> {
    let mut value=null_mut();let mut len=0;
    let key=wide(key);
    // SAFETY: initialized version resource and writable query outputs.
    if unsafe{VerQueryValueW(data.as_ptr().cast(),key.as_ptr(),&mut value,&mut len)}==0 || value.is_null(){return None;}
    Some((value,len as usize))
}
fn within(data:&[u32],p:*mut c_void,bytes:usize)->bool {
    let start=data.as_ptr() as usize;
    (p as usize).checked_sub(start).and_then(|offset|offset.checked_add(bytes)).is_some_and(|end|end<=std::mem::size_of_val(data))
}
fn description(path:&[u16])->Option<Arc<str>> {
    let mut unused=0;
    // SAFETY: local null-terminated executable path and output DWORD.
    let bytes=unsafe{GetFileVersionInfoSizeW(path.as_ptr(),&mut unused)};
    if bytes==0 || bytes>256*1024{return None;}
    let mut data=vec![0u32;(bytes as usize).div_ceil(4)];
    // SAFETY: buffer is aligned and at least bytes long.
    if unsafe{GetFileVersionInfoW(path.as_ptr(),0,bytes,data.as_mut_ptr().cast())}==0{return None;}
    let mut translations=Vec::new();
    if let Some((p,len))=query(&data,r"\VarFileInfo\Translation") {
        if within(&data,p,len) && (p as usize)&1==0 {
            // SAFETY: pointer range and alignment checked, length in bytes.
            let words=unsafe{std::slice::from_raw_parts(p.cast::<u16>(),len/2)};
            translations.extend(words.chunks_exact(2).take(16).map(|p|(p[0],p[1])));
        }
    }
    translations.extend([(0x0409,0x04b0),(0x0419,0x04b0)]);
    for (lang,cp) in translations {
        let key=format!(r"\StringFileInfo\{lang:04x}{cp:04x}\FileDescription");
        if let Some((p,len))=query(&data,&key) {
            if len==0 || len>4096 || (p as usize)&1!=0 || !within(&data,p,len*2){continue;}
            // SAFETY: pointer range and alignment checked, length in UTF-16 units.
            let words=unsafe{std::slice::from_raw_parts(p.cast::<u16>(),len)};
            let end=words.iter().position(|&w|w==0).unwrap_or(words.len());
            let text:String=String::from_utf16_lossy(&words[..end]).chars().filter(|c|!c.is_control()).take(100).collect();
            if !text.trim().is_empty(){return Some(Arc::from(text.trim()));}
        }
    }
    None
}
fn icon(path:&[u16])->Option<Arc<[u32;256]>> {
    type Extract=unsafe extern "system" fn(*const u16,i32,*mut Handle,*mut Handle,u32)->u32;
    let name=wide("shell32.dll");
    // SAFETY: load only system32's signed system library, not the target executable.
    let module=unsafe{LoadLibraryExW(name.as_ptr(),null_mut(),0x800)};
    if module.is_null(){return None;}
    let result=(||{
        // SAFETY: exported function has documented ExtractIconExW ABI.
        let proc=unsafe{GetProcAddress(module,c"ExtractIconExW".as_ptr().cast())};
        if proc.is_null(){return None;}
        // SAFETY: non-null exact Win32 export.
        let extract:Extract=unsafe{std::mem::transmute(proc)};
        let mut h=null_mut();
        // SAFETY: local UTF-16 path, one writable HICON slot; resource extraction only.
        let count=unsafe{extract(path.as_ptr(),0,null_mut(),&mut h,1)};
        let pixels=if count==1 && !h.is_null(){glass_host::raster_icon(h).map(Arc::new)}else{None};
        // SAFETY: icon returned by extraction is owned by this caller.
        if !h.is_null(){unsafe{DestroyIcon(h);}}
        pixels
    })();
    // SAFETY: release our reference after all export calls have returned.
    unsafe{FreeLibrary(module);}
    result
}
fn load(path:&str)->Presentation {
    if !fixed_local_path(path){return Presentation::default();}
    let path=wide(path);
    Presentation{description:description(&path),icon:icon(&path)}
}
type Batch=Vec<(Arc<str>,Arc<Presentation>)>;
#[derive(Default)]
pub(super) struct Metadata {
    cache:HashMap<Arc<str>,(Instant,Arc<Presentation>)>,
    pending:Option<mpsc::Receiver<Batch>>,
    notify:Option<Notify>,
}
impl Metadata {
    pub(super) fn set_notify(&mut self,notify:Notify){self.notify=Some(notify);}
    /// Poll only on a worker wakeup, a real sample, or direct user interaction.
    pub(super) fn poll(&mut self)->bool{
        let mut changed=false;
        if let Some(rx)=&self.pending {
            match rx.try_recv(){
                Ok(batch)=>{
                    changed = !batch.is_empty();
                    self.pending=None;
                    for (path,value) in batch {
                        if self.cache.len()>=128 {
                            if let Some(old)=self.cache.iter().min_by_key(|(_,v)|v.0).map(|(k,_)|Arc::clone(k)){
                                self.cache.remove(&old);
                            }
                        }
                        self.cache.insert(path,(Instant::now(),value));
                    }
                }
                Err(mpsc::TryRecvError::Disconnected)=>self.pending=None,
                Err(mpsc::TryRecvError::Empty)=>{}
            }
        }
        let now=Instant::now();
        let count=self.cache.len();
        self.cache.retain(|_,(when,_)|now.duration_since(*when)<Duration::from_secs(300));
        changed || count!=self.cache.len()
    }
    pub(super) fn apply(&self,rows:&mut [ProcessRow]){
        for row in rows {
            row.presentation=row.image.as_ref().and_then(|p|self.cache.get(p)).map(|(_,m)|Arc::clone(m));
        }
    }
    pub(super) fn request<'a>(&mut self,paths:impl Iterator<Item=&'a Arc<str>>){
        if self.pending.is_some(){return;}
        let mut missing=Vec::new();
        for p in paths {
            if !self.cache.contains_key(p) && !missing.contains(p){missing.push(Arc::clone(p));}
            if missing.len()>=4{break;}
        }
        if missing.is_empty(){return;}
        let (tx,rx)=mpsc::channel();
        let notify=self.notify.clone();
        if std::thread::Builder::new().name("rwin-metadata".into()).stack_size(256*1024).spawn(move||{
            let result=missing.into_iter().map(|p|{let data=Arc::new(load(&p));(p,data)}).collect();
            if tx.send(result).is_ok(){if let Some(notify)=notify{notify();}}
        }).is_ok(){self.pending=Some(rx);}
    }
}
#[cfg(test)]
mod tests{
    #[test]
    fn metadata_completion_notifies_without_sampling(){
        use super::*;
        let path:Arc<str>=Arc::from(format!("{}\\System32\\cmd.exe",std::env::var("SystemRoot").expect("Windows directory")));
        let mut m=Metadata::default();
        let (tx,rx)=mpsc::channel();
        m.set_notify(Arc::new(move||{let _=tx.send(());}));
        m.request(std::iter::once(&path));
        rx.recv_timeout(Duration::from_secs(10)).expect("metadata completion notification");
        assert!(m.poll());
        assert!(m.cache.contains_key(&path));
    }
    #[test]
    fn native_system_resource_metadata(){
        let path=format!("{}\\System32\\cmd.exe",std::env::var("SystemRoot").expect("Windows directory"));
        let m=super::load(&path);
        assert!(m.description.as_ref().is_some_and(|s|!s.is_empty()));
        assert!(m.icon.as_ref().is_some_and(|p|p.iter().any(|&v|v>>24>0)));
    }
}
