//! Bounded nonblocking bridge between the process view and the signature worker.
//! No trust provider is loaded and no file is opened on the UI thread.
use super::{ProcessKey, Snapshot, windows::signature::{Verifier, ResultAt, TTL}};
use std::{collections::HashMap, sync::mpsc::{self, Receiver, SyncSender, TryRecvError}};
const MAX_RESULTS:usize=256;

struct Worker{requests:SyncSender<ProcessKey>,results:Receiver<(ProcessKey,ResultAt)>}
impl Worker{
    fn start()->Option<Self>{
        let (request_tx,request_rx)=mpsc::sync_channel(1);
        let (result_tx,result_rx)=mpsc::sync_channel(1);
        std::thread::Builder::new().name("rwin-signatures".into()).spawn(move||{
            let mut verifier=Verifier::new();
            while let Ok(key)=request_rx.recv(){
                let result=verifier.check(key);
                if result_tx.send((key,result)).is_err(){break;}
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
}
impl SignatureMonitor{
    /// A positive answer is bound to the exact creation identity and has a TTL.
    /// It is only an on-disk file-signature indicator, never permission to kill.
    pub fn confirmed(&self,key:Option<ProcessKey>)->bool {
        key.and_then(|k|self.cache.get(&k)).is_some_and(|r|r.verified && r.checked.elapsed()<TTL)
    }
    /// At most one outstanding verification; only currently visible real rows
    /// are candidates. No busy loop, no network retrieval, no synchronous wait.
    pub fn tick(&mut self,snapshot:&Snapshot,visible:impl IntoIterator<Item=ProcessKey>){
        let live=|key:ProcessKey|snapshot.processes.iter().any(|r|r.key==Some(key));
        self.cache.retain(|key,value|live(*key) && value.checked.elapsed()<TTL);
        if let Some(worker)=&self.worker{
            match worker.results.try_recv(){
                Ok((key,value))=>{
                    if self.pending.take()==Some(key) && live(key){
                        if self.cache.len()>=MAX_RESULTS{
                            if let Some(old)=self.cache.iter().min_by_key(|(_,r)|r.checked).map(|(k,_)|*k){self.cache.remove(&old);}
                        }
                        self.cache.insert(key,value);
                    }
                },
                Err(TryRecvError::Disconnected)=>{self.worker=None;self.pending=None;self.unavailable=true;self.cache.clear();},
                Err(TryRecvError::Empty)=>{},
            }
        }
        if self.pending.is_some() || self.unavailable{return;}
        let Some(key)=visible.into_iter().find(|k|k.pid>4 && k.creation!=0 && !self.cache.contains_key(k)) else{return;};
        if self.worker.is_none(){self.worker=Worker::start();self.unavailable=self.worker.is_none();}
        if let Some(worker)=&self.worker{
            if worker.requests.try_send(key).is_ok(){self.pending=Some(key);}
        }
    }
}
#[cfg(test)]
mod tests{
    use super::*;
    use std::time::{Instant,Duration};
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
