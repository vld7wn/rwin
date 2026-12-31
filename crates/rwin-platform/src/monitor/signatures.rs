//! Bounded nonblocking bridge between the process view and the signature worker.
//! No trust provider is loaded and no file is opened on the UI thread.
use super::{ProcessKey, Snapshot, windows::signature::{Verifier, ResultAt, TTL}};
use std::{collections::HashMap, sync::{Arc,mpsc::{self, Receiver, SyncSender, TryRecvError}}};
const MAX_RESULTS:usize=256;
/// Nonblocking wakeup, called only after a worker result is available.
pub type Notify=Arc<dyn Fn()+Send+Sync+'static>;

struct Worker{requests:SyncSender<ProcessKey>,results:Receiver<(ProcessKey,ResultAt)>}
impl Worker{
    fn start(notify:Option<Notify>)->Option<Self>{
        let (request_tx,request_rx)=mpsc::sync_channel(1);
        let (result_tx,result_rx)=mpsc::sync_channel(1);
        std::thread::Builder::new().name("rwin-signatures".into()).spawn(move||{
            let mut verifier=Verifier::new();
            while let Ok(key)=request_rx.recv(){
                let result=verifier.check(key);
                if result_tx.send((key,result)).is_err(){break;}
                if let Some(notify)=&notify{notify();}
            }
        }).ok()?;
        Some(Self{requests:request_tx,results:result_rx})
    }
}
#[derive(Default)]
pub struct SignatureMonitor{
    worker:Option<Worker>,
    unavailable:bool,
    pending:Option<ProcessKey>,
    cache:HashMap<ProcessKey,ResultAt>,
    notify:Option<Notify>,
}
impl SignatureMonitor{
    /// Set before the first job. A caller can wake its UI message queue rather
    /// than waiting for its next resource sampling interval.
    pub fn set_notify(&mut self,notify:Notify) {self.notify=Some(notify);}

    /// A positive answer is bound to the exact creation identity and has a TTL.
    /// It is only an on-disk file-signature indicator, never permission to kill.
    pub fn confirmed(&self,key:Option<ProcessKey>)->bool {
        key.and_then(|k|self.cache.get(&k)).is_some_and(|r|r.verified && r.checked.elapsed()<TTL)
    }
    /// At most one outstanding verification; only currently visible real rows
    /// are candidates. No busy loop, no network retrieval, no synchronous wait.
    /// Returns true only if a positive badge was inserted or removed.
    pub fn tick(&mut self,snapshot:&Snapshot,visible:impl IntoIterator<Item=ProcessKey>)->bool{
        let live=|key:ProcessKey|snapshot.processes.iter().any(|r|r.key==Some(key));
        let mut changed=false;
        self.cache.retain(|key,value|{
            let keep=live(*key) && value.checked.elapsed()<TTL;
            changed|=!keep && value.verified;
            keep
        });
        if let Some(worker)=&self.worker{
            match worker.results.try_recv(){
                Ok((key,value))=>{
                    if self.pending.take()==Some(key) && live(key){
                        if self.cache.len()>=MAX_RESULTS{
                            if let Some(old)=self.cache.iter().min_by_key(|(_,r)|r.checked).map(|(k,_)|*k){changed|=self.cache.remove(&old).is_some_and(|r|r.verified);}
                        }
                        changed|=value.verified;
                        self.cache.insert(key,value);
                    }
                },
                Err(TryRecvError::Disconnected)=>{self.worker=None;self.pending=None;self.unavailable=true;changed|=self.cache.values().any(|r|r.verified);self.cache.clear();},
                Err(TryRecvError::Empty)=>{},
            }
        }
        if self.pending.is_some() || self.unavailable{return changed;}
        let Some(key)=visible.into_iter().find(|k|k.pid>4 && k.creation!=0 && !self.cache.contains_key(k)) else{return changed;};
        if self.worker.is_none(){self.worker=Worker::start(self.notify.clone());self.unavailable=self.worker.is_none();}
        if let Some(worker)=&self.worker{
            if worker.requests.try_send(key).is_ok(){self.pending=Some(key);}
        }
        changed
    }
}
#[cfg(test)]
mod tests{
    use super::*;
    use std::time::{Instant,Duration};
    #[test]
    fn live_process_worker_checks_real_identity(){
        use std::{process::{Command,Stdio,Child},path::PathBuf};
        struct Guard(Child);
        impl Drop for Guard{fn drop(&mut self){let _=self.0.kill();let _=self.0.wait();}}
        let cmd=PathBuf::from(std::env::var_os("SystemRoot").expect("Windows root")).join(r"System32\cmd.exe");
        // Own disposable command interpreter, with its input pipe held open.
        let spawn=||Guard(Command::new(&cmd).args(["/d","/q","/k"]).stdin(Stdio::piped())
            .stdout(Stdio::null()).stderr(Stdio::null()).spawn().expect("disposable cmd"));
        let children=[spawn(),spawn()];
        let mut sampler=super::super::Sampler::default();
        let mut monitor=SignatureMonitor::default();
        let snapshot=sampler.sample().expect("native process snapshot");
        let keys=children.each_ref().map(|child|snapshot.processes.iter().find(|r|r.pid==child.0.id())
            .and_then(|r|r.key).expect("observe exact creation identity"));
        let (wake_tx,wake_rx)=mpsc::channel();
        monitor.set_notify(Arc::new(move||{let _=wake_tx.send(());}));
        monitor.tick(&snapshot,keys);
        // Two checks, one snapshot, two completion messages. Neither requires
        // a resource timer tick or an artificial delay between checks.
        for key in keys {
            wake_rx.recv_timeout(Duration::from_secs(10)).expect("signature completion notification");
            monitor.tick(&snapshot,keys);
            assert!(monitor.cache.contains_key(&key),"worker did not return a result");
            if std::env::var_os("GITHUB_ACTIONS").is_some(){assert!(monitor.confirmed(Some(key)),"CI live system process did not verify");}
        }
        let key=keys[0];
        assert!(!monitor.confirmed(Some(ProcessKey{creation:key.creation.wrapping_add(1),..key})));
    }
    #[test]
    fn badges_are_identity_bound_expire_and_do_not_inherit_missing_results(){
        let key=ProcessKey{pid:42,creation:123};
        let mut monitor=SignatureMonitor::default();
        assert!(!monitor.confirmed(Some(key)));
        monitor.cache.insert(key,ResultAt{verified:true,checked:Instant::now()});
        assert!(monitor.confirmed(Some(key)));
        assert!(!monitor.confirmed(Some(ProcessKey{creation:124,..key})));
        assert!(!monitor.confirmed(None));
        monitor.cache.insert(key,ResultAt{verified:true,checked:Instant::now()-TTL-Duration::from_secs(1)});
        assert!(!monitor.confirmed(Some(key)));
        monitor.cache.insert(key,ResultAt{verified:false,checked:Instant::now()});
        assert!(!monitor.confirmed(Some(key)));
        monitor.tick(&Snapshot::default(),[]);
        assert!(monitor.cache.is_empty());
        assert!(monitor.worker.is_none());
    }
}
